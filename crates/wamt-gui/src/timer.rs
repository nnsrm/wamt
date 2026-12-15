//! What the `Start` button means, worked out from the input row's cells.
//!
//! No iced types in here: the three cases (typed cells, nothing typed, nothing
//! to fall back to) are the part worth checking, and a test checks them faster
//! than a window does.

use wamt_core::{Result, WamtError};

/// The task a session gets when the task cell is left empty, same as the CLI.
const DEFAULT_TASK: &str = "work";

/// The project and task to start, in the order the window should ask:
/// the cells as typed, then the last session in the database, then an error.
///
/// `last` is the project/task of the most recent session, or `None` when the
/// database holds no sessions at all.
pub fn start_target(
    draft_project: &str,
    draft_task: &str,
    last: Option<(&str, &str)>,
) -> Result<(String, String)> {
    let typed_project = cell(draft_project);
    let typed_task = cell(draft_task);

    // A typed project decides on its own: an empty task cell then means `work`,
    // not the task of whatever ran last.
    let Some(project) = typed_project else {
        let (project, task) = last.ok_or_else(|| {
            WamtError::Input("the project cell has to be filled first".to_string())
        })?;
        return Ok((project.to_string(), typed_task.unwrap_or(task).to_string()));
    };
    Ok((
        project.to_string(),
        typed_task.unwrap_or(DEFAULT_TASK).to_string(),
    ))
}

/// A cell as typed, or `None` when it is blank.
fn cell(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_wins_over_the_last_session() {
        let (project, task) =
            start_target("billing", "documentation", Some(("MMSNET001", "work"))).unwrap();
        assert_eq!(project, "billing");
        assert_eq!(task, "documentation");
    }

    #[test]
    fn an_empty_project_cell_starts_the_last_session_again() {
        let (project, task) = start_target("", "", Some(("MMSNET001", "development"))).unwrap();
        assert_eq!(project, "MMSNET001");
        assert_eq!(task, "development");
    }

    #[test]
    fn an_empty_task_cell_means_work_and_not_the_task_from_last_time() {
        let (_, task) = start_target("billing", "", Some(("MMSNET001", "development"))).unwrap();
        assert_eq!(task, DEFAULT_TASK);
        let (_, task) = start_target("billing", "   ", None).unwrap();
        assert_eq!(task, DEFAULT_TASK);
    }

    #[test]
    fn a_typed_task_still_gets_the_project_of_the_last_session() {
        let (project, task) =
            start_target("", "documentation", Some(("MMSNET001", "work"))).unwrap();
        assert_eq!(project, "MMSNET001");
        assert_eq!(task, "documentation");
    }

    #[test]
    fn with_nothing_typed_and_nothing_stored_there_is_no_project() {
        let err = start_target("", "", None).unwrap_err();
        assert!(matches!(err, WamtError::Input(_)), "{err}");
        assert_eq!(
            err.to_string(),
            "the project cell has to be filled first".to_string()
        );
    }
}
