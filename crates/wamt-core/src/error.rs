//! One error type for the whole library.
//!
//! Your old code used `Result<(Task, usize), ()>`. `()` carries *no*
//! information, so every caller had to invent its own error message. An enum
//! like this one carries the *reason* and the *data* that caused it, so the
//! message is written once, here, next to the thing that can go wrong.
//!
//! `thiserror::Error` is a derive macro: it writes the `impl std::error::Error`
//! and `impl Display` for you, using the `#[error("...")]` strings as templates.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum WamtError {
    #[error("nothing is running right now")]
    NothingRunning,

    #[error("task '{project} / {task}' is already running since {started}")]
    AlreadyRunning {
        project: String,
        task: String,
        started: String,
    },

    #[error(
        "task '{other_project} / {other_task}' is still running (since {started}); use --switch to stop it and start this one"
    )]
    SomethingElseRunning {
        other_project: String,
        other_task: String,
        started: String,
    },

    #[error("project '{0}' does not exist")]
    ProjectNotFound(String),

    #[error("'{input}' could be more than one project: {}", candidates.join(", "))]
    AmbiguousProject {
        input: String,
        candidates: Vec<String>,
    },

    #[error("task '{name}' was not found in project '{project}'")]
    TaskNotFound { project: String, name: String },

    #[error("session {0} does not exist")]
    SessionNotFound(i64),

    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("settings file error: {0}")]
    Settings(#[from] toml::ser::Error),

    #[error("plugin '{name}' failed: {reason}")]
    Plugin { name: String, reason: String },

    #[error("{0}")]
    Input(String),
}

/// Shorthand so signatures read `Result<Task>` instead of
/// `Result<Task, WamtError>` everywhere.
pub type Result<T> = std::result::Result<T, WamtError>;
