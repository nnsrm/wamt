use serde::{Deserialize, Serialize};

/// `Session::source` for a row the timer opened and closed.
pub const SOURCE_TIMER: &str = "timer";

/// `Session::source` for a span a human typed in (`wamt log`, or an edit in the
/// GUI table). Worth storing because "did the machine see this, or did someone
/// remember it later?" changes how much you trust the row.
pub const SOURCE_MANUAL: &str = "manual";

/// One uninterrupted run of work on one task. This is the row that actually
/// holds time.
///
/// `end` is `Option` because an open timer has no end yet. In SQLite that
/// becomes `NULL`. This single decision is what makes "development ->
/// documentation -> development again" work: the two development runs are two
/// sessions pointing at the same task row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: i64,
    pub task_id: i64,
    pub start: i64,
    pub end: Option<i64>,
    /// One of `SOURCE_TIMER` / `SOURCE_MANUAL`. A plain `String` rather than an
    /// enum because it comes straight out of a TEXT column and old rows must
    /// keep working; the constants are what stop the literals spreading.
    pub source: String,
}

impl Session {
    pub fn is_open(&self) -> bool {
        self.end.is_none()
    }

    /// Seconds worked. `unwrap_or(now)` closes an open timer "as of now"
    /// without writing anything to the database.
    pub fn duration_secs(&self, now: i64) -> u64 {
        let stop = self.end.unwrap_or(now);
        // saturating_sub: if the system clock jumped backwards we get 0
        // instead of a panic on underflow (u64 cannot go negative).
        (stop - self.start).max(0) as u64
    }
}

/// The three rows joined together: one session plus the task and project it
/// belongs to. Without this type every caller would have to re-do the joins.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionDetail {
    pub project: crate::Project,
    pub task: crate::Task,
    pub session: Session,
}

/// The session that is running right now, if any (`session.end == None`).
pub type ActiveSession = SessionDetail;
