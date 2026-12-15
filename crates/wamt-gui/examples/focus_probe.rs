//! Scratch file: keyboard focus in iced 0.14.
//! Build: cargo check -p wamt-gui --example focus_probe
//! Run:   cargo run -p wamt-gui --example focus_probe
use iced::keyboard::key::Named;
use iced::keyboard::{Event as KeyEvent, Key, Modifiers};
use iced::widget::{column, text_input};
use iced::{Element, Subscription, Task};
use std::time::Duration;

#[derive(Default)]
struct App {
    a: String,
    b: String,
}

#[derive(Debug, Clone)]
enum Msg {
    A(String),
    B(String),
    TabNext,
    TabBack,
    Tick,
}

/// Tab and Shift+Tab, picked out of the keyboard stream.
fn keys() -> Subscription<Msg> {
    iced::keyboard::listen().filter_map(|event| match event {
        KeyEvent::KeyPressed {
            key: Key::Named(Named::Tab),
            modifiers,
            ..
        } => Some(if modifiers.contains(Modifiers::SHIFT) {
            Msg::TabBack
        } else {
            Msg::TabNext
        }),
        _ => None,
    })
}

fn update(_app: &mut App, msg: Msg) -> Task<Msg> {
    match msg {
        Msg::A(v) => {
            _app.a = v;
            Task::none()
        }
        Msg::B(v) => {
            _app.b = v;
            Task::none()
        }
        Msg::TabNext => iced::advanced::widget::operate(
            iced::advanced::widget::operation::focusable::focus_next(),
        ),
        Msg::TabBack => iced::advanced::widget::operate(
            iced::advanced::widget::operation::focusable::focus_previous(),
        ),
        Msg::Tick => Task::none(),
    }
}

fn view(app: &App) -> Element<'_, Msg> {
    column![
        text_input("a", &app.a)
            .id(iced::widget::Id::new("a"))
            .on_input(Msg::A)
            .on_submit(Msg::TabNext)
            .width(200.0),
        text_input("b", &app.b)
            .id(iced::widget::Id::new("b"))
            .on_input(Msg::B)
            .on_submit(Msg::TabNext)
            .width(200.0),
    ]
    .into()
}

fn main() -> iced::Result {
    iced::application(App::default, update, view)
        .subscription(|_| {
            Subscription::batch(vec![
                keys(),
                iced::time::every(Duration::from_secs(1)).map(|_| Msg::Tick),
            ])
        })
        .run()
}
