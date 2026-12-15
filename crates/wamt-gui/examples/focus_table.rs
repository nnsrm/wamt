//! Stand-in for the wamt table: one header row, one row of four text inputs,
//! one Add button. Proves Tab / Shift+Tab cycle the inputs and wrap.
//! Build: cargo check -p wamt-gui --example focus_table
//! Run:   cargo run -p wamt-gui --example focus_table
#[path = "../src/focus.rs"]
mod focus;

use focus::Focus;
use iced::Element;
use iced::Task;
use iced::widget::Id;
use iced::widget::{button, column, row, text, text_input};

struct Table {
    project: String,
    task: String,
    start: String,
    end: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Project,
    Task,
    Start,
    End,
}

#[derive(Debug, Clone)]
enum Message {
    Input(Field, String),
    Submit(Field),
    Add,
    Focus(Focus),
}

fn new() -> Table {
    Table {
        project: String::new(),
        task: String::new(),
        start: String::new(),
        end: String::new(),
    }
}

fn update(table: &mut Table, message: Message) -> Task<Message> {
    match message {
        Message::Input(field, value) => {
            match field {
                Field::Project => table.project = value,
                Field::Task => table.task = value,
                Field::Start => table.start = value,
                Field::End => table.end = value,
            }
            Task::none()
        }
        Message::Submit(Field::End) => commit(table),
        Message::Submit(_) => focus::task(Focus::Next),
        Message::Add => commit(table),
        Message::Focus(f) => focus::task(f),
    }
}

fn commit(table: &mut Table) -> Task<Message> {
    table.project.clear();
    table.task.clear();
    table.start.clear();
    table.end.clear();

    focus::to_field("row.project")
}

fn id(field: Field) -> Id {
    match field {
        Field::Project => Id::new("row.project"),
        Field::Task => Id::new("row.task"),
        Field::Start => Id::new("row.start"),
        Field::End => Id::new("row.end"),
    }
}

fn field<'a>(
    value: &'a str,
    field: Field,
    prompt: &'static str,
    on_submit: Message,
) -> Element<'a, Message> {
    text_input(prompt, value)
        .id(id(field))
        .on_input(move |value| Message::Input(field, value))
        .on_submit(on_submit)
        .width(140.0)
        .into()
}

fn view(table: &Table) -> Element<'_, Message> {
    column![
        row![text("PROJECT"), text("TASK"), text("START"), text("END")].spacing(10),
        row![
            field(
                &table.project,
                Field::Project,
                "project",
                Message::Submit(Field::Project)
            ),
            field(
                &table.task,
                Field::Task,
                "task",
                Message::Submit(Field::Task)
            ),
            field(
                &table.start,
                Field::Start,
                "start",
                Message::Submit(Field::Start)
            ),
            field(&table.end, Field::End, "end", Message::Submit(Field::End)),
            button("Add").on_press(Message::Add),
        ]
        .spacing(10),
    ]
    .spacing(20)
    .into()
}

fn main() -> iced::Result {
    iced::application(new, update, view)
        .subscription(|_| focus::subscription(Message::Focus))
        .run()
}
