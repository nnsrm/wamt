//! The previous days: one card per day, tinted by how much of the day was
//! worked, and clickable: clicking a card asks the window for that day's
//! summary, and the open card is edged with the accent.
//!
//! The frame draws them two ways. A wide window stands them in a column on the
//! left of the body; a narrow one lays them down in a strip across the top.
//! `App::reload` fills the data with `analysis::day_cards`; this file only
//! draws the cards and decides how strong the tint of a day is.

use chrono::NaiveDate;
use iced::theme::Base;
use iced::widget::{button, column, row, scrollable, text};
use iced::{Border, Color, Element, Length, Theme};

use wamt_core::analysis::DayCard;
use wamt_core::{Hour, time as wtime};

use crate::{Message, S_FIELD, S_LABEL, W_SIDE, style};

/// The width of a card in the strip: wide enough for the longest weekday,
/// `Wednesday`, at `S_FIELD` on one line — with room for a wider font than
/// this machine's — and for the hours and one project under it. The days do
/// not all fit any window; the strip's scrollbar carries the rest, which is
/// what lets the cards stay this wide.
const W_CARD: f32 = 104.0;

const GAP: f32 = 8.0;
const PADDING: f32 = 8.0;
const RADIUS: f32 = 6.0;

/// A day with nothing worked in it stays the plain window colour. The busiest
/// day of the shown ones mixes this much accent in, and nothing mixes more:
/// the point is to see which days were heavy, not to fill the sidebar with
/// colour.
const TINT_LEAST: f32 = 0.18;
const TINT_MOST: f32 = 0.48;

/// How much of an accent's strength the cards give back. A GNOME red or a KDE
/// yellow at full strength would make the sidebar shout instead of compare.
const MUTED: f32 = 0.35;

/// The colour the tint mixes towards: the accent this desktop publishes, mixed
/// towards grey.
fn accent(theme: &Theme) -> Color {
    style::mix(
        theme.palette().primary,
        Color::from_rgb(0.5, 0.5, 0.5),
        MUTED,
    )
}

/// A card outline, so an empty day is still a rectangle and not loose text.
fn edge(base: Color) -> Color {
    style::mix(base, Color::from_rgb(0.7, 0.7, 0.7), 0.30)
}

/// How a day's card is filled. `busiest` is the largest amount worked on any
/// of the shown days, which is what makes the tint comparable between cards.
fn tint(base: Color, accent: Color, worked: i64, busiest: i64) -> Option<Color> {
    if worked <= 0 || busiest <= 0 {
        return None;
    }
    let share = worked.min(busiest) as f32 / busiest as f32;
    Some(style::mix(
        base,
        accent,
        TINT_LEAST + (TINT_MOST - TINT_LEAST) * share,
    ))
}

/// The hours of a day, as the cards say them.
fn hours(day: &DayCard) -> String {
    Hour::from_secs(day.worked_secs as u64).to_string()
}

/// The column of days: a heading and the cards, scrolling inside the height the
/// window gives them rather than making the window taller. The width is the
/// frame's: the column is one of the two of the body.
pub fn sidebar(
    cards: &[DayCard],
    theme: &Theme,
    selected: Option<NaiveDate>,
) -> Element<'static, Message> {
    let today = wtime::today();
    let busiest = busiest(cards);
    let views: Vec<Element<'static, Message>> = cards
        .iter()
        .map(|card| {
            column_card(
                card,
                card.date == today,
                Some(card.date) == selected,
                theme,
                busiest,
            )
        })
        .collect();

    column(vec![
        text("previous days").size(S_LABEL).into(),
        scrollable(column(views).spacing(GAP))
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    ])
    .spacing(GAP)
    .width(W_SIDE)
    .height(Length::Fill)
    .into()
}

/// The same cards lying down in a strip, for a window too narrow to give a
/// whole column to them. A card keeps its `W_CARD` whatever the window is, so
/// the strip scrolls sideways instead of squeezing the days into the width.
pub fn strip(
    cards: &[DayCard],
    theme: &Theme,
    selected: Option<NaiveDate>,
) -> Element<'static, Message> {
    let today = wtime::today();
    let busiest = busiest(cards);
    let views: Vec<Element<'static, Message>> = cards
        .iter()
        .map(|card| {
            strip_card(
                card,
                card.date == today,
                Some(card.date) == selected,
                theme,
                busiest,
            )
        })
        .collect();

    scrollable(row(views).spacing(GAP))
        .width(Length::Fill)
        .height(Length::Shrink)
        .horizontal()
        .into()
}

/// A card of the column: the date, the weekday and the hours, and every project
/// that has time in the day.
fn column_card(
    day: &DayCard,
    is_today: bool,
    is_selected: bool,
    theme: &Theme,
    busiest: i64,
) -> Element<'static, Message> {
    // Today is marked with a word, not only with the tint, so the column still
    // says which day it is when every card is the same colour.
    let date = if is_today {
        format!("{}  today", day.date)
    } else {
        day.date.to_string()
    };
    let mut lines: Vec<Element<'static, Message>> = vec![
        text(date).size(S_FIELD).into(),
        text(format!("{}  {}", day.weekday, hours(day)))
            .size(S_LABEL)
            .into(),
    ];
    if !day.projects.is_empty() {
        lines.push(text(day.projects.join(", ")).size(S_LABEL).into());
    }
    card(lines, day, theme, busiest, Length::Fill, is_selected)
}

/// A card of the strip: `W_CARD` is not wide enough for the whole list of a
/// day's projects, so it says the day of the week, the hours, and the first
/// project that has time in it. The full list is the column card's job.
fn strip_card(
    day: &DayCard,
    is_today: bool,
    is_selected: bool,
    theme: &Theme,
    busiest: i64,
) -> Element<'static, Message> {
    let mut lines: Vec<Element<'static, Message>> = vec![
        text(if is_today {
            "today".to_string()
        } else {
            day.weekday.clone()
        })
        .size(S_FIELD)
        .into(),
        text(hours(day)).size(S_LABEL).into(),
    ];
    if let Some(project) = day.projects.first() {
        lines.push(text(project.clone()).size(S_LABEL).into());
    }
    card(
        lines,
        day,
        theme,
        busiest,
        Length::Fixed(W_CARD),
        is_selected,
    )
}

/// One card: the lines it was given, filled by how much of the day was worked,
/// pressable so a day can be opened. The tint answers how hard the day was;
/// the edge answers which card the summary is open on, in the theme's own
/// accent so the mark survives either ramp.
fn card(
    lines: Vec<Element<'static, Message>>,
    day: &DayCard,
    theme: &Theme,
    busiest: i64,
    width: Length,
    selected: bool,
) -> Element<'static, Message> {
    let base = theme.base().background_color;
    let fill = tint(base, accent(theme), day.worked_secs, busiest).map(iced::Background::Color);
    let ink = theme.palette().text;
    let line = if selected {
        theme.palette().primary
    } else {
        edge(base)
    };

    button(column(lines).spacing(2))
        .padding(PADDING)
        .width(width)
        .on_press(Message::SelectDay(day.date))
        .style(move |_, _| button::Style {
            background: fill,
            text_color: ink,
            border: Border {
                color: line,
                width: if selected { 2.0 } else { 1.0 },
                radius: RADIUS.into(),
            },
            ..button::Style::default()
        })
        .into()
}

/// The busiest of the shown days is what a tint is measured against: every card
/// is compared with the whole set and not with its own day, so a darker card
/// always means more hours than a lighter one next to it.
fn busiest(cards: &[DayCard]) -> i64 {
    cards.iter().map(|card| card.worked_secs).max().unwrap_or(0)
}
