//! The three tables. Read them top to bottom: project -> task -> session.
//! What the window remembers is no longer a table: it lives in
//! `settings.toml` beside the database, and version 4 drops the old table
//! after the store has moved its rows into the file.

/// The schema this build of wamt expects.
///
/// `user_version` is SQLite's built-in integer for "which schema am I on".
/// We bump it in `establish()` so that a future version of wamt can add columns
/// to an existing database instead of telling the user to delete it.
pub const SCHEMA_VERSION: i64 = 4;

/// The current table layout, in one step.
///
/// Every statement is `IF NOT EXISTS`, so this does double duty: on a brand-new
/// file it builds everything already at `SCHEMA_VERSION`, and on an old file the
/// tables that are already there are left alone while `MIGRATIONS` below brings
/// them up to date. A table an old file does not have yet is the exception: the
/// `IF NOT EXISTS` is what creates it there.
pub const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS project (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    code        TEXT    NOT NULL UNIQUE,
    description TEXT
);

CREATE TABLE IF NOT EXISTS task (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,
    UNIQUE (project_id, name)
);

CREATE TABLE IF NOT EXISTS session (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    start   INTEGER NOT NULL,
    -- NULL means "still running"
    end     INTEGER,
    -- 'timer' = opened by start/stop, 'manual' = typed in by a human.
    -- Not NULL and defaulted, so old rows get a sensible answer for free.
    source  TEXT    NOT NULL DEFAULT 'timer'
);

CREATE INDEX IF NOT EXISTS idx_session_task ON session(task_id);
CREATE INDEX IF NOT EXISTS idx_session_open ON session(end) WHERE end IS NULL;
"#;

/// The steps that turn an *existing* database into the current schema, oldest
/// first, each tagged with the version it produces. A step runs only when the
/// database is older than its tag, so a version 1 file gets the `ALTER TABLE`
/// and a version 3 file only the `DROP TABLE`.
///
/// Add to this list (and bump `SCHEMA_VERSION`) instead of editing `SCHEMA_V1`
/// alone: the old shape has to stay on record so old databases can still be
/// recognised. The settings table's `CREATE` steps left the record on purpose:
/// the only thing an old database still needs done to it is the drop, and the
/// store copies its rows into the file before any of this runs.
pub const MIGRATIONS: &[(i64, &str)] = &[
    (
        2,
        "ALTER TABLE session ADD COLUMN source TEXT NOT NULL DEFAULT 'timer';",
    ),
    (4, "DROP TABLE IF EXISTS settings;"),
];
