//! wamt-gui: the time tracker window.
//!
//! `main` parses the command line and hands the database path to `App::new_with`;
//! everything after that is iced.
//!
//! iced gives us three functions:
//!   new      -> the state when the program starts
//!   update   -> "something happened, change the state"
//!   view     -> "draw the current state"
//! The state never changes directly from a widget: a widget produces a
//! Message, update handles it, iced redraws. That is the whole idea.

// Without this, Windows gives the release GUI a console window on launch.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod days;
mod draft;
mod focus;
mod font;
mod icon;
mod settings;
mod style;
mod summary;
mod timer;

use std::path::PathBuf;
use std::time::Duration;

use chrono::NaiveDate;
use clap::Parser;
use iced::widget::Id;
// `Row` is already taken here: it is one of today's sessions.
use iced::widget::Row as IcedRow;
use iced::widget::{button, column, container, pick_list, row, rule, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Size, Subscription, Task, Theme};

use crate::draft::Draft;
use crate::focus::Focus;
use crate::settings::Settings;
use crate::timer::start_target;
use wamt_core::analysis::DayCard;
use wamt_core::analysis::table::Table;
use wamt_core::time as wtime;
use wamt_core::{ActiveSession, Hour, SessionDetail, SettingsFile, SqliteStore, WamtError};

#[derive(Debug, Parser)]
#[command(
    name = "wamt-gui",
    version,
    about = "Work log window: what is running, today's sessions, and where the hours went."
)]
struct Cli {
    /// Database file. Defaults to the `database` key of settings.toml, else
    /// $WAMT_DB, else <platform data dir>/wamt/wamt.db
    #[arg(long, value_name = "PATH")]
    db: Option<PathBuf>,
}

fn window_settings() -> iced::window::Settings {
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut settings = iced::window::Settings {
        icon: icon::window_icon(),
        // The task column's floor is the reason the window has a minimum
        // at all, so only the width is pinned; the height is free.
        min_size: Some(Size::new(min_window_width(), 0.0)),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        // The name desktops look the window up by: the Wayland app id and
        // the X11 class. It has to match the desktop file, wamt-gui.
        // iced only carries it on Linux; other platforms pick their own.
        settings.platform_specific.application_id = "wamt-gui".to_string();
    }
    settings
}

pub fn main() -> iced::Result {
    let cli = Cli::parse();
    let db = cli.db.unwrap_or_else(wamt_core::paths::db_path);
    let settings_path = wamt_core::paths::settings_path();

    let app = iced::application(
        move || App::new_with(db.clone(), settings_path.clone()),
        App::update,
        App::view,
    )
    .theme(App::theme)
    .subscription(App::subscription)
    // window() replaces the whole settings struct, so the size set below
    // has to come after it.
    .window(window_settings())
    // Wide enough for the sidebar and a whole task row next to each other.
    .window_size(WINDOW);

    match font::system_font() {
        Some(system) => app.default_font(system).run(),
        None => app.run(),
    }
}

/// The frame: one set of numbers the whole window is drawn with. A size or a
/// gap is always a token here, never a number written at the point of use.
const PAD: f32 = 24.0;
/// The column of previous days on the left of the body. Wide enough for the
/// widest line a card draws — the day's projects joined at `S_LABEL` — with
/// room for a wider font than this machine's, so no card wraps or clips.
const SIDE: f32 = 190.0;
const W_SIDE: f32 = SIDE;
const GAP_SIDE: f32 = 28.0;
const GAP_CELL: f32 = 12.0;
const GAP_ROW: f32 = 14.0;
const GAP_SECTION: f32 = 28.0;
const ROW_H: f32 = 30.0;
const PAD_BUTTON: f32 = 7.0;

/// The window the program opens with. `App::size` starts at the same size so
/// that the first draw uses the layout the window really has; after that the
/// resize events keep it honest.
const WINDOW: Size = Size::new(1000.0, 680.0);

/// The widest the body is ever drawn. Past this the window keeps the extra
/// space as margin, so a 4k panel at 100% shows a centred column instead of a
/// stretched one.
const W_BODY_MAX: f32 = 1300.0;

/// A window narrower than this has no room for a column of day cards beside
/// the body, so the cards move to the strip across the top instead.
const NARROW: f32 = 880.0;

/// Which frame a window of this size gets. The size is the window's own, kept in
/// `App::size` by the resize events, so the choice is a comparison of two numbers
/// and can be tested without a window.
fn narrow(size: Size) -> bool {
    // The frame only promises a side column to a window that can hold one, and
    // `NARROW` is what makes that true; `wide_frame_min_width` is the number it
    // has to clear, and the test that holds it there is what this guards.
    debug_assert!(size.width < NARROW || size.width >= wide_frame_min_width());
    size.width < NARROW
}

/// The sizes text is drawn at.
const S_TITLE: f32 = 26.0;
const S_DAY: f32 = 18.0;
const S_DATA: f32 = 15.0;
const S_FIELD: f32 = 14.0;
const S_LABEL: f32 = 12.0;

/// The column widths. The header, every session row and the input row all use
/// the same numbers, which is what makes the columns line up. Only TASK gives
/// and takes room: it fills what the fixed columns leave, up to `W_TASK_MAX`.
const W_PROJECT: f32 = 100.0;
const W_CLOCK: f32 = 60.0;
const W_WORKED: f32 = 90.0;
// Wide enough for the widest pair of buttons a row shows: `Save` + `Cancel`
// at `PAD_BUTTON`.
const W_ACTIONS: f32 = 120.0;
// Wide enough for the longest thing a settings list can hold: `system`.
const W_SETTING: f32 = 90.0;
// The word in front of a settings list gets a slot of its own, like every other
// cell of the window: a word that takes whatever width it wants squeezes
// whatever is drawn after it, and the row has no width the window can be held
// to. Wide enough for `theme`/`days` at `S_FIELD`, with room for a wider font
// than this machine's.
const W_SETTING_LABEL: f32 = 48.0;
// The dimmed word of the sound list is not just the key's name.
const W_SETTING_NOTE: f32 = 115.0;
const W_TASK_MIN: f32 = 120.0;
const W_TASK_MAX: f32 = 480.0;

/// The narrowest window whose task column still has its floor. iced has no
/// minimum width for a `Fill` column, so the floor is put where it does work:
/// on the window. It is the widest fixed row the window actually draws: the
/// table row of the frame a too-tight window gets, the settings row at the
/// bottom, which is fixed cell by cell like the table's, and the title row at
/// the top, whose controls sit at the right end. `NARROW` sits above the width
/// the wide frame needs, so no window is ever asked to draw a frame it cannot
/// hold. See `row_min_width`, `settings_min_width`, `title_min_width`,
/// `wide_frame_min_width`.
fn min_window_width() -> f32 {
    row_min_width(true)
        .max(settings_min_width())
        .max(title_min_width())
}

/// The narrowest window the title row fits in: the two controls at the right
/// end — the same pair of buttons the table's action slot holds — the gaps
/// either side of the running text and between the controls, and the padding
/// the row sits in. What is running is the child that gives, so it is not part
/// of the sum: `status` wraps inside what the row has left rather than pushing
/// the controls past the edge.
fn title_min_width() -> f32 {
    2.0 * PAD + W_ACTIONS + 2.0 * GAP_SECTION + GAP_CELL
}

/// The narrowest window the settings row fits in: the four lists, the word in
/// front of all but the sound note, the gaps between the eight of them, and
/// the padding the row sits in. `settings_row` is built from these same
/// numbers, which is what makes the sum the width the row really needs rather
/// than a guess at it.
fn settings_min_width() -> f32 {
    2.0 * PAD + 4.0 * W_SETTING + 3.0 * W_SETTING_LABEL + W_SETTING_NOTE + 7.0 * GAP_CELL
}

/// The narrowest window a frame of these rows fits in: the row's fixed cells,
/// the task column's floor, the gaps between them, and the padding the body
/// sits in. A narrow frame has no time cells, so it has two cells and two gaps
/// fewer; `slots` is what draws them.
fn row_min_width(narrow: bool) -> f32 {
    let (clocks, gaps) = if narrow {
        (0.0, 3.0)
    } else {
        (2.0 * W_CLOCK, 5.0)
    };
    2.0 * PAD + W_PROJECT + W_TASK_MIN + W_WORKED + W_ACTIONS + clocks + gaps * GAP_CELL
}

/// The narrowest window the wide frame fits in: its table row, the column of day
/// cards beside it, and the gap between them. The row alone is not the floor, so
/// `NARROW` is held against this, not against `row_min_width(false)`.
fn wide_frame_min_width() -> f32 {
    row_min_width(false) + W_SIDE + GAP_SIDE
}

/// The width the summary panel is handed: what the body has left for it in the
/// frame this window gets. The body stops at `W_BODY_MAX` whatever the window
/// is, and the wide frame spends `W_SIDE` and its gap on the column of day
/// cards; the narrow frame has no side column to pay for.
fn summary_width(size: Size) -> f32 {
    let body = size.width.min(W_BODY_MAX) - 2.0 * PAD;
    if narrow(size) {
        body
    } else {
        body - W_SIDE - GAP_SIDE
    }
}

/// A setting that is stored but not used yet is drawn at half strength.
fn dim(base: Color) -> Color {
    Color { a: 0.5, ..base }
}

/// The sound list, dimmed: it stores a choice, but nothing plays it yet, so it
/// must not look like a control that does something today.
fn dimmed(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let base = pick_list::default(theme, status);
    pick_list::Style {
        text_color: dim(base.text_color),
        handle_color: dim(base.handle_color),
        ..base
    }
}

/// The input row's ids, named so the focus work can jump to one cell.
const DRAFT_PROJECT: &str = "draft.project";
const DRAFT_TASK: &str = "draft.task";
const DRAFT_START: &str = "draft.start";
const DRAFT_END: &str = "draft.end";

/// The cell the keyboard is left in after `edit` loads a row or a write lands.
/// In the wide frame that is the start time: the times are what people come here
/// to fix, and they are the cells a write clears. A narrow frame draws no time
/// cells at all, so `DRAFT_START` is not in the widget tree to be found and the
/// focus goes to the first cell that is: the project, the one you type first.
fn first_cell(narrow: bool) -> &'static str {
    if narrow { DRAFT_PROJECT } else { DRAFT_START }
}

/// One session of today's table, already formatted for the screen.
struct Row {
    id: i64,
    project: String,
    task: String,
    start: String,
    end: String,
    worked: String,
    /// The same two times unrounded. `Edit` loads these, so putting a row in the
    /// cells cannot quietly move it to the start of its minute.
    start_secs: i64,
    end_secs: Option<i64>,
}

struct App {
    /// None only if the database could not be opened at startup.
    store: Option<SqliteStore>,
    error: Option<String>,
    active: Option<ActiveSession>,
    /// Today's sessions, oldest first.
    rows: Vec<Row>,
    total: u64,
    /// Today's hours by project and task, for the panel on the right.
    summary: Table,
    /// The projects already in the database, for the "what did you mean?" hint.
    known: Vec<String>,
    /// The tasks the project of the project cell uses, most used first, for the
    /// same hint on the task cell.
    tasks: Vec<String>,
    /// The one empty row waiting under the table.
    draft: Draft,
    /// The row the input cells are editing. `None` means the cells add a new row.
    editing: Option<i64>,
    /// The previous days, today first, one entry per day.
    cards: Vec<DayCard>,
    /// The day a card clicked open in the summary panel. `None` is today: the
    /// summary belongs to today unless a card says otherwise, and clicking
    /// the open card or today's card puts it back to `None`.
    selected: Option<NaiveDate>,
    /// What the bottom row remembers: theme, day count, sound.
    settings: Settings,
    /// The file those choices are written to the moment they change.
    settings_file: SettingsFile,
    /// The window as the last resize event reported it, in logical pixels. The
    /// frame reads it to choose between the side column and the strip.
    size: Size,
}

#[derive(Debug, Clone)]
enum Message {
    DraftProject(String),
    DraftTask(String),
    DraftStart(String),
    DraftEnd(String),
    /// The input row's one button: it adds a row, or saves the row being edited.
    /// Which one it did is decided by `App::editing`.
    Commit,
    Edit(i64),
    Cancel,
    Delete(i64),
    Start,
    Stop,
    Focus(Focus),
    Tick,
    Theme(settings::ThemeChoice),
    Days(i64),
    Sound(settings::Sound),
    Accent(settings::AccentChoice),
    /// A day card was clicked: that day takes the summary panel. Clicking the
    /// card already open, or today's card, gives the panel back to today.
    SelectDay(NaiveDate),
    /// The window changed size, so the frame may have to switch between the
    /// column of day cards and the strip.
    Resized(Size),
}

/// Today as the half-open window `[midnight, next midnight)` that the table and
/// its total are read with.
fn today_window() -> (i64, i64) {
    let today = wtime::today();
    // `succ_opt` is only None on 9999-12-31; falling back to today then makes
    // the window empty instead of panicking.
    let tomorrow = today.succ_opt().unwrap_or(today);
    (wtime::day_start(today), wtime::day_start(tomorrow))
}

impl App {
    fn new_with(db_path: PathBuf, settings_path: PathBuf) -> Self {
        let (store, error) = match SqliteStore::open_with_settings(&db_path, &settings_path) {
            Ok(store) => (Some(store), None),
            Err(e) => (None, Some(format!("{}: {e}", db_path.display()))),
        };
        // The settings file is read after the database was opened, because an
        // old database may have just moved its table into that file. Read
        // once, before anything is drawn: the day count decides how much of
        // the database the first draw asks for.
        let mut settings_file = SettingsFile::open(&settings_path);
        let settings = Settings::load(&mut settings_file);
        let mut app = Self {
            store,
            error,
            active: None,
            rows: Vec::new(),
            total: 0,
            summary: Table::default(),
            known: Vec::new(),
            tasks: Vec::new(),
            draft: Draft::default(),
            editing: None,
            cards: Vec::new(),
            selected: None,
            settings,
            settings_file,
            size: WINDOW,
        };
        app.reload();
        app
    }

    /// Re-reads the parts of the database the window shows. Called after every
    /// message that can change what is on screen, including the once-a-second
    /// tick, which is what makes the running row's duration move.
    fn reload(&mut self) {
        let Some(store) = self.store.as_ref() else {
            return;
        };
        let (from, to) = today_window();
        let now = wtime::now_secs();

        self.active = store.active().ok().flatten();
        // `sessions_between` answers newest first; the table reads oldest first.
        self.rows = store
            .sessions_between(from, to)
            .unwrap_or_default()
            .into_iter()
            .rev()
            .map(|detail| Self::to_row(&detail, now))
            .collect();
        self.total = store.total_secs_between(from, to).unwrap_or(0);
        // The summary answers for the open day: today unless a card picked
        // another one.
        let day = self.selected.unwrap_or_else(wtime::today);
        self.summary = wamt_core::analysis::day_summary(store, day).unwrap_or_default();
        self.cards = wamt_core::analysis::day_cards(store, self.settings.days).unwrap_or_default();
        self.known = store.project_names().unwrap_or_default();
        // The task hint is answered from the tasks of whatever the project cell
        // names. A cell that names no project pools every project together,
        // which is the best guess there is while the cell is empty.
        let project = store.locate_project(&self.draft.project).ok();
        self.tasks = store
            .task_names_by_use(project.as_deref())
            .unwrap_or_default();
    }

    fn to_row(detail: &SessionDetail, now: i64) -> Row {
        Row {
            id: detail.session.id,
            project: detail.project.code.clone(),
            task: detail.task.name.clone(),
            start: wtime::fmt_clock(detail.session.start),
            start_secs: detail.session.start,
            // An open timer has no end yet, so it shows the seconds worked so
            // far rather than a time that does not exist.
            end: match detail.session.end {
                Some(end) => wtime::fmt_clock(end),
                None => "--:--".to_string(),
            },
            end_secs: detail.session.end,
            worked: Hour::from_secs(detail.session.duration_secs(now)).to_string(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Neither a tick nor a resize is something the user did, so neither may
        // wipe an error they are still reading: a failed write would vanish the
        // moment they drag the frame.
        let resized = matches!(message, Message::Resized(_));
        if !matches!(message, Message::Tick) && !resized {
            self.error = None;
        }
        let mut task = Task::none();
        match message {
            Message::DraftProject(value) => self.draft.project = value,
            Message::DraftTask(value) => self.draft.task = value,
            Message::DraftStart(value) => self.draft.start = value,
            Message::DraftEnd(value) => self.draft.end = value,

            Message::Edit(id) => {
                // The row is already in `self.rows`, so this needs no trip back
                // to the database.
                match self.rows.iter().find(|row| row.id == id) {
                    Some(row) => {
                        self.draft
                            .load(&row.project, &row.task, row.start_secs, row.end_secs);
                        self.editing = Some(id);
                        // The times are what people come here to fix.
                        task = focus::to_field(first_cell(narrow(self.size)));
                    }
                    // The window sat open while something else removed the row.
                    None => self.error = Some(format!("row {id} is not in today's table")),
                }
            }

            Message::Cancel => {
                self.editing = None;
                self.draft = Draft::default();
            }

            Message::Commit => {
                if let Some(store) = self.store.as_mut() {
                    let now = wtime::now_secs();
                    // One button, two writes: the cells add a row or rewrite the
                    // row they were loaded from. `false` means "nobody typed
                    // anything", which is not an error but is not a write either.
                    let written = match self.editing {
                        Some(id) => self.draft.commit_edit(store, id, now).map(|_| true),
                        None => self
                            .draft
                            .commit(store, now)
                            .map(|written| written.is_some()),
                    };
                    match written {
                        Ok(true) => {
                            self.editing = None;
                            // The project and the task stay: doing the same work
                            // twice in a row is the normal case. The times are
                            // what change, so the row is ready to type again,
                            // starting with the cell this frame types in first.
                            self.draft.start.clear();
                            self.draft.end.clear();
                            task = focus::to_field(first_cell(narrow(self.size)));
                        }
                        Ok(false) => {}
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            }

            Message::Delete(id) => {
                // A row the CLI already removed counts as gone: there is nothing
                // left to edit either way.
                let mut gone = false;
                if let Some(store) = self.store.as_mut() {
                    match store.delete_session(id) {
                        Ok(()) | Err(WamtError::SessionNotFound(_)) => gone = true,
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                // The cells may be holding this very row, and an edit of a row
                // that is gone can only write a row that no longer exists. A
                // delete that failed leaves the row, and the edit, alone.
                if gone && self.editing == Some(id) {
                    self.editing = None;
                }
            }

            Message::Start => {
                if let Some(store) = self.store.as_mut() {
                    // `sessions_since` answers oldest first, so its last row is
                    // the session to fall back on: "start what I was just doing".
                    let last = store.sessions_since(0).map(|rows| {
                        rows.last()
                            .map(|row| (row.project.code.clone(), row.task.name.clone()))
                    });
                    let target = last.and_then(|last| {
                        start_target(
                            &self.draft.project,
                            &self.draft.task,
                            last.as_ref()
                                .map(|(project, task)| (project.as_str(), task.as_str())),
                        )
                    });
                    match target {
                        // `switch` so pressing Start on another task closes the
                        // one that was running instead of being refused.
                        Ok((project, task)) => {
                            if let Err(e) = store.start(&project, &task, wtime::now_secs(), true) {
                                self.error = Some(e.to_string());
                            }
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            }

            Message::Stop => {
                if let Some(store) = self.store.as_mut()
                    && let Err(e) = store.stop(None, None, wtime::now_secs())
                {
                    self.error = Some(e.to_string());
                }
            }

            Message::Focus(where_to) => task = focus::task(where_to),

            // A setting is written in the same step that changes the screen, so
            // there is no Apply button to forget and nothing to lose on a crash.
            Message::Theme(choice) => {
                self.settings.theme = choice;
                self.save(settings::KEY_THEME, &choice.to_string());
            }
            Message::Days(days) => {
                self.settings.days = days;
                self.save(settings::KEY_DAYS, &days.to_string());
            }
            Message::Sound(sound) => {
                self.settings.sound = sound;
                self.save(settings::KEY_SOUND, &sound.to_string());
            }
            Message::Accent(choice) => {
                self.settings.accent = Some(choice);
                self.save(settings::KEY_ACCENT, &choice.to_stored());
            }

            Message::SelectDay(day) => {
                // Today was never chosen, so clicking its card is the same
                // click that closes: one way in and out of a past day, and
                // the open card closes when clicked again.
                if day == wtime::today() || self.selected == Some(day) {
                    self.selected = None;
                } else {
                    self.selected = Some(day);
                }
            }

            // A tick changes nothing; it only makes iced redraw.
            Message::Tick => {}

            // The size is the only thing a resize changes: iced redraws after
            // every message, so the new frame appears on its own.
            Message::Resized(size) => self.size = size,
        }
        // A resize changes no data, and dragging the frame sends dozens of them
        // a second, so it asks the database nothing.
        if !resized {
            self.reload();
        }
        task
    }

    /// Puts one key in the settings file. The window's memory is that file, not
    /// the database: a window whose database failed to open still remembers its
    /// theme, and a write that fails says so the way every other write does.
    fn save(&mut self, key: &str, value: &str) {
        if let Err(e) = self.settings_file.set(key, value) {
            self.error = Some(e.to_string());
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch(vec![
            iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick),
            focus::subscription(Message::Focus),
            // `view` has no way to ask the window how wide it is, so the window
            // has to tell us. `responsive` would seem to fit, but its closure is
            // `static and cannot read `App`.
            iced::window::resize_events().map(|(_id, size)| Message::Resized(size)),
        ])
    }

    /// The theme the bottom row chose, highlighted with the accent the window
    /// resolved to. iced is asked again after every message, so picking a
    /// theme or an accent repaints the window instead of waiting for a restart.
    ///
    /// Light and dark are iced's own ramps, and `System` is the choice that
    /// asks the desktop which ramp to want; the asking happened once, at
    /// startup, in `style`.
    fn theme(&self) -> Theme {
        style::theme(self.settings.theme, self.accent())
    }

    /// The accent for this window: a saved colour is the strongest thing
    /// there is, `system` saved hands the colour back to the desktop, and
    /// only with nothing saved does `WAMT_ACCENT` get its turn.
    fn accent(&self) -> Color {
        match self.settings.accent {
            Some(settings::AccentChoice::Custom(color)) => color,
            Some(settings::AccentChoice::System) => style::probe_accent(),
            None => style::accent(),
        }
    }

    // ---- drawing -----------------------------------------------------------

    /// One data cell of a fixed width, so columns line up without a layout
    /// engine doing anything clever.
    fn cell(value: &str, width: impl Into<Length>) -> Element<'_, Message> {
        text(value.to_string()).size(S_DATA).width(width).into()
    }

    /// The name of a column, in the row above the data.
    fn label(value: &str, width: impl Into<Length>) -> Element<'_, Message> {
        text(value.to_string()).size(S_LABEL).width(width).into()
    }

    /// TASK, the one column that gives and takes room. It fills what the fixed
    /// columns leave and never grows past `W_TASK_MAX`; `min_window_width` is
    /// what keeps it from shrinking past `W_TASK_MIN`.
    fn task_cell(value: &str) -> Element<'_, Message> {
        container(text(value.to_string()).size(S_DATA).width(Length::Fill))
            .width(Length::Fill)
            .max_width(W_TASK_MAX)
            .into()
    }

    /// WORKED, and the name over it. A narrow window has no time columns, so
    /// the hours line up on their right edge against the buttons; a wide one
    /// stands them in a column of their own.
    fn worked_cell(value: &str, size: f32, narrow: bool) -> Element<'_, Message> {
        let hours = text(value.to_string()).size(size).width(W_WORKED);
        if narrow {
            hours.align_x(Alignment::End).into()
        } else {
            hours.into()
        }
    }

    /// The parts every row of the table is built from, in the order the frame
    /// draws them. A narrow window has no room for the two time columns, so they
    /// are left out and the hours move up against the buttons at the right end.
    fn slots<'a>(
        narrow: bool,
        project: Element<'a, Message>,
        task: Element<'a, Message>,
        start: Element<'a, Message>,
        end: Element<'a, Message>,
        worked: Element<'a, Message>,
        actions: Element<'a, Message>,
    ) -> Vec<Element<'a, Message>> {
        if narrow {
            vec![project, task, worked, actions]
        } else {
            vec![project, task, start, end, worked, actions]
        }
    }

    /// One row of the table: its parts, spaced. `slots` decides which parts a
    /// row of this window width has.
    fn columns<'a>(parts: Vec<Element<'a, Message>>) -> IcedRow<'a, Message> {
        row(parts).spacing(GAP_CELL)
    }

    /// The buttons at the right end of a row, in a slot of their own. Every row
    /// gets the same slot, which is what keeps `edit`/`x` in the session rows
    /// lined up with `Save`/`Cancel` in the input row.
    fn buttons(actions: Vec<Element<'_, Message>>) -> Element<'_, Message> {
        row(actions).spacing(GAP_CELL).width(W_ACTIONS).into()
    }

    /// What is running and for how long: the child of the title row that gives.
    /// It takes whatever the row has left and wraps inside it, which is what
    /// keeps the controls at the right end of the line whatever the window is.
    fn status(&self) -> Element<'_, Message> {
        match &self.active {
            Some(active) => Self::columns(vec![
                text(format!("{} / {}", active.project.code, active.task.name))
                    .size(S_TITLE)
                    .width(Length::Fill)
                    .into(),
                text(Hour::from_secs(active.session.duration_secs(wtime::now_secs())).to_string())
                    .size(S_TITLE)
                    .into(),
            ])
            .align_y(Alignment::Center)
            .into(),
            None => text("nothing is running")
                .size(S_TITLE)
                .width(Length::Fill)
                .into(),
        }
    }

    /// The controls that end the title row: `Start` at the right edge, and while
    /// something is running, `Stop` beside it.
    fn timer_controls(&self) -> Vec<Element<'_, Message>> {
        let mut controls: Vec<Element<'_, Message>> = Vec::new();
        if self.active.is_some() {
            controls.push(button(text("Stop")).on_press(Message::Stop).into());
        }
        controls.push(button(text("Start")).on_press(Message::Start).into());
        controls
    }

    /// The top of the window, over the whole of it: what is running right now,
    /// and the controls at the right end. There is no wordmark: the desktop
    /// already knows what program it opened, and the word said nothing the
    /// rest of the row does not. The database is not named here; it is the
    /// file `--db` pointed at, and it only appears in the window when it could
    /// not be opened.
    fn title_row(&self) -> Element<'_, Message> {
        let mut parts: Vec<Element<'_, Message>> = vec![self.status()];
        parts.extend(self.timer_controls());
        Self::columns(parts).align_y(Alignment::Center).into()
    }

    fn draft_row(&self) -> Element<'_, Message> {
        let narrow = narrow(self.size);
        Self::columns(Self::slots(
            narrow,
            Self::draft_cell(
                DRAFT_PROJECT,
                "project",
                &self.draft.project,
                Message::DraftProject,
                false,
            )
            .width(W_PROJECT)
            .into(),
            container(
                // The narrow frame draws no time cells, so the task is its last
                // one, and Enter there is what writes the row.
                Self::draft_cell(
                    DRAFT_TASK,
                    "development",
                    &self.draft.task,
                    Message::DraftTask,
                    narrow,
                )
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .max_width(W_TASK_MAX)
            .into(),
            Self::draft_cell(
                DRAFT_START,
                "hh:mm",
                &self.draft.start,
                Message::DraftStart,
                false,
            )
            .width(W_CLOCK)
            .into(),
            // The wide frame's last cell: Enter in it writes the row.
            Self::draft_cell(
                DRAFT_END,
                "hh:mm",
                &self.draft.end,
                Message::DraftEnd,
                !narrow,
            )
            .width(W_CLOCK)
            .into(),
            // Empty cell so the buttons sit under the same column as the
            // session rows' buttons.
            Self::worked_cell("", S_DATA, narrow),
            Self::buttons(self.commit_buttons()),
        ))
        .into()
    }

    /// The input row's button: `Save` while it holds a row from the table, `Add`
    /// while it is a row of its own. Both send `Commit`.
    fn commit_buttons(&self) -> Vec<Element<'_, Message>> {
        let label = if self.editing.is_some() {
            "Save"
        } else {
            "Add"
        };
        let mut actions = vec![
            button(text(label))
                .padding(PAD_BUTTON)
                .on_press(Message::Commit)
                .into(),
        ];
        if self.editing.is_some() {
            actions.push(
                button(text("Cancel"))
                    .padding(PAD_BUTTON)
                    .on_press(Message::Cancel)
                    .into(),
            );
        }
        actions
    }

    /// An input cell of the row. Every cell but the last one of the frame moves
    /// on to the next input when you press Enter; the last writes the row. Which
    /// one is last is the frame's doing, since the narrow frame draws no time
    /// cells: `task` there, `end` here.
    fn draft_cell<'a>(
        id: &'static str,
        prompt: &'static str,
        value: &'a str,
        on_input: fn(String) -> Message,
        last: bool,
    ) -> text_input::TextInput<'a, Message> {
        let cell = text_input(prompt, value).id(Id::new(id)).on_input(on_input);
        if last {
            cell.on_submit(Message::Commit)
        } else {
            cell.on_submit(Message::Focus(Focus::Next))
        }
    }

    /// The settings live at the very bottom of the window, under everything, so
    /// they are visible without opening a menu. One small label per key and a
    /// list of the values that key can hold; picking one writes it straight away.
    fn settings_row(&self, theme: &Theme) -> Element<'_, Message> {
        row(vec![
            text("theme").size(S_FIELD).width(W_SETTING_LABEL).into(),
            pick_list(settings::THEMES, Some(self.settings.theme), Message::Theme)
                .width(W_SETTING)
                .text_size(S_FIELD)
                .into(),
            text("days").size(S_FIELD).width(W_SETTING_LABEL).into(),
            pick_list(settings::DAYS, Some(self.settings.days), Message::Days)
                .width(W_SETTING)
                .text_size(S_FIELD)
                .into(),
            text("accent").size(S_FIELD).width(W_SETTING_LABEL).into(),
            pick_list(
                settings::ACCENTS,
                Some(
                    self.settings
                        .accent
                        .unwrap_or(settings::AccentChoice::System),
                ),
                Message::Accent,
            )
            .width(W_SETTING)
            .text_size(S_FIELD)
            .into(),
            text("sound (not yet)")
                .size(S_FIELD)
                .width(W_SETTING_NOTE)
                .color(dim(theme.palette().text))
                .into(),
            pick_list(settings::SOUNDS, Some(self.settings.sound), Message::Sound)
                .width(W_SETTING)
                .text_size(S_FIELD)
                .style(dimmed)
                .into(),
        ])
        .spacing(GAP_CELL)
        .align_y(Alignment::Center)
        .into()
    }

    /// `Today`, the date, and the hours so far: the heading of the day's table.
    fn day_head(&self) -> Element<'_, Message> {
        row![
            text(format!("Today {}", wtime::today())).size(S_DAY),
            text(format!("total {}", Hour::from_secs(self.total))).size(S_DAY),
        ]
        .spacing(GAP_CELL)
        .into()
    }

    /// The names of the columns, over the data. A narrow window has no time
    /// columns to name, and says WORKED against the buttons instead.
    fn table_head(&self) -> Element<'_, Message> {
        let narrow = narrow(self.size);
        Self::columns(Self::slots(
            narrow,
            Self::label("PROJECT", W_PROJECT),
            Self::task_cell("TASK"),
            Self::label("START", W_CLOCK),
            Self::label("END", W_CLOCK),
            Self::worked_cell("WORKED", S_LABEL, narrow),
            Self::cell("", W_ACTIONS),
        ))
        .height(ROW_H)
        .align_y(Alignment::Center)
        .into()
    }

    /// One session of today's table.
    fn session_row<'a>(&self, item: &'a Row) -> Element<'a, Message> {
        // A row cannot edit itself twice: while the cells hold this row its
        // own `edit` button has nothing to do, so it is drawn without an
        // `on_press` and sits dimmed. That is how you see which row the
        // cells belong to.
        let edit = button(text("edit")).padding(PAD_BUTTON);
        let edit: Element<'_, Message> = if self.editing == Some(item.id) {
            edit.into()
        } else {
            edit.on_press(Message::Edit(item.id)).into()
        };
        let narrow = narrow(self.size);

        Self::columns(Self::slots(
            narrow,
            Self::cell(&item.project, W_PROJECT),
            Self::task_cell(&item.task),
            Self::cell(&item.start, W_CLOCK),
            Self::cell(&item.end, W_CLOCK),
            Self::worked_cell(&item.worked, S_DATA, narrow),
            Self::buttons(vec![
                edit,
                button(text("x"))
                    .padding(PAD_BUTTON)
                    .on_press(Message::Delete(item.id))
                    .into(),
            ]),
        ))
        .height(ROW_H)
        .align_y(Alignment::Center)
        .into()
    }

    /// Both hints on one row: the project cell and the task cell each get a
    /// say, and the line under the input row stays one line.
    fn hints(&self) -> Option<Element<'_, Message>> {
        let mut parts: Vec<Element<'_, Message>> = Vec::new();
        if let Some(hint) = self.draft.project_hint(&self.known) {
            parts.push(text(hint).size(S_FIELD).into());
        }
        if let Some(hint) = self.draft.task_hint(&self.tasks) {
            parts.push(text(hint).size(S_FIELD).into());
        }
        (!parts.is_empty()).then(|| row(parts).spacing(GAP_CELL).into())
    }

    /// Today's table: the day heading, the column names, the rows, the empty row
    /// that adds or saves, the hints and the error. It scrolls on its own, and
    /// takes three quarters of the body's height; the summary gets the rest. So
    /// a long day and a long summary never chase each other below the fold.
    fn task_section(&self) -> Element<'_, Message> {
        let mut rows: Vec<Element<'_, Message>> = vec![self.day_head(), self.table_head()];
        rows.extend(self.rows.iter().map(|item| self.session_row(item)));
        rows.push(self.draft_row());
        if let Some(hints) = self.hints() {
            rows.push(hints);
        }
        if let Some(error) = &self.error {
            rows.push(text(format!("! {error}")).size(S_DATA).into());
        }

        scrollable(column(rows).spacing(GAP_ROW))
            .width(Length::Fill)
            .height(Length::FillPortion(3))
            .into()
    }

    /// Where the hours went, in a scrollable of its own.
    fn summary_section(&self) -> Element<'_, Message> {
        scrollable(summary::panel(&self.summary, summary_width(self.size)))
            .width(Length::Fill)
            .height(Length::FillPortion(1))
            .into()
    }

    /// The settings live at the very bottom of the window, under both columns,
    /// with the line over them: the row of controls and the rule above it.
    fn bottom_row(&self, theme: &Theme) -> Element<'_, Message> {
        column![rule::horizontal(1.0), self.settings_row(theme)]
            .spacing(GAP_ROW)
            .into()
    }

    /// The two sections of the body, stacked in the same split whichever way the
    /// window is drawn: today's table gets three quarters of the height, the
    /// summary the rest.
    fn body(&self) -> Element<'_, Message> {
        column![
            self.task_section(),
            rule::horizontal(1.0),
            self.summary_section(),
        ]
        .spacing(GAP_SECTION)
        .height(Length::Fill)
        .into()
    }

    /// The window: what is running, the body, and the settings. The previous
    /// days stand in a column to the left of the body while the window is wide
    /// enough for one, and lie in a strip across its top when it is not.
    fn view(&self) -> Element<'_, Message> {
        let theme = self.theme();
        let mut parts: Vec<Element<'_, Message>> = vec![self.title_row()];
        if narrow(self.size) {
            parts.push(days::strip(&self.cards, &theme, self.selected));
            parts.push(self.body());
        } else {
            parts.push(
                row![
                    days::sidebar(&self.cards, &theme, self.selected),
                    self.body()
                ]
                .spacing(GAP_SIDE)
                .height(Length::Fill)
                .into(),
            );
        }
        parts.push(self.bottom_row(&theme));

        // `max_width` only ever shrinks the box it is on, so the box that stops
        // at `W_BODY_MAX` has to be centred by a container that fills the window.
        container(
            container(column(parts).spacing(GAP_SECTION).height(Length::Fill))
                .padding(PAD)
                .width(Length::Fill)
                .max_width(W_BODY_MAX),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;
    use iced::theme::Palette;

    /// A database file of this run, named after the test that asked for it so no
    /// two tests share one.
    fn temp_path(what: &str) -> PathBuf {
        std::env::temp_dir().join(format!("wamt-gui-{what}-{}.db", std::process::id()))
    }

    /// Likewise, but a settings file: no test here may read or write the real
    /// settings.toml.
    fn temp_settings(what: &str) -> PathBuf {
        std::env::temp_dir().join(format!("wamt-gui-{what}-{}.toml", std::process::id()))
    }

    #[test]
    fn a_picked_setting_is_in_the_file_before_the_next_message() {
        let db = temp_path("write");
        let settings = temp_settings("write");
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
        let mut app = App::new_with(db.clone(), settings.clone());
        let red = Color::from_rgb8(0xe6, 0x2d, 0x42);
        let _ = app.update(Message::Theme(settings::ThemeChoice::Dark));
        let _ = app.update(Message::Days(30));
        let _ = app.update(Message::Sound(settings::Sound::On));
        let _ = app.update(Message::Accent(settings::AccentChoice::Custom(red)));

        // The window shows the choice...
        assert_eq!(app.settings.days, 30);
        assert_eq!(
            app.theme().palette().background,
            style::mix(Palette::DARK.background, red, style::BACKGROUND_TINT)
        );
        assert_eq!(app.theme().palette().primary, red);
        // ...and a second look at the settings file finds it too, with no
        // restart and no Apply button in between.
        let reopened = SettingsFile::open(&settings);
        assert_eq!(reopened.get("theme"), Some("dark"));
        assert_eq!(reopened.get("days"), Some("30"));
        assert_eq!(reopened.get("sound"), Some("on"));
        assert_eq!(reopened.get("accent"), Some("#e62d42"));
        assert_eq!(
            std::fs::read_to_string(&settings).unwrap(),
            "accent = \"#e62d42\"\ndays = \"30\"\nsound = \"on\"\ntheme = \"dark\"\n"
        );
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    /// Dragging the frame is not something the user did: it changes the size
    /// and nothing else. It does not throw away what the window is showing, and
    /// it asks the database nothing.
    #[test]
    fn a_resize_changes_the_size_only() {
        let path = temp_path("resize");
        let settings = temp_settings("resize");
        std::fs::remove_file(&path).ok();
        std::fs::remove_file(&settings).ok();
        let mut app = App::new_with(path.clone(), settings.clone());

        // Something else writes a row while the window sits open.
        SqliteStore::open(&path)
            .expect("open")
            .start("wamt", "development", wtime::now_secs(), true)
            .expect("start");

        let _ = app.update(Message::Resized(Size::new(900.0, 680.0)));
        assert_eq!(app.size.width, 900.0);
        assert!(app.rows.is_empty());

        // The next tick is what brings the row in: the resize read nothing.
        let _ = app.update(Message::Tick);
        assert_eq!(app.rows.len(), 1);

        // An error the window is holding survives a resize, and leaves on a
        // message the user actually sent.
        app.error = Some("the write failed".to_string());
        let _ = app.update(Message::Resized(Size::new(700.0, 680.0)));
        assert_eq!(app.error.as_deref(), Some("the write failed"));
        let _ = app.update(Message::DraftTask("development".into()));
        assert!(app.error.is_none());
        std::fs::remove_file(&path).ok();
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn the_window_opens_with_the_choices_the_settings_file_holds() {
        let db = temp_path("startup");
        let settings = temp_settings("startup");
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
        {
            let mut file = SettingsFile::open(&settings);
            file.set("theme", "light").unwrap();
            file.set("days", "7").unwrap();
            file.set("accent", "#3584e4").unwrap();
        }
        let app = App::new_with(db.clone(), settings.clone());
        assert_eq!(
            app.theme().palette().background,
            style::mix(
                Palette::LIGHT.background,
                Color::from_rgb8(0x35, 0x84, 0xe4),
                style::BACKGROUND_TINT
            )
        );
        assert_eq!(
            app.theme().palette().primary,
            Color::from_rgb8(0x35, 0x84, 0xe4)
        );
        assert_eq!(app.settings.days, 7);
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn a_narrow_window_gives_up_its_side_column() {
        // The threshold is the window's own width in logical pixels: the number
        // `narrow` compares is the one the resize event carries.
        assert!(narrow(Size::new(683.0, 680.0)));
        assert!(narrow(Size::new(NARROW - 1.0, 680.0)));
        assert!(!narrow(Size::new(NARROW, 680.0)));
        assert!(!narrow(Size::new(1400.0, 680.0)));
        // The height is nobody's business: a short window keeps its side column.
        assert!(!narrow(Size::new(1000.0, 200.0)));
    }

    #[test]
    fn the_smallest_window_the_frame_allows_is_narrow() {
        // The window's floor is the narrow frame's; the wide frame needs more,
        // and `NARROW` is what keeps it away from widths it cannot hold.
        assert!(narrow(Size::new(min_window_width(), 680.0)));
    }

    /// The floor is the widest fixed row the window draws, not the table's row
    /// alone: the settings row at the bottom is fixed cell by cell too, and it
    /// is the wider one here, so no window is small enough to squeeze its last
    /// list.
    #[test]
    fn the_window_floor_holds_the_settings_row() {
        assert!(min_window_width() >= settings_min_width());
        assert!(min_window_width() >= row_min_width(true));
    }

    /// The controls at the right end of the title row are never cut off: the
    /// narrowest window the frame allows has room for the pair of buttons and
    /// the gaps that hold them off the running text, which wraps inside the rest
    /// of the row instead of pushing them past the edge.
    #[test]
    fn the_title_controls_fit_the_window_floor() {
        assert!(min_window_width() >= title_min_width());
        assert!(title_min_width() < settings_min_width());
    }

    /// A window wide enough to ask for the side column has to be wide enough to
    /// hold it, or the frame promises a layout it cannot draw. The column and
    /// its gap are part of that floor: the wide frame needs 876, and `NARROW`
    /// clears it by four pixels.
    #[test]
    fn the_wide_frame_is_never_asked_for_a_window_it_cannot_hold() {
        assert_eq!(row_min_width(false) + W_SIDE + GAP_SIDE, 876.0);
        assert!(NARROW >= wide_frame_min_width());
    }

    /// The body stops at `W_BODY_MAX` whatever the window is, so the wide frame
    /// has to fit inside the cap and not only inside the window.
    #[test]
    fn the_capped_body_holds_the_wide_frame() {
        assert!(W_BODY_MAX - 2.0 * PAD >= W_SIDE + GAP_SIDE + row_min_width(false));
    }

    /// The summary gets the slice of the body the frame has left: the wide frame
    /// pays for the column of day cards, the narrow one does not, and past the
    /// cap the window keeps the extra as margin.
    #[test]
    fn the_summary_is_handed_the_slice_the_frame_has_left() {
        assert_eq!(
            summary_width(Size::new(1400.0, 680.0)),
            W_BODY_MAX - 2.0 * PAD - W_SIDE - GAP_SIDE
        );
        assert_eq!(
            summary_width(Size::new(960.0, 680.0)),
            960.0 - 2.0 * PAD - W_SIDE - GAP_SIDE
        );
        assert_eq!(summary_width(Size::new(800.0, 680.0)), 800.0 - 2.0 * PAD);
        assert_eq!(summary_width(Size::new(683.0, 680.0)), 683.0 - 2.0 * PAD);
    }

    /// Every window the frame allows has to be able to hold the summary: the
    /// window's own floor, the width the frame switches at, and a window past
    /// the cap. The panel draws itself exactly as wide as the slice it is
    /// handed, which is what makes the spill impossible instead of rarer.
    #[test]
    fn every_window_the_frame_allows_holds_the_summary() {
        for width in [
            min_window_width(),
            NARROW - 1.0,
            NARROW,
            740.0,
            960.0,
            1400.0,
            4000.0,
        ] {
            let slice = summary_width(Size::new(width, 680.0));
            assert!(
                slice >= summary::MIN_WIDTH,
                "{width} cannot hold the summary"
            );
            assert_eq!(summary::drawn_width(slice), slice, "{width} spills");
        }
    }

    /// A previous day's card is clickable: its day takes the summary panel,
    /// and the table underneath stays today's — the card changes what the
    /// summary answers, not what the table lists.
    #[test]
    fn a_previous_day_card_takes_its_day_into_the_summary() {
        let db = temp_path("pick-day");
        let settings = temp_settings("pick-day");
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
        let mut app = App::new_with(db.clone(), settings.clone());
        let yesterday = wtime::today().pred_opt().unwrap();
        let start = wtime::day_start(yesterday) + 3600;
        app.store
            .as_mut()
            .expect("a store")
            .log_session("billing", "invoicing", start, start + 7200)
            .expect("a logged session");
        let _ = app.update(Message::Tick);

        // Today owns the summary until a card says otherwise.
        assert_eq!(app.summary.title, format!("Day summary {}", wtime::today()));

        let _ = app.update(Message::SelectDay(yesterday));
        assert_eq!(app.summary.title, format!("Day summary {yesterday}"));
        // `day_summary` answers a day that has hours with its task rows and
        // the total row: one session, two rows, and the right project in them.
        assert_eq!(app.summary.rows.len(), 2, "yesterday's row and its total");
        assert_eq!(
            app.summary.rows[0][0], "BILLING",
            "the store keeps codes upper case"
        );
        assert!(app.rows.is_empty(), "the table is still today's");

        // Another card moves the selection; an empty day answers with its
        // title and no rows, which is the truth about that day.
        let long_ago = yesterday.pred_opt().unwrap();
        let _ = app.update(Message::SelectDay(long_ago));
        assert_eq!(app.summary.title, format!("Day summary {long_ago}"));
        assert!(app.summary.rows.is_empty());
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    /// The way back is the click itself: the open card closes, and today's
    /// card was never a choice to make.
    #[test]
    fn the_open_card_and_todays_card_give_today_back() {
        let db = temp_path("unpick-day");
        let settings = temp_settings("unpick-day");
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
        let mut app = App::new_with(db.clone(), settings.clone());
        let yesterday = wtime::today().pred_opt().unwrap();
        let today_title = format!("Day summary {}", wtime::today());

        let _ = app.update(Message::SelectDay(yesterday));
        assert_eq!(app.summary.title, format!("Day summary {yesterday}"));
        let _ = app.update(Message::SelectDay(yesterday));
        assert_eq!(app.summary.title, today_title);

        let _ = app.update(Message::SelectDay(yesterday));
        assert_eq!(app.summary.title, format!("Day summary {yesterday}"));
        let _ = app.update(Message::SelectDay(wtime::today()));
        assert_eq!(app.summary.title, today_title);
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    /// The summary keeps answering for the chosen day across the reloads a
    /// tick and a write cause: the selection is state, not a one-frame effect.
    #[test]
    fn the_summary_stays_on_the_chosen_day_across_a_tick() {
        let db = temp_path("keep-day");
        let settings = temp_settings("keep-day");
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
        let mut app = App::new_with(db.clone(), settings.clone());
        let yesterday = wtime::today().pred_opt().unwrap();
        let _ = app.update(Message::SelectDay(yesterday));
        let _ = app.update(Message::Tick);
        let _ = app.update(Message::Tick);
        assert_eq!(app.summary.title, format!("Day summary {yesterday}"));
        std::fs::remove_file(&db).ok();
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn one_path_after_db_is_the_database() {
        let cli = Cli::try_parse_from(["wamt-gui", "--db", "/tmp/wamt-f1.db"]).unwrap();
        assert_eq!(cli.db, Some(PathBuf::from("/tmp/wamt-f1.db")));
    }

    #[test]
    fn no_flag_means_the_default_place() {
        assert_eq!(Cli::try_parse_from(["wamt-gui"]).unwrap().db, None);
    }

    #[test]
    fn help_names_the_flag_and_exits_cleanly() {
        let err = Cli::try_parse_from(["wamt-gui", "--help"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::DisplayHelp);
        assert_eq!(err.exit_code(), 0);
        assert!(err.to_string().contains("--db <PATH>"));
    }

    #[test]
    fn a_flag_without_a_value_fails() {
        let err = Cli::try_parse_from(["wamt-gui", "--db"]).unwrap_err();
        assert_ne!(err.exit_code(), 0);
        assert!(err.to_string().contains("--db <PATH>"));
    }

    #[test]
    fn an_unknown_flag_fails() {
        let err = Cli::try_parse_from(["wamt-gui", "--bogus"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnknownArgument);
        assert_ne!(err.exit_code(), 0);
    }
}
