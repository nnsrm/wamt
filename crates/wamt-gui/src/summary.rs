//! The panel on the right: where today's hours went.
//!
//! It only draws. `wamt_core::analysis::day_summary` decides what is in the
//! day, in what order, and what the total is.

use iced::Element;
use iced::widget::{column, row, text};

use wamt_core::analysis::table::Table;

use crate::{GAP_CELL, Message, S_DATA, S_DAY};

const W_PROJECT: f32 = 110.0;
const W_WORKED: f32 = 70.0;
/// The narrowest TASK can be: below this the three columns stop being three
/// columns, so this is the narrowest box worth handing the panel. A window that
/// cannot give `MIN_WIDTH` has to change the frame or raise its floor, and
/// `summary_width` and the test on it say which of the two it does.
const W_TASK_MIN: f32 = 60.0;

pub const MIN_WIDTH: f32 = W_PROJECT + W_TASK_MIN + W_WORKED + 2.0 * GAP_CELL;

/// TASK, the column that gives and takes room: whatever the width handed to the
/// panel has left after the two fixed columns and their gaps. A task name is
/// wrapped at word boundaries inside this width, so the box the panel is given
/// is what decides where it breaks.
fn task_width(width: f32) -> f32 {
    drawn_width(width) - W_PROJECT - W_WORKED - 2.0 * GAP_CELL
}

/// The width the panel draws itself at: the box it is handed, never less than
/// `MIN_WIDTH`. That is the whole of the floor rule — a window too tight to
/// give the panel its floor is a window the frame has to refuse, which is what
/// `summary_width` and its test hold.
pub fn drawn_width(width: f32) -> f32 {
    width.max(MIN_WIDTH)
}

fn cell(cells: &[String], index: usize, width: f32) -> Element<'static, Message> {
    text(cells.get(index).cloned().unwrap_or_default())
        .size(S_DATA)
        .width(width)
        .into()
}

/// One line of the summary: project, task, worked.
fn line(cells: &[String], width: f32) -> Element<'static, Message> {
    row(vec![
        cell(cells, 0, W_PROJECT),
        cell(cells, 1, task_width(width)),
        cell(cells, 2, W_WORKED),
    ])
    .spacing(GAP_CELL)
    .into()
}

pub fn panel(summary: &Table, width: f32) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![
        text(summary.title.clone()).size(S_DAY).into(),
        line(&summary.columns, width),
    ];
    children.extend(summary.rows.iter().map(|item| line(item, width)));
    column(children).spacing(6).width(drawn_width(width)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box narrower than the floor still gets three columns at their floors:
    /// the panel never answers a squeeze by dropping a column or by running its
    /// words over the columns beside them.
    #[test]
    fn a_box_narrower_than_the_floor_still_holds_three_columns() {
        for width in [0.0, 120.0, MIN_WIDTH - 1.0, MIN_WIDTH, 1054.0] {
            assert!(drawn_width(width) >= MIN_WIDTH, "{width}");
            assert!(task_width(width) >= W_TASK_MIN, "{width}");
            let columns = W_PROJECT + task_width(width) + W_WORKED + 2.0 * GAP_CELL;
            assert_eq!(columns, drawn_width(width), "{width}");
        }
    }
}
