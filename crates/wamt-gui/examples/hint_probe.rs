//! Stand-in for the draft row: half-typed project and task names, and what the
//! two hints say about each. Shows the naming rules without anyone typing.
//! Build: cargo check -p wamt-gui --example hint_probe
//! Run:   cargo run -p wamt-gui --example hint_probe
// draft.rs is the real one from the GUI; this probe only uses part of it.
#![allow(dead_code)]
#[path = "../src/draft.rs"]
mod draft;

use draft::Draft;
use iced::widget::{column, rule, text};
use iced::{Element, Task};

const KNOWN: [&str; 3] = ["MMSNET001", "MMSNET002", "BILLING"];
/// The tasks this project already uses, most used first.
const USED: [&str; 3] = ["development", "devops", "reviewing"];

/// What each half-typed pair of cells leads to, one line per cell.
struct Probe {
    header: String,
    rows: Vec<String>,
}

fn new() -> Probe {
    let known: Vec<String> = KNOWN.iter().map(|name| name.to_string()).collect();
    let used: Vec<String> = USED.iter().map(|name| name.to_string()).collect();

    let mut rows = Vec::new();
    for (project, task) in [
        ("mmsnet001", "development"),
        ("mms net 001", "developmnt"),
        ("001", "dev"),
        ("mms", ""),
        ("billing", "reviewing"),
        ("mmsnet003", "nightly"),
    ] {
        let cell = Draft {
            project: project.to_string(),
            task: task.to_string(),
            ..Draft::default()
        };
        rows.push(format!(
            "project {project:12} {}",
            cell.project_hint(&known).as_deref().unwrap_or("(exact)")
        ));
        rows.push(format!(
            "task    {task:12} {}",
            cell.task_hint(&used).as_deref().unwrap_or("(as typed)")
        ));
    }

    Probe {
        header: format!(
            "projects on record: {}\ntasks on record:    {}",
            known.join(", "),
            used.join(", ")
        ),
        rows,
    }
}

fn update(_: &mut Probe, _: ()) -> Task<()> {
    Task::none()
}

fn view(state: &Probe) -> Element<'_, ()> {
    let items = std::iter::once(text(state.header.clone()).size(16).into())
        .chain(std::iter::once(rule::horizontal(1.0).into()))
        .chain(state.rows.iter().map(|line| text(line.clone()).into()))
        .collect::<Vec<Element<'_, ()>>>();
    column(items).spacing(10).padding(24).into()
}

fn main() -> iced::Result {
    iced::application(new, update, view).run()
}
