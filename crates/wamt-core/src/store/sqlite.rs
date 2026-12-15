//! The only file in the whole project that talks SQL.
//!
//! Everything above it (analysis, cli, gui) calls these methods. That is what
//! makes it possible to swap the GUI or add a plugin without touching storage.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::model::{
    ActiveSession, Guess, Project, SOURCE_MANUAL, SOURCE_TIMER, Session, SessionDetail, Task,
};
use crate::settings::SettingsFile;
use crate::time;
use crate::{Result, WamtError};

use super::schema::{MIGRATIONS, SCHEMA_V1, SCHEMA_VERSION};

/// Selects a session plus its task plus its project in one go.
const SELECT_DETAIL: &str = "
    SELECT s.id, s.task_id, s.start, s.end, s.source,
           t.id AS task_row_id, t.project_id, t.name AS task_name,
           p.id AS project_row_id, p.code, p.description
      FROM session s
      JOIN task t ON t.id = s.task_id
      JOIN project p ON p.id = t.project_id";

/// The day-window rule used by `sessions_between` and `total_secs_between`.
///
/// A session belongs to a window if the two spans *overlap*, not if the session
/// started inside it. That is what a human expects from a day table: work from
/// 23:00 to 01:00 shows up on both days, and the total at the bottom of the
/// table adds up the same rows the list above it shows. The whole session is
/// counted, never split in half, so the two days double-count the minutes that
/// straddle midnight — a session is one row of work, not two.
const WHERE_OVERLAPS: &str = " WHERE s.start < ?2 AND (s.end IS NULL OR s.end >= ?1)";

pub struct SqliteStore {
    conn: Connection,
    /// The file the settings live in now. The store keeps it only to migrate
    /// an old database into it and to throw it away on reset; reading and
    /// writing settings is the GUI's business, through `SettingsFile`.
    settings: SettingsFile,
}

fn to_project(row: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get("project_row_id")?,
        code: row.get("code")?,
        description: row.get("description")?,
    })
}

fn to_task(row: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get("task_row_id")?,
        project_id: row.get("project_id")?,
        name: row.get("task_name")?,
    })
}

fn to_session(row: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get("id")?,
        task_id: row.get("task_id")?,
        start: row.get("start")?,
        end: row.get("end")?,
        source: row.get("source")?,
    })
}

fn to_detail(row: &Row) -> rusqlite::Result<SessionDetail> {
    Ok(SessionDetail {
        project: to_project(row)?,
        task: to_task(row)?,
        session: to_session(row)?,
    })
}

/// Turns an iterator of rusqlite rows into a Vec of our own error type.
/// `r?` works here because `WamtError` has `#[from] rusqlite::Error`.
fn collect_rows<T>(
    rows: impl Iterator<Item = std::result::Result<T, rusqlite::Error>>,
) -> Result<Vec<T>> {
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

impl SqliteStore {
    /// Opens (creating if needed) the database at `path`, with the settings
    /// file where `paths::settings_path` says it lives.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_settings(path, &crate::paths::settings_path())
    }

    /// The same, with the settings file at a chosen path. Tests use this so
    /// their migrations and resets touch a file of their own, never yours.
    pub fn open_with_settings(path: &Path, settings_path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            // A bare io error does not say what was being made, and `--db` is the
            // usual reason for a path nobody may write to.
            std::fs::create_dir_all(parent).map_err(|e| {
                WamtError::Input(format!("cannot create the folder for this database: {e}"))
            })?;
        }
        Self::establish(Connection::open(path)?, settings_path)
    }

    /// A database that lives only in RAM. Tests use this so they never touch
    /// your real data; the settings file it names is a temp-dir path it never
    /// writes, so even a reset here removes nothing real.
    pub fn memory() -> Result<Self> {
        let unused =
            std::env::temp_dir().join(format!("wamt-memory-settings-{}.toml", std::process::id()));
        Self::establish(Connection::open_in_memory()?, &unused)
    }

    fn establish(conn: Connection, settings_path: &Path) -> Result<Self> {
        // Off by default in SQLite. Without it, `REFERENCES` is decoration.
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;

        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let mut settings = SettingsFile::open(settings_path);
        if version < SCHEMA_VERSION {
            // The old table's rows move into the file *before* the table is
            // dropped, and a file that already answers a key keeps its answer.
            // If this crashes halfway, the next open copies what is still
            // missing and drops the table again: the move is a one-time step
            // that can be repeated, never a sync.
            Self::import_settings(&conn, &mut settings)?;
            // One transaction: either the whole upgrade lands or none of it
            // does, so a crash cannot leave a half-migrated database.
            let mut upgrade = String::from("BEGIN;\n");
            // On a new file (version 0) this creates every table already at the
            // current shape. On an old file the tables exist, so `IF NOT
            // EXISTS` changes nothing and the migrations do the work.
            upgrade.push_str(SCHEMA_V1);
            for (target, step) in MIGRATIONS {
                // version 0 is skipped on purpose: those tables were just
                // created by SCHEMA_V1 and already have the new column, so
                // ALTERing them would fail with "duplicate column name".
                if version > 0 && version < *target {
                    upgrade.push_str(step);
                }
            }
            upgrade.push_str(&format!("PRAGMA user_version = {SCHEMA_VERSION};\nCOMMIT;"));
            conn.execute_batch(&upgrade)?;
        }
        Ok(Self { conn, settings })
    }

    /// Copies the old `settings` table into the file, keys the file already
    /// has left alone. A database from before the table existed has nothing
    /// to hand over, which is the common case: it is every new file and every
    /// file older than the table itself.
    fn import_settings(conn: &Connection, settings: &mut SettingsFile) -> Result<()> {
        let has_table: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'settings'",
            [],
            |row| row.get(0),
        )?;
        if has_table == 0 {
            return Ok(());
        }
        let mut stmt = conn.prepare("SELECT key, value FROM settings ORDER BY key")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let rows = collect_rows(rows)?;
        settings.copy_missing(&rows)
    }

    // ---------------------------------------------------------------- projects

    /// Every stored project name, which is what `Project::guess` needs to
    /// work out what a half-typed name means. The table holds tens of rows, so
    /// reading it on every write is cheaper than keeping it in sync.
    pub fn project_names(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT code FROM project ORDER BY code")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        collect_rows(rows)
    }

    /// "Which project do you mean?" An existing one wins, a near miss is
    /// corrected, and only a name that matches nothing at all is a new project.
    pub fn resolve_project(&self, input: &str) -> Result<String> {
        Project::guess(input, &self.project_names()?).code()
    }

    /// The same question for a command that must not create anything: here a
    /// name that matches no stored project is simply "not found".
    pub fn locate_project(&self, input: &str) -> Result<String> {
        match Project::guess(input, &self.project_names()?) {
            Guess::Known(code) | Guess::Corrected(code) => Ok(code),
            Guess::New(name) => Err(WamtError::ProjectNotFound(name)),
            Guess::Ambiguous { input, candidates } => {
                Err(WamtError::AmbiguousProject { input, candidates })
            }
        }
    }

    /// "Insert it, or give me the existing one." Never fails on a duplicate.
    pub fn upsert_project(&self, code: &str, description: Option<&str>) -> Result<Project> {
        let code = self.resolve_project(code)?;
        self.conn.execute(
            "INSERT INTO project (code, description) VALUES (?1, ?2)
             ON CONFLICT(code) DO UPDATE SET description = COALESCE(excluded.description, project.description)",
            params![code, description],
        )?;
        self.find_project(&code)?
            .ok_or_else(|| WamtError::ProjectNotFound(code))
    }

    pub fn find_project(&self, code: &str) -> Result<Option<Project>> {
        let code = Project::normalize(code);
        let mut stmt = self
            .conn
            .prepare("SELECT id, code, description FROM project WHERE code = ?1")?;
        let mut rows = stmt.query_map(params![code], |row| {
            Ok(Project {
                id: row.get(0)?,
                code: row.get(1)?,
                description: row.get(2)?,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, code, description FROM project ORDER BY code")?;
        let rows = stmt.query_map([], |row| {
            Ok(Project {
                id: row.get(0)?,
                code: row.get(1)?,
                description: row.get(2)?,
            })
        })?;
        collect_rows(rows)
    }

    // -------------------------------------------------------------------- tasks

    pub fn upsert_task(&self, project_code: &str, task_name: &str) -> Result<Task> {
        let project = self.upsert_project(project_code, None)?;
        let name = self.resolve_task(&project.code, task_name)?;
        self.conn.execute(
            "INSERT INTO task (project_id, name) VALUES (?1, ?2) ON CONFLICT(project_id, name) DO NOTHING",
            params![project.id, name],
        )?;
        self.task(project.id, &name)?
            .ok_or_else(|| WamtError::TaskNotFound {
                project: project.code,
                name,
            })
    }

    /// "Which task do you mean?" Same question as `resolve_project`, answered
    /// from the tasks of this project only: `developmnt` is the `development`
    /// that is already here.
    ///
    /// Unlike a project, an ambiguous answer is not an error. A task row is
    /// cheap to keep, and refusing the write would throw away the hour someone
    /// just typed, so an ambiguous name is stored as typed.
    pub fn resolve_task(&self, project_code: &str, task_name: &str) -> Result<String> {
        let typed = Task::normalize(task_name);
        if typed.is_empty() {
            return Err(WamtError::Input("task name cannot be empty".to_string()));
        }
        Ok(
            match Task::guess(&typed, &self.stored_task_names(project_code)?) {
                Guess::Known(name) | Guess::Corrected(name) | Guess::New(name) => name,
                Guess::Ambiguous { input, .. } => Task::normalize(&input),
            },
        )
    }

    /// The task names of one project, which is what `Task::guess` answers
    /// against. A project that is not stored has no tasks yet.
    fn stored_task_names(&self, project_code: &str) -> Result<Vec<String>> {
        let Some(project) = self.find_project(project_code)? else {
            return Ok(Vec::new());
        };
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM task WHERE project_id = ?1 ORDER BY name")?;
        let rows = stmt.query_map(params![project.id], |row| row.get::<_, String>(0))?;
        collect_rows(rows)
    }

    /// Task names that have sessions, the most used first. Ties go to the one
    /// with the most recent session, so yesterday's task beats one used once in
    /// 2023. `None` pools every project together, which is what the window
    /// wants while its project cell names nothing.
    ///
    /// Capped at twelve: the hint line never says more, and one grouped query
    /// over `idx_session_task` is what the window re-reads every second.
    pub fn task_names_by_use(&self, project_code: Option<&str>) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name
               FROM task t
               JOIN session s ON s.task_id = t.id
               JOIN project p ON p.id = t.project_id
              WHERE (?1 IS NULL OR p.code = ?1)
              GROUP BY t.name
              ORDER BY count(s.id) DESC, max(s.start) DESC
              LIMIT 12",
        )?;
        let rows = stmt.query_map(params![project_code.map(Project::normalize)], |row| {
            row.get::<_, String>(0)
        })?;
        collect_rows(rows)
    }

    fn task(&self, project_id: i64, name: &str) -> Result<Option<Task>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, project_id, name FROM task WHERE project_id = ?1 AND name = ?2")?;
        let mut rows = stmt.query_map(params![project_id, name], |row| {
            Ok(Task {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn tasks(&self, project_code: &str) -> Result<Vec<Task>> {
        let project = self
            .find_project(project_code)?
            .ok_or_else(|| WamtError::ProjectNotFound(Project::normalize(project_code)))?;
        let mut stmt = self
            .conn
            .prepare("SELECT id, project_id, name FROM task WHERE project_id = ?1 ORDER BY name")?;
        let rows = stmt.query_map(params![project.id], |row| {
            Ok(Task {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        collect_rows(rows)
    }

    // ---------------------------------------------------------------- sessions

    /// Starts a session. `switch == true` means "whatever was running, stop it
    /// and start this instead" (your development -> documentation -> development
    /// case).
    pub fn start(
        &mut self,
        project_code: &str,
        task_name: &str,
        now: i64,
        switch: bool,
    ) -> Result<SessionDetail> {
        // Work out which project this names once, then use that name for the
        // task and the session: "mms" and MMSNET001 must not become two rows.
        let code = self.resolve_project(project_code)?;
        let task = self.upsert_task(&code, task_name)?;
        let project = self
            .find_project(&code)?
            .ok_or_else(|| WamtError::ProjectNotFound(code))?;

        // Read first, then write: the borrow of self.conn must be over before
        // we can open a transaction on it.
        let running = self.active()?;
        if let Some(r) = &running {
            if r.task.id == task.id {
                return Err(WamtError::AlreadyRunning {
                    project: r.project.code.clone(),
                    task: r.task.name.clone(),
                    started: time::fmt_moment(r.session.start),
                });
            }
            if !switch {
                return Err(WamtError::SomethingElseRunning {
                    other_project: r.project.code.clone(),
                    other_task: r.task.name.clone(),
                    started: time::fmt_moment(r.session.start),
                });
            }
        }

        // A transaction means "stop the old one AND start the new one" either
        // both happen or neither does, even if the power goes out in between.
        let tx = self.conn.transaction()?;
        if let Some(r) = running.filter(|_| switch) {
            tx.execute(
                "UPDATE session SET end = ?1 WHERE id = ?2 AND end IS NULL",
                params![now, r.session.id],
            )?;
        }
        tx.execute(
            "INSERT INTO session (task_id, start, end, source) VALUES (?1, ?2, NULL, ?3)",
            params![task.id, now, SOURCE_TIMER],
        )?;
        let session_id = tx.last_insert_rowid();
        tx.commit()?;

        // Build the Session before moving `task` into the detail: the session
        // needs task.id, and after the move that field would be gone.
        let session = Session {
            id: session_id,
            task_id: task.id,
            start: now,
            end: None,
            source: SOURCE_TIMER.to_string(),
        };
        Ok(SessionDetail {
            project,
            task,
            session,
        })
    }

    /// Stops the running session. The project/task arguments are optional
    /// guards: if you pass them, they must match what is actually running.
    pub fn stop(
        &mut self,
        project_code: Option<&str>,
        task_name: Option<&str>,
        now: i64,
    ) -> Result<SessionDetail> {
        let mut detail = self.active()?.ok_or(WamtError::NothingRunning)?;

        if let Some(code) = project_code {
            let want = self.locate_project(code)?;
            if detail.project.code != want {
                return Err(WamtError::Input(format!(
                    "the running task is {} / {}, not {want}",
                    detail.project.code, detail.task.name
                )));
            }
        }
        if let Some(name) = task_name {
            let want = Task::normalize(name);
            if detail.task.name != want {
                return Err(WamtError::Input(format!(
                    "the running task is {} / {}, not {want}",
                    detail.project.code, detail.task.name
                )));
            }
        }

        // Never write an end before the start: a clock change could do that.
        let end = now.max(detail.session.start);
        self.conn.execute(
            "UPDATE session SET end = ?1 WHERE id = ?2 AND end IS NULL",
            params![end, detail.session.id],
        )?;
        detail.session.end = Some(end);
        Ok(detail)
    }

    pub fn active(&self) -> Result<Option<ActiveSession>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SELECT_DETAIL} WHERE s.end IS NULL ORDER BY s.start DESC LIMIT 1"
        ))?;
        let mut rows = stmt.query_map([], to_detail)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// Every session that started at or after `from`, joined to task+project.
    pub fn sessions_since(&self, from: i64) -> Result<Vec<SessionDetail>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SELECT_DETAIL} WHERE s.start >= ?1 ORDER BY s.start"
        ))?;
        let rows = stmt.query_map(params![from], to_detail)?;
        collect_rows(rows)
    }

    pub fn session_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM session", [], |row| row.get(0))?)
    }

    // ------------------------------------------- manual and edited rows

    /// "I worked 10:30-12:30 and forgot to start the timer."
    ///
    /// Same project/task rules as `start`, but the span is written in one go
    /// instead of being opened and closed.
    pub fn log_session(
        &mut self,
        project_code: &str,
        task_name: &str,
        start: i64,
        end: i64,
    ) -> Result<SessionDetail> {
        Self::check_span(start, end)?;
        self.check_not_inside_running(start, end, None)?;
        let task = self.upsert_task(project_code, task_name)?;
        self.conn.execute(
            "INSERT INTO session (task_id, start, end, source) VALUES (?1, ?2, ?3, ?4)",
            params![task.id, start, end, SOURCE_MANUAL],
        )?;
        self.detail_for(self.conn.last_insert_rowid())
    }

    /// Rewrites one row. The GUI table calls this when you edit a cell, so it
    /// has to accept a new project/task as well as new times.
    pub fn update_session(
        &mut self,
        id: i64,
        project_code: &str,
        task_name: &str,
        start: i64,
        end: i64,
    ) -> Result<SessionDetail> {
        Self::check_span(start, end)?;
        self.check_not_inside_running(start, end, Some(id))?;
        let task = self.upsert_task(project_code, task_name)?;
        // `source` is deliberately absent: editing a row does not change how it
        // was created, so a timer row stays a timer row after a fix.
        let changed = self.conn.execute(
            "UPDATE session SET task_id = ?1, start = ?2, end = ?3 WHERE id = ?4",
            params![task.id, start, end, id],
        )?;
        if changed == 0 {
            return Err(WamtError::SessionNotFound(id));
        }
        self.detail_for(id)
    }

    /// Removes one row. Editing a table means being able to undo a row.
    pub fn delete_session(&mut self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM session WHERE id = ?1", params![id])?
            == 0
        {
            return Err(WamtError::SessionNotFound(id));
        }
        Ok(())
    }

    /// Sessions that overlap the half-open window `[from, to)`. See
    /// `WHERE_OVERLAPS` for why overlap (not "started inside") is the rule.
    pub fn sessions_between(&self, from: i64, to: i64) -> Result<Vec<SessionDetail>> {
        let mut stmt = self.conn.prepare(&format!(
            "{SELECT_DETAIL}{WHERE_OVERLAPS} ORDER BY s.start DESC"
        ))?;
        let rows = stmt.query_map(params![from, to], to_detail)?;
        collect_rows(rows)
    }

    /// One number for the bottom of the table: the total, in seconds. Uses the
    /// same overlap rule as `sessions_between` on purpose, so the footer always
    /// adds up the rows shown above it.
    pub fn total_secs_between(&self, from: i64, to: i64) -> Result<u64> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT COALESCE(sum(COALESCE(s.end, ?3) - s.start), 0)
                   FROM session s{WHERE_OVERLAPS}",
            ),
            params![from, to, time::now_secs()],
            |row| row.get::<_, i64>(0),
        )? as u64)
    }

    /// (project code, task name, seconds worked) for the sessions that overlap
    /// `[from, to)`, with an open timer counted up to `now`. The same rule as
    /// `sessions_between` and `total_secs_between`, so a summary built from this
    /// adds up to the table shown above it.
    pub fn secs_by_task_between(
        &self,
        from: i64,
        to: i64,
        now: i64,
    ) -> Result<Vec<(String, String, u64)>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.code, t.name, sum(COALESCE(s.end, ?3) - s.start) AS worked
               FROM session s JOIN task t ON t.id = s.task_id JOIN project p ON p.id = t.project_id
             {WHERE_OVERLAPS}
              GROUP BY p.code, t.name
              ORDER BY p.code, t.name",
        ))?;
        let rows = stmt.query_map(params![from, to, now], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)? as u64,
            ))
        })?;
        collect_rows(rows)
    }

    /// Reads one session back, joined to its task and project.
    fn detail_for(&self, id: i64) -> Result<SessionDetail> {
        self.conn
            .query_row(
                &format!("{SELECT_DETAIL} WHERE s.id = ?1"),
                params![id],
                to_detail,
            )
            .optional()?
            .ok_or(WamtError::SessionNotFound(id))
    }

    /// A session cannot end before it starts.
    fn check_span(start: i64, end: i64) -> Result<()> {
        if end < start {
            return Err(WamtError::Input(format!(
                "{} ends before {} — a session cannot run backwards",
                time::fmt_moment(start),
                time::fmt_moment(end)
            )));
        }
        Ok(())
    }

    /// The running session has no end yet, so it stretches into the future.
    /// Anything that touches that stretch belongs to the timer, not to you.
    fn check_not_inside_running(&self, start: i64, end: i64, ignore_id: Option<i64>) -> Result<()> {
        let Some(open) = self.active()? else {
            return Ok(());
        };
        if ignore_id == Some(open.session.id) || end < open.session.start {
            return Ok(());
        }
        Err(WamtError::Input(format!(
            "{} to {} overlaps the running session ({} / {}, started {}); stop it first",
            time::fmt_clock(start),
            time::fmt_clock(end),
            open.project.code,
            open.task.name,
            time::fmt_moment(open.session.start)
        )))
    }

    // --------------------------------------------------------------- reporting

    /// (project code, seconds worked) for finished sessions.
    pub fn seconds_by_project(&self, from: i64) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.code, sum(s.end - s.start) AS worked
               FROM session s JOIN task t ON t.id = s.task_id JOIN project p ON p.id = t.project_id
              WHERE s.end IS NOT NULL AND s.start >= ?1
              GROUP BY p.code ORDER BY worked DESC",
        )?;
        let rows = stmt.query_map(params![from], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
        })?;
        collect_rows(rows)
    }

    /// (project code, task name, seconds worked).
    pub fn seconds_by_task(&self, from: i64) -> Result<Vec<(String, String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.code, t.name, sum(s.end - s.start) AS worked
               FROM session s JOIN task t ON t.id = s.task_id JOIN project p ON p.id = t.project_id
              WHERE s.end IS NOT NULL AND s.start >= ?1
              GROUP BY p.code, t.name ORDER BY worked DESC",
        )?;
        let rows = stmt.query_map(params![from], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)? as u64,
            ))
        })?;
        collect_rows(rows)
    }

    /// Distinct task names ever used, with how many projects use each. Feeds
    /// the "am I naming the same work differently?" analysis.
    pub fn task_names(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT name FROM task ORDER BY name")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        collect_rows(rows)
    }

    // ------------------------------------------------------------- destructive

    /// `wamt data reset`. Returns how many rows were removed.
    ///
    /// The remembered settings go with the rows: "reset" means start over,
    /// and the theme or the day count the window remembered is part of what
    /// is being thrown away, wherever the version that remembered them kept
    /// them.
    pub fn delete_all(&self) -> Result<usize> {
        let mut removed = 0;
        for table in ["session", "task", "project"] {
            removed += self.conn.execute(&format!("DELETE FROM {table}"), [])?;
        }
        match std::fs::remove_file(self.settings.path()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn store() -> SqliteStore {
        SqliteStore::memory().expect("in-memory db")
    }

    /// A unique path under the system temp dir. Only the tests that reopen a
    /// file need one: an in-memory database disappears when it is closed, and
    /// those tests are about closing and reopening a real file.
    fn temp_db_path(label: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos();
        std::env::temp_dir().join(format!("wamt-{label}-{}-{nanos}.db", std::process::id()))
    }

    #[test]
    fn start_then_stop_keeps_one_task_and_two_sessions() {
        let mut s = store();
        s.start("MMSNET001", "development", 1_000, false).unwrap();
        s.stop(Some("MMSNET001"), Some("development"), 1_600)
            .unwrap();
        s.start("MMSNET001", "development", 2_000, false).unwrap();
        s.stop(None, None, 2_300).unwrap();

        let sessions = s.sessions_since(0).unwrap();
        assert_eq!(sessions.len(), 2, "two runs of the same task");
        assert_eq!(sessions[0].task.id, sessions[1].task.id, "same task row");
        assert_eq!(s.tasks("MMSNET001").unwrap().len(), 1);
    }

    #[test]
    fn switch_moves_the_timer_between_tasks() {
        let mut s = store();
        s.start("TSSTEN006", "development", 1_000, false).unwrap();
        s.start("TSSTEN006", "documentation", 1_500, true).unwrap();

        let active = s.active().unwrap().expect("something running");
        assert_eq!(active.task.name, "documentation");

        s.stop(None, None, 1_800).unwrap();
        let worked: Vec<(String, u64)> = s
            .sessions_since(0)
            .unwrap()
            .iter()
            .map(|d| (d.task.name.clone(), d.session.duration_secs(0)))
            .collect();
        assert_eq!(
            worked,
            vec![
                ("development".to_string(), 500),
                ("documentation".to_string(), 300)
            ]
        );
    }

    #[test]
    fn starting_the_same_task_twice_is_an_error_not_a_duplicate() {
        let mut s = store();
        s.start("SMPLIC008R1", "testing", 1_000, false).unwrap();
        let again = s.start("SMPLIC008R1", "testing", 1_100, false);
        assert!(matches!(again, Err(WamtError::AlreadyRunning { .. })));
        assert_eq!(s.session_count().unwrap(), 1);
    }

    #[test]
    fn starting_a_different_task_without_switch_is_refused() {
        let mut s = store();
        s.start("VMSGAC010", "development", 1_000, false).unwrap();
        let err = s.start("VMSGAC010", "reviewing", 1_100, false).unwrap_err();
        assert!(matches!(err, WamtError::SomethingElseRunning { .. }));
    }

    #[test]
    fn a_half_typed_name_lands_on_the_project_it_is_the_start_of() {
        let mut s = store();
        s.start("MMSNET001", "development", 1_000, false).unwrap();
        s.stop(None, None, 2_000).unwrap();
        let row = s.log_session("mms", "testing", 3_000, 4_000).unwrap();
        assert_eq!(row.project.code, "MMSNET001");
        assert_eq!(s.projects().unwrap().len(), 1);
    }

    #[test]
    fn starting_a_half_typed_name_reuses_the_project_it_names() {
        let mut s = store();
        s.start("MMSNET001", "development", 1_000, false).unwrap();
        s.stop(None, None, 2_000).unwrap();
        let started = s.start("mms", "testing", 3_000, false).unwrap();
        assert_eq!(started.project.code, "MMSNET001");
        assert_eq!(s.projects().unwrap().len(), 1, "one project, not two");
    }

    #[test]
    fn a_name_that_matches_nothing_becomes_a_new_project() {
        let mut s = store();
        let row = s
            .log_session("billing", "documentation", 1_000, 3_700)
            .unwrap();
        assert_eq!(row.project.code, "BILLING");
    }

    #[test]
    fn a_name_that_could_be_two_projects_is_refused() {
        let mut s = store();
        s.log_session("MMSNET001", "documentation", 1_000, 2_000)
            .unwrap();
        s.log_session("MMSNET002", "documentation", 1_000, 2_000)
            .unwrap();
        let err = s
            .log_session("mms", "documentation", 1_000, 2_000)
            .unwrap_err();
        assert!(matches!(err, WamtError::AmbiguousProject { .. }), "{err}");
        assert_eq!(s.session_count().unwrap(), 2);
    }

    #[test]
    fn a_name_with_stray_characters_is_refused() {
        let mut s = store();
        assert!(matches!(
            s.log_session("billing/2024", "documentation", 1_000, 2_000),
            Err(WamtError::Input(_))
        ));
    }

    // ------------------------------------------------------- manual rows

    #[test]
    fn a_manual_row_is_one_session_with_both_times_set() {
        let mut s = store();
        let row = s
            .log_session("MMSNET001", "documentation", 1_000, 3_700)
            .unwrap();
        assert_eq!(row.session.end, Some(3_700));
        assert_eq!(row.session.duration_secs(9_999), 2_700);
        assert_eq!(s.total_secs_between(0, 10_000).unwrap(), 2_700);
    }

    #[test]
    fn a_row_cannot_end_before_it_starts() {
        let mut s = store();
        let err = s
            .log_session("MMSNET001", "documentation", 3_700, 1_000)
            .unwrap_err();
        assert!(matches!(err, WamtError::Input(_)));
        assert_eq!(s.session_count().unwrap(), 0);
    }

    #[test]
    fn a_manual_row_cannot_overlap_the_running_timer() {
        let mut s = store();
        s.start("TSSTEN006", "testing", 1_000, false).unwrap();
        // 900..1_500 covers the moment the timer started
        assert!(matches!(
            s.log_session("TSSTEN006", "testing", 900, 1_500),
            Err(WamtError::Input(_))
        ));
        // 100..900 finished before the timer started, so it is fine
        assert!(s.log_session("TSSTEN006", "testing", 100, 900).is_ok());
    }

    #[test]
    fn editing_a_row_can_move_it_to_another_task() {
        let mut s = store();
        let row = s
            .log_session("MMSNET001", "development", 1_000, 2_000)
            .unwrap();
        // Not a near miss of `development` on purpose: a near miss would be
        // read back as the task that is already stored (see the task-name tests
        // below), which is the opposite of moving the row.
        let fixed = s
            .update_session(row.session.id, "MMSNET001", "documentation", 1_000, 2_500)
            .unwrap();
        assert_eq!(fixed.task.name, "documentation");
        assert_eq!(fixed.session.duration_secs(9_999), 1_500);
        assert_eq!(s.session_count().unwrap(), 1);
    }

    #[test]
    fn deleting_a_row_that_is_not_there_says_so() {
        let mut s = store();
        assert!(matches!(
            s.delete_session(404),
            Err(WamtError::SessionNotFound(404))
        ));
    }

    #[test]
    fn a_rejected_update_leaves_the_row_exactly_as_it_was() {
        // Every way an edit can be refused has to refuse *before* writing:
        // the GUI table keeps showing the old values, so a failed save must not
        // half-apply (new task, old times, or worse).
        let mut s = store();
        let before = s
            .log_session("MMSNET001", "development", 1_000, 2_000)
            .unwrap();

        // A session id that is not in the database.
        assert!(matches!(
            s.update_session(404, "MMSNET001", "development", 1_000, 2_000),
            Err(WamtError::SessionNotFound(404))
        ));
        // A span that runs backwards.
        assert!(matches!(
            s.update_session(before.session.id, "MMSNET001", "development", 2_000, 1_000),
            Err(WamtError::Input(_))
        ));
        // A span that lands on the running timer.
        s.start("MMSNET001", "testing", 5_000, false).unwrap();
        assert!(matches!(
            s.update_session(before.session.id, "MMSNET001", "development", 4_000, 6_000),
            Err(WamtError::Input(_))
        ));

        let after = s.detail_for(before.session.id).unwrap();
        // `Session` derives PartialEq, so this compares id, task_id, start, end
        // and source together: nothing moved, including where the row came from.
        assert_eq!(after.session, before.session);
        assert_eq!(after.task.id, before.task.id);
        assert_eq!(after.project.code, before.project.code);
        // 2, not 3: the refusals added no rows, only the timer did.
        assert_eq!(s.session_count().unwrap(), 2);
    }

    #[test]
    fn sessions_between_only_returns_the_window_it_was_given() {
        let mut s = store();
        s.log_session("MMSNET001", "development", 100, 200).unwrap();
        s.log_session("MMSNET001", "development", 5_000, 5_100)
            .unwrap();
        let rows = s.sessions_between(1_000, 10_000).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session.start, 5_000);
    }

    // ------------------------------------------------------- where the row came from

    #[test]
    fn the_source_column_says_who_made_the_row() {
        let mut s = store();
        let typed = s
            .log_session("MMSNET001", "documentation", 1_000, 2_000)
            .unwrap();
        assert_eq!(typed.session.source, SOURCE_MANUAL);

        s.start("MMSNET001", "development", 3_000, false).unwrap();
        let running = s.active().unwrap().expect("something running");
        assert_eq!(running.session.source, SOURCE_TIMER);

        // Read both back from the file rather than trusting the value the write
        // returned: that is what proves the column was actually stored.
        let mut sources: Vec<String> = s
            .sessions_since(0)
            .unwrap()
            .iter()
            .map(|d| d.session.source.clone())
            .collect();
        sources.sort();
        assert_eq!(
            sources,
            vec![SOURCE_MANUAL.to_string(), SOURCE_TIMER.to_string()]
        );
    }

    #[test]
    fn a_typo_in_a_task_name_lands_on_the_task_that_is_already_stored() {
        let mut s = store();
        for at in [1_000, 2_000, 3_000] {
            s.log_session("MMSNET001", "development", at, at + 600)
                .unwrap();
        }
        let row = s.start("MMSNET001", "developmnt", 5_000, false).unwrap();
        assert_eq!(row.task.name, "development");
        assert_eq!(
            s.tasks("MMSNET001").unwrap().len(),
            1,
            "one typo does not start a second task"
        );
    }

    #[test]
    fn an_abbreviation_that_could_be_two_tasks_is_stored_as_typed() {
        let mut s = store();
        s.log_session("MMSNET001", "development", 1_000, 1_600)
            .unwrap();
        s.log_session("MMSNET001", "devops", 2_000, 2_600).unwrap();
        let row = s.log_session("MMSNET001", "dev", 3_000, 3_600).unwrap();
        assert_eq!(
            row.task.name, "dev",
            "the hour is kept, the coin is not tossed"
        );
        assert_eq!(s.tasks("MMSNET001").unwrap().len(), 3);
    }

    #[test]
    fn a_task_name_nobody_has_used_before_is_created() {
        let mut s = store();
        s.log_session("MMSNET001", "development", 1_000, 1_600)
            .unwrap();
        let row = s
            .log_session("MMSNET001", "reviewing", 2_000, 2_600)
            .unwrap();
        assert_eq!(row.task.name, "reviewing");
        assert_eq!(s.tasks("MMSNET001").unwrap().len(), 2);
    }

    #[test]
    fn a_task_name_is_only_matched_against_the_tasks_of_its_own_project() {
        let mut s = store();
        s.log_session("MMSNET001", "development", 1_000, 1_600)
            .unwrap();
        let row = s
            .log_session("TSSTEN006", "developmnt", 2_000, 2_600)
            .unwrap();
        assert_eq!(
            row.task.name, "developmnt",
            "MMSNET001's development is not a candidate here"
        );
        assert_eq!(s.tasks("TSSTEN006").unwrap().len(), 1);
    }

    #[test]
    fn task_names_by_use_answers_the_most_used_task_first() {
        let mut s = store();
        s.log_session("MMSNET001", "debugging", 0, 600).unwrap();
        for at in [1_000, 2_000, 3_000] {
            s.log_session("MMSNET001", "development", at, at + 600)
                .unwrap();
        }
        for at in [4_000, 5_000] {
            s.log_session("MMSNET001", "testing", at, at + 600).unwrap();
        }
        s.log_session("TSSTEN006", "documentation", 6_000, 6_600)
            .unwrap();

        assert_eq!(
            s.task_names_by_use(Some("MMSNET001")).unwrap(),
            vec!["development", "testing", "debugging"]
        );
        assert_eq!(
            s.task_names_by_use(Some("tssten006")).unwrap(),
            vec!["documentation"],
            "the project code is read the way the project table stores it"
        );
        assert_eq!(
            s.task_names_by_use(None).unwrap(),
            vec!["development", "testing", "documentation", "debugging"],
            "pooled: a tie in sessions goes to the most recent one"
        );
        assert!(s.task_names_by_use(Some("NOSUCH")).unwrap().is_empty());
    }

    #[test]
    fn editing_a_row_does_not_change_how_it_was_made() {
        let mut s = store();
        let typed = s
            .log_session("MMSNET001", "developmnt", 1_000, 2_000)
            .unwrap();
        let edited = s
            .update_session(typed.session.id, "MMSNET001", "development", 1_000, 2_500)
            .unwrap();
        assert_eq!(edited.session.source, SOURCE_MANUAL);

        // A timer row stays a timer row too, even after being moved.
        s.start("TSSTEN006", "testing", 3_000, false).unwrap();
        let timed = s.stop(None, None, 3_600).unwrap();
        let moved = s
            .update_session(timed.session.id, "TSSTEN006", "debugging", 3_000, 3_900)
            .unwrap();
        assert_eq!(moved.session.source, SOURCE_TIMER);
    }

    #[test]
    fn a_row_that_crosses_midnight_belongs_to_both_days() {
        // The rule (see `WHERE_OVERLAPS`): a session shows up in every day it
        // touches, because "did I work on this on the 25th?" is answered by
        // overlap, not by where the start happened to fall.
        /// The half-open window `[midnight, next midnight)` for one day.
        fn window(day: NaiveDate) -> (i64, i64) {
            (
                time::day_start(day),
                time::day_start(day + chrono::TimeDelta::days(1)),
            )
        }

        let mut s = store();
        let day1 = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let day2 = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let day3 = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();

        let start = time::parse_clock_on_day("23:00", day1).unwrap();
        let end = time::parse_clock_on_day("01:00", day2).unwrap();
        let row = s
            .log_session("MMSNET001", "development", start, end)
            .unwrap();

        for day in [day1, day2] {
            let (from, to) = window(day);
            let rows = s.sessions_between(from, to).unwrap();
            assert_eq!(rows.len(), 1, "{day} should list the straddling row");
            assert_eq!(rows[0].session.id, row.session.id);
            // The whole session is counted on each day it touches; splitting it
            // would invent rows that were never worked.
            assert_eq!(s.total_secs_between(from, to).unwrap(), 2 * 3_600);
        }

        let (from, to) = window(day3);
        assert!(
            s.sessions_between(from, to).unwrap().is_empty(),
            "the next day is untouched"
        );
        assert_eq!(s.total_secs_between(from, to).unwrap(), 0);
    }

    #[test]
    fn secs_by_task_between_groups_only_the_rows_that_touch_the_window() {
        let mut s = store();
        s.log_session("MMSNET001", "documentation", 0, 500).unwrap();
        s.log_session("MMSNET001", "development", 1_000, 2_000)
            .unwrap();
        s.log_session("MMSNET001", "testing", 3_000, 3_600).unwrap();
        s.log_session("TSSTEN006", "development", 4_000, 4_900)
            .unwrap();
        s.log_session("MMSNET001", "development", 20_000, 21_000)
            .unwrap();
        assert_eq!(
            s.secs_by_task_between(1_000, 10_000, 0).unwrap(),
            vec![
                ("MMSNET001".to_string(), "development".to_string(), 1_000),
                ("MMSNET001".to_string(), "testing".to_string(), 600),
                ("TSSTEN006".to_string(), "development".to_string(), 900),
            ],
            "the row before and the row after the window are left out"
        );
    }

    #[test]
    fn secs_by_task_between_counts_an_open_timer_up_to_now() {
        let mut s = store();
        s.start("MMSNET001", "development", 1_000, false).unwrap();
        assert_eq!(
            s.secs_by_task_between(0, 10_000, 1_600).unwrap(),
            vec![("MMSNET001".to_string(), "development".to_string(), 600)]
        );
        assert_eq!(
            s.secs_by_task_between(0, 10_000, 2_000).unwrap(),
            vec![("MMSNET001".to_string(), "development".to_string(), 1_000)],
            "the same timer read later has run longer"
        );
    }

    #[test]
    fn secs_by_task_between_adds_up_to_the_total_of_the_day_table() {
        let mut s = store();
        let day1 = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let day2 = day1.succ_opt().unwrap();
        s.log_session(
            "MMSNET001",
            "development",
            time::parse_clock_on_day("09:00", day1).unwrap(),
            time::parse_clock_on_day("10:00", day1).unwrap(),
        )
        .unwrap();
        s.log_session(
            "TSSTEN006",
            "testing",
            time::parse_clock_on_day("10:00", day1).unwrap(),
            time::parse_clock_on_day("11:30", day1).unwrap(),
        )
        .unwrap();
        // straddles midnight, so it belongs to day1 and day2 whole
        s.log_session(
            "MMSNET001",
            "documentation",
            time::parse_clock_on_day("23:00", day1).unwrap(),
            time::parse_clock_on_day("01:00", day2).unwrap(),
        )
        .unwrap();

        for day in [day1, day2] {
            let from = time::day_start(day);
            let to = time::day_start(day + chrono::TimeDelta::days(1));
            let rows = s.secs_by_task_between(from, to, time::now_secs()).unwrap();
            let sum: u64 = rows.iter().map(|(_, _, secs)| *secs).sum();
            assert_eq!(sum, s.total_secs_between(from, to).unwrap(), "{day}");
        }
    }

    // ------------------------------------------------------------- settings

    /// A unique settings-file path: what these tests migrate and reset lives
    /// beside the test's own database, never in the real data directory.
    fn temp_settings_path(label: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos();
        std::env::temp_dir().join(format!("wamt-{label}-{}-{nanos}.toml", std::process::id()))
    }

    #[test]
    fn an_old_settings_table_moves_into_the_file_and_is_gone() {
        let db = temp_db_path("import");
        let settings = temp_settings_path("import");
        std::fs::remove_file(&settings).ok();
        {
            // The version 3 shape: today's tables plus the settings table,
            // with two keys the window had remembered.
            let old = Connection::open(&db).expect("old database");
            old.execute_batch(SCHEMA_V1).unwrap();
            old.execute_batch(
                "CREATE TABLE settings (key TEXT NOT NULL PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO settings (key, value) VALUES ('theme', 'dark'), ('days', '30');
                 PRAGMA user_version = 3;",
            )
            .unwrap();
            old.execute("INSERT INTO project (code) VALUES ('MMSNET001')", [])
                .unwrap();
            old.execute(
                "INSERT INTO task (project_id, name) VALUES (1, 'development')",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO session (task_id, start, end, source) VALUES (1, 1_000, 1_600, 'timer')",
                [],
            )
            .unwrap();
        }

        let store = SqliteStore::open_with_settings(&db, &settings).expect("the reopen migrates");
        assert_eq!(
            std::fs::read_to_string(&settings).expect("the file was written"),
            "days = \"30\"\ntheme = \"dark\"\n",
            "the rows crossed over whole, in key order"
        );
        let left: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'settings'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "the table is gone once its rows are safe");
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        assert_eq!(store.session_count().unwrap(), 1, "the old row stayed");
        drop(store);

        // A second open finds nothing left to do: the file keeps its bytes.
        let again = SqliteStore::open_with_settings(&db, &settings).expect("reopen");
        assert_eq!(
            std::fs::read_to_string(&settings).unwrap(),
            "days = \"30\"\ntheme = \"dark\"\n",
            "the import is a one-time move, not a sync"
        );
        assert_eq!(again.session_count().unwrap(), 1);
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn the_file_keeps_its_own_answers_where_the_table_disagrees() {
        let db = temp_db_path("conflict");
        let settings = temp_settings_path("conflict");
        std::fs::remove_file(&settings).ok();
        {
            let old = Connection::open(&db).expect("old database");
            old.execute_batch(SCHEMA_V1).unwrap();
            old.execute_batch(
                "CREATE TABLE settings (key TEXT NOT NULL PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO settings (key, value) VALUES ('theme', 'dark'), ('days', '30');
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        }
        // Somebody wrote a file while the old database sat there.
        let mut file = SettingsFile::open(&settings);
        file.set("theme", "light").unwrap();

        SqliteStore::open_with_settings(&db, &settings).expect("the reopen migrates");
        assert_eq!(
            std::fs::read_to_string(&settings).unwrap(),
            "days = \"30\"\ntheme = \"light\"\n",
            "the file is the fresh store: its own answer stands, a key it lacks arrives"
        );
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn a_new_database_grows_neither_the_table_nor_the_file() {
        let db = temp_db_path("fresh");
        let settings = temp_settings_path("fresh");
        std::fs::remove_file(&settings).ok();
        let store = SqliteStore::open_with_settings(&db, &settings).expect("a fresh file");
        let left: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'settings'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            left, 0,
            "the settings table is no part of the current shape"
        );
        assert!(
            !settings.exists(),
            "a run with nothing to import writes nothing"
        );
        std::fs::remove_file(&db).ok();
    }

    #[test]
    fn a_reset_takes_the_settings_file_with_the_rows() {
        let db = temp_db_path("reset");
        let settings = temp_settings_path("reset");
        let mut s = SqliteStore::open_with_settings(&db, &settings).unwrap();
        s.log_session("MMSNET001", "development", 1_000, 2_000)
            .unwrap();
        SettingsFile::open(&settings).set("theme", "dark").unwrap();
        s.delete_all().unwrap();
        assert_eq!(s.session_count().unwrap(), 0, "the rows are gone");
        assert!(
            !settings.exists(),
            "what the window remembered is part of what reset throws away"
        );
        std::fs::remove_file(&db).ok();
    }

    // ------------------------------------------------------------- migrations

    /// How version 1 looked on disk. It lives here rather than in `schema.rs`
    /// because the live schema has moved on: this text exists only to build an
    /// old database and prove the upgrade keeps it.
    const SHIPPED_V1: &str = r#"
CREATE TABLE project (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    code        TEXT    NOT NULL UNIQUE,
    description TEXT
);
CREATE TABLE task (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,
    UNIQUE (project_id, name)
);
CREATE TABLE session (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    start   INTEGER NOT NULL,
    end     INTEGER
);
"#;

    #[test]
    fn a_database_from_before_the_settings_table_stays_without_one() {
        let path = temp_db_path("no-settings");
        let settings = temp_settings_path("no-settings");
        std::fs::remove_file(&settings).ok();
        {
            // Today's tables are exactly what version 2 looked like now that
            // the settings table is gone: the reopen only has the version
            // number to fix.
            let old = Connection::open(&path).expect("old database");
            old.execute_batch(SCHEMA_V1).unwrap();
            old.execute_batch("PRAGMA user_version = 2;").unwrap();
            old.execute("INSERT INTO project (code) VALUES ('MMSNET001')", [])
                .unwrap();
            old.execute(
                "INSERT INTO task (project_id, name) VALUES (1, 'development')",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO session (task_id, start, end, source) VALUES (1, 1_000, 1_600, 'timer')",
                [],
            )
            .unwrap();
        }

        let store = SqliteStore::open_with_settings(&path, &settings).expect("reopen");
        let left: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'settings'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            left, 0,
            "a database that never had the table never gains one"
        );
        assert!(!settings.exists(), "there was nothing to import");
        assert_eq!(store.session_count().unwrap(), 1, "the old row stayed");

        // Close the file and open it again: the version number says the
        // upgrade stuck.
        drop(store);
        let again = SqliteStore::open_with_settings(&path, &settings).expect("reopen");
        let version: i64 = again
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_version_1_database_is_upgraded_in_place() {
        let path = temp_db_path("migrate");
        {
            let old = Connection::open(&path).expect("old database");
            old.execute_batch(SHIPPED_V1).unwrap();
            old.execute_batch("PRAGMA user_version = 1;").unwrap();
            old.execute("INSERT INTO project (code) VALUES ('MMSNET001')", [])
                .unwrap();
            old.execute(
                "INSERT INTO task (project_id, name) VALUES (1, 'development')",
                [],
            )
            .unwrap();
            // A row written before `source` existed. The upgrade must give it a
            // value without rewriting anything else.
            old.execute(
                "INSERT INTO session (task_id, start, end) VALUES (1, 1_000, 1_600)",
                [],
            )
            .unwrap();
        }

        let mut store = SqliteStore::open_with_settings(&path, &temp_settings_path("migrate"))
            .expect("reopening upgrades the file");
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION, "the file moved up a version");

        let rows = store.sessions_since(0).unwrap();
        assert_eq!(rows.len(), 1, "the old row survived");
        assert_eq!(rows[0].session.start, 1_000);
        assert_eq!(rows[0].session.end, Some(1_600));
        assert_eq!(rows[0].task.name, "development");
        assert_eq!(
            rows[0].session.source, SOURCE_TIMER,
            "everything made before the column existed came from the timer"
        );

        // The upgraded file still takes new rows on both paths.
        store.start("MMSNET001", "testing", 2_000, false).unwrap();
        store.stop(None, None, 2_300).unwrap();
        store
            .log_session("MMSNET001", "documentation", 3_000, 3_300)
            .unwrap();
        assert_eq!(store.session_count().unwrap(), 3);
        std::fs::remove_file(&path).ok();
    }
}
