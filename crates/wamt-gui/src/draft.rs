//! The one empty row at the bottom of the table, and what it takes to turn it
//! into a real session.
//!
//! No iced types in here on purpose: "what does a half-typed row mean?" is the
//! part a human wants to check, and it is much easier to check with a test than
//! with a window open.

use wamt_core::{Guess, Project, Result, SessionDetail, SqliteStore, Task, WamtError, time};

/// Four text cells, exactly as they sit on the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub project: String,
    pub task: String,
    pub start: String,
    pub end: String,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        [
            self.project.as_str(),
            self.task.as_str(),
            self.start.as_str(),
            self.end.as_str(),
        ]
        .iter()
        .all(|field| field.trim().is_empty())
    }

    /// Writes the row, or explains why it cannot.
    ///
    /// The project is passed as typed: the store works out which project it
    /// names, so a half-typed name finds an existing project instead of being
    /// refused.
    ///
    /// `None` means "there was nothing to add": pressing Add on a row nobody
    /// typed in is not an error, and it must not create a row of nothing.
    pub fn commit(&self, store: &mut SqliteStore, now: i64) -> Result<Option<SessionDetail>> {
        if self.is_empty() {
            return Ok(None);
        }
        let task = if self.task.trim().is_empty() {
            "work"
        } else {
            self.task.trim()
        };
        let start = Self::at(&self.start, now)?;
        let end = Self::at(&self.end, now)?;
        store.log_session(&self.project, task, start, end).map(Some)
    }

    /// Fills the cells from a stored row so a human can fix it. An open timer has
    /// no end, so its cell stays empty: empty means now, which is how you close a
    /// timer you forgot to stop.
    ///
    /// The times are written with seconds. A cell is something the human may
    /// leave untouched, so it has to hold the whole time the row holds, not the
    /// minute it rounds to.
    pub fn load(&mut self, project: &str, task: &str, start: i64, end: Option<i64>) {
        self.project = project.to_string();
        self.task = task.to_string();
        self.start = time::fmt_clock_secs(start);
        self.end = end.map(time::fmt_clock_secs).unwrap_or_default();
    }

    /// Rewrites the stored row `id`. Same rules as `commit`: an empty task is
    /// "work", an empty time is now, a project that names nothing existing starts
    /// a new project.
    ///
    /// `is_empty` is deliberately not consulted. Pressing Save on a row you have
    /// cleared out is a mistake, and the only honest answer to it is an error:
    /// silently keeping the old row would look like the save worked.
    pub fn commit_edit(&self, store: &mut SqliteStore, id: i64, now: i64) -> Result<SessionDetail> {
        // Checked here rather than left to the store so the message says "your
        // project cell is empty" instead of "project '' does not exist".
        if self.project.trim().is_empty() {
            return Err(WamtError::Input("a row needs a project".to_string()));
        }
        // One empty time cell means now, which is what you want when you are
        // stopping a row you forgot to stop. Both empty is an accident: it would
        // replace a real session with a zero-length one at this instant.
        if self.start.trim().is_empty() && self.end.trim().is_empty() {
            return Err(WamtError::Input(
                "an edit needs a time: an empty cell means now".to_string(),
            ));
        }
        let task = if self.task.trim().is_empty() {
            "work"
        } else {
            self.task.trim()
        };
        let start = Self::at(&self.start, now)?;
        let end = Self::at(&self.end, now)?;
        store.update_session(id, &self.project, task, start, end)
    }

    /// What the project cell points at, so nobody has to remember how a
    /// project was named. Nothing to say when the name is already exact.
    pub fn project_hint(&self, known: &[String]) -> Option<String> {
        if self.project.trim().is_empty() {
            return None;
        }
        match Project::guess(&self.project, known) {
            Guess::Known(_) => None,
            Guess::Corrected(code) => Some(format!("-> {code}")),
            Guess::New(name) => Some(format!("new project: {name}")),
            Guess::Ambiguous { candidates, .. } => {
                Some(format!("which one? {}", candidates.join(", ")))
            }
        }
    }

    /// What the task cell points at, checked against the tasks this project
    /// already uses, most used first. The same job as `project_hint`, on the
    /// other half of the row.
    ///
    /// An empty cell names the likeliest task without changing what `Start`
    /// would do with it. A word that is exact, or that matches nothing, says
    /// nothing: a new task is what the human asked for, not a mistake.
    pub fn task_hint(&self, tasks: &[String]) -> Option<String> {
        if self.task.trim().is_empty() {
            return tasks.first().map(|name| format!("most used here: {name}"));
        }
        match Task::guess(&self.task, tasks) {
            Guess::Known(_) | Guess::New(_) => None,
            Guess::Corrected(name) => Some(format!("task: {name} (did you mean it?)")),
            Guess::Ambiguous { input, candidates } => Some(format!(
                "keeping {input}: could be {}",
                candidates.join(", ")
            )),
        }
    }

    /// A blank time means now: "the thing I am doing right this minute" is the
    /// common case, and nobody wants to look at a clock to type it.
    fn at(text: &str, now: i64) -> Result<i64> {
        if text.trim().is_empty() {
            Ok(now)
        } else {
            time::parse_clock_on_day(text, time::today())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wamt_core::{SOURCE_MANUAL, SOURCE_TIMER, WamtError};

    /// 2023-11-14 in the real world; only used as "the instant we pretend it is".
    const NOW: i64 = 1_700_000_000;

    fn draft(project: &str, task: &str, start: &str, end: &str) -> Draft {
        Draft {
            project: project.to_string(),
            task: task.to_string(),
            start: start.to_string(),
            end: end.to_string(),
        }
    }

    fn store() -> SqliteStore {
        SqliteStore::memory().expect("in-memory db")
    }

    /// A clock on the real today. `NOW` cannot be typed into a cell and read
    /// back: it is not on today's date, and `at` parses cells on today.
    fn today_at(clock: &str) -> i64 {
        time::parse_clock_on_day(clock, time::today()).expect("a clock")
    }

    #[test]
    fn blank_times_become_the_instant_we_were_given() {
        let mut store = store();
        let row = draft("MMSNET001", "development", "", "")
            .commit(&mut store, NOW)
            .unwrap()
            .expect("a row with a project is never empty");
        assert_eq!(row.session.start, NOW);
        assert_eq!(row.session.end, Some(NOW));
    }

    #[test]
    fn a_blank_task_is_called_work() {
        let mut store = store();
        let row = draft("MMSNET001", "", "09:00", "10:00")
            .commit(&mut store, NOW)
            .unwrap()
            .expect("a row with a project is never empty");
        assert_eq!(row.task.name, "work");
    }

    #[test]
    fn a_blank_project_is_refused_and_writes_nothing() {
        let mut store = store();
        let err = draft("  ", "development", "09:00", "10:00")
            .commit(&mut store, NOW)
            .unwrap_err();
        assert!(matches!(err, WamtError::Input(_)), "{err}");
        assert_eq!(store.session_count().unwrap(), 0);
    }

    #[test]
    fn a_half_typed_project_lands_on_the_project_it_starts_with() {
        let mut store = store();
        store
            .log_session("MMSNET001", "development", 0, 60)
            .unwrap();
        let row = draft("mms", "testing", "09:00", "10:00")
            .commit(&mut store, NOW)
            .unwrap()
            .expect("a row with a project is never empty");
        assert_eq!(row.project.code, "MMSNET001");
    }

    #[test]
    fn a_project_nobody_has_logged_before_is_created_as_typed() {
        let mut store = store();
        let row = draft("billing", "documentation", "09:00", "10:00")
            .commit(&mut store, NOW)
            .unwrap()
            .expect("a row with a project is never empty");
        assert_eq!(row.project.code, "BILLING");
    }

    #[test]
    fn a_row_that_ends_before_it_starts_is_refused() {
        let mut store = store();
        let err = draft("MMSNET001", "development", "10:00", "09:00")
            .commit(&mut store, NOW)
            .unwrap_err();
        assert!(matches!(err, WamtError::Input(_)), "{err}");
        assert_eq!(store.session_count().unwrap(), 0);
    }

    #[test]
    fn a_clock_that_is_not_a_clock_is_refused() {
        let mut store = store();
        assert!(
            draft("MMSNET001", "development", "10:70", "")
                .commit(&mut store, NOW)
                .is_err()
        );
        assert_eq!(store.session_count().unwrap(), 0);
    }

    #[test]
    fn the_hint_says_what_the_project_cell_means() {
        let known = ["MMSNET001".to_string(), "MMSNET002".to_string()];
        assert_eq!(draft("MMSNET001", "", "", "").project_hint(&known), None);
        assert_eq!(draft("mmsnet001", "", "", "").project_hint(&known), None);
        assert_eq!(
            draft("mms net 001", "", "", "").project_hint(&known),
            Some("-> MMSNET001".to_string())
        );
        assert_eq!(
            draft("001", "", "", "").project_hint(&known),
            Some("-> MMSNET001".to_string())
        );
        assert_eq!(
            draft("mms", "", "", "").project_hint(&known),
            Some("which one? MMSNET001, MMSNET002".to_string())
        );
        assert_eq!(
            draft("billing", "", "", "").project_hint(&known),
            Some("new project: BILLING".to_string())
        );
        assert_eq!(draft("", "", "", "").project_hint(&known), None);
    }

    #[test]
    fn the_hint_says_what_the_task_cell_means() {
        let used = ["development".to_string(), "testing".to_string()];
        assert_eq!(
            draft("MMSNET001", "development", "", "").task_hint(&used),
            None
        );
        assert_eq!(
            draft("MMSNET001", "Development", "", "").task_hint(&used),
            None,
            "the case a human typed is not a different task"
        );
        assert_eq!(
            draft("MMSNET001", "developmnt", "", "").task_hint(&used),
            Some("task: development (did you mean it?)".to_string())
        );
        assert_eq!(
            draft("MMSNET001", "reviewing", "", "").task_hint(&used),
            None,
            "a task nobody has used here is what the human asked for"
        );
        assert_eq!(
            draft("MMSNET001", "", "", "").task_hint(&used),
            Some("most used here: development".to_string())
        );
        assert_eq!(draft("MMSNET001", "", "", "").task_hint(&[]), None);
    }

    #[test]
    fn the_hint_names_the_tasks_an_abbreviation_could_be() {
        let used = ["development".to_string(), "devops".to_string()];
        assert_eq!(
            draft("MMSNET001", "dev", "", "").task_hint(&used),
            Some("keeping dev: could be development, devops".to_string()),
            "the row keeps what was typed, and says so"
        );
    }

    #[test]
    fn a_fully_blank_draft_inserts_nothing() {
        let mut store = store();
        assert!(Draft::default().is_empty());
        assert!(
            Draft::default().commit(&mut store, NOW).unwrap().is_none(),
            "nothing typed, nothing added"
        );
        assert_eq!(store.session_count().unwrap(), 0);
    }

    #[test]
    fn a_manual_row_shows_up_in_its_day() {
        let mut store = store();
        let row = draft("MMSNET001", "development", "09:00", "10:30")
            .commit(&mut store, NOW)
            .unwrap()
            .expect("a row with a project is never empty");
        assert_eq!(row.session.source, SOURCE_MANUAL);

        let today = time::today();
        let from = time::day_start(today);
        let to = time::day_start(today.succ_opt().unwrap_or(today));
        let rows = store.sessions_between(from, to).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session.id, row.session.id);

        let start = time::parse_clock_on_day("09:00", today).unwrap();
        let end = time::parse_clock_on_day("10:30", today).unwrap();
        assert_eq!(
            store.total_secs_between(from, to).unwrap(),
            (end - start) as u64
        );
    }

    // ------------------------------------------------------------- editing a row

    #[test]
    fn loading_a_row_fills_the_cells_exactly_as_stored() {
        let mut store = store();
        let row = store
            .log_session(
                "MMSNET001",
                "development",
                today_at("22:07:59"),
                today_at("22:30:00"),
            )
            .unwrap();

        let mut d = Draft::default();
        d.load(
            &row.project.code,
            &row.task.name,
            row.session.start,
            row.session.end,
        );
        assert_eq!(
            d,
            draft("MMSNET001", "development", "22:07:59", "22:30:00"),
            "the cells hold the row, not a rounded version of it"
        );

        // The point of the seconds: a Save nobody typed in must land on the same
        // instants the row already had.
        let saved = d.commit_edit(&mut store, row.session.id, NOW).unwrap();
        assert_eq!(saved.session.start, row.session.start);
        assert_eq!(saved.session.end, row.session.end);
    }

    #[test]
    fn loading_an_open_row_leaves_the_end_cell_empty() {
        let mut store = store();
        let running = store
            .start("MMSNET001", "development", today_at("09:00"), false)
            .unwrap();

        let mut d = Draft::default();
        d.load(
            &running.project.code,
            &running.task.name,
            running.session.start,
            running.session.end,
        );
        assert_eq!(d.start, "09:00:00");
        assert!(d.end.is_empty(), "an open row has no end to show");

        // Save with the end cell still empty: empty means now, so the timer
        // nobody stopped gets closed instead of staying open.
        let closed = d
            .commit_edit(&mut store, running.session.id, today_at("10:00"))
            .unwrap();
        assert_eq!(closed.session.end, Some(today_at("10:00")));
        assert!(
            store.active().unwrap().is_none(),
            "the row is no longer the running one"
        );
    }

    #[test]
    fn saving_an_edit_keeps_the_row_and_changes_the_times() {
        let mut store = store();
        // The row the user got: Add with the end cell empty means *now*, so the
        // session came out starting and ending at the same second.
        let zero_length = store
            .log_session("MMSNET001", "development", NOW, NOW)
            .unwrap();

        let fixed = draft("MMSNET001", "development", "22:07:59", "22:30:00")
            .commit_edit(&mut store, zero_length.session.id, NOW)
            .unwrap();

        assert_eq!(
            fixed.session.id, zero_length.session.id,
            "the row is fixed where it stands, not deleted and retyped"
        );
        assert_eq!(fixed.session.duration_secs(NOW), 22 * 60 + 1);
        assert_eq!(store.session_count().unwrap(), 1, "no second row appeared");
        assert_eq!(
            fixed.session.source, SOURCE_MANUAL,
            "an edit does not change how the row was made"
        );
    }

    #[test]
    fn saving_an_edit_can_move_the_row_to_another_project() {
        let mut store = store();
        store
            .log_session("MMSNET001", "development", 0, 60)
            .unwrap();
        let row = store
            .log_session("billing", "documentation", 100, 200)
            .unwrap();

        // Half-typed on purpose: fixing a row must not start a near-duplicate of
        // a project that is already stored.
        let moved = draft("mms", "documentation", "09:00", "10:00")
            .commit_edit(&mut store, row.session.id, NOW)
            .unwrap();

        assert_eq!(moved.project.code, "MMSNET001");
        assert_eq!(
            store.session_count().unwrap(),
            2,
            "the row moved, it did not split"
        );
        assert_eq!(
            store.projects().unwrap().len(),
            2,
            "BILLING stays and no third project is started"
        );
    }

    #[test]
    fn saving_an_edit_with_an_empty_project_writes_nothing() {
        let mut store = store();
        let row = store
            .log_session("MMSNET001", "development", 100, 200)
            .unwrap();

        let err = draft("  ", "development", "09:00", "10:00")
            .commit_edit(&mut store, row.session.id, NOW)
            .unwrap_err();
        assert_eq!(err.to_string(), "a row needs a project");

        let rows = store.sessions_since(0).unwrap();
        assert_eq!(rows.len(), 1, "no row was added");
        assert_eq!(rows[0].session.start, 100, "the row was not touched");
        assert_eq!(rows[0].session.end, Some(200));
    }

    #[test]
    fn saving_an_edit_with_both_time_cells_cleared_is_refused() {
        let mut store = store();
        let row = store
            .log_session(
                "MMSNET001",
                "development",
                today_at("09:00"),
                today_at("10:00"),
            )
            .unwrap();

        // Both cells empty is what an accidental Ctrl+A leaves behind. Blank
        // means now, so writing that back would throw away an hour of work.
        let err = draft("MMSNET001", "development", "", "")
            .commit_edit(&mut store, row.session.id, NOW)
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "an edit needs a time: an empty cell means now"
        );

        let rows = store.sessions_since(0).unwrap();
        assert_eq!(
            rows[0].session.start,
            today_at("09:00"),
            "the hour is still there"
        );
        assert_eq!(rows[0].session.end, Some(today_at("10:00")));
    }

    #[test]
    fn editing_a_timer_row_leaves_it_a_timer_row() {
        let mut store = store();
        let running = store
            .start("MMSNET001", "development", today_at("09:00"), false)
            .unwrap();
        assert_eq!(running.session.source, SOURCE_TIMER);

        let edited = draft("MMSNET001", "development", "09:00", "10:00")
            .commit_edit(&mut store, running.session.id, NOW)
            .unwrap();
        assert_eq!(
            edited.session.source, SOURCE_TIMER,
            "fixing a row by hand does not make it a hand-written row"
        );
    }

    #[test]
    fn saving_an_edit_that_ends_before_it_starts_is_refused() {
        let mut store = store();
        let row = store
            .log_session("MMSNET001", "development", 100, 200)
            .unwrap();

        let err = draft("MMSNET001", "development", "10:00", "09:00")
            .commit_edit(&mut store, row.session.id, NOW)
            .unwrap_err();
        assert!(matches!(err, WamtError::Input(_)), "{err}");

        let rows = store.sessions_since(0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session.start, 100, "a refused save changes nothing");
        assert_eq!(rows[0].session.end, Some(200));
    }
}
