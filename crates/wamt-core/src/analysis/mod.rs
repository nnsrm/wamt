//! Every report wamt can produce. Each one returns a `Table`, so the CLI and
//! the GUI never duplicate the maths.
//!
//! Adding a new report = one function here + one line in the CLI's `Report`
//! enum. Nothing else changes.

pub mod similarity;
pub mod table;

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use self::table::Table;

use crate::Hour;
use crate::Result;
use crate::model::SessionDetail;
use crate::store::SqliteStore;
use crate::time;

/// Sessions started within the last `days` days (0 = everything).
fn recent(store: &SqliteStore, days: i64) -> Result<Vec<SessionDetail>> {
    let from = if days <= 0 {
        i64::MIN
    } else {
        time::since_start_of_day(days - 1)
    };
    store.sessions_since(from)
}

/// An open timer counts as "worked up to now", so `wamt report` while a task
/// is running still shows the time you are in.
fn worked_secs(sessions: &[SessionDetail], now: i64) -> u64 {
    sessions.iter().map(|d| d.session.duration_secs(now)).sum()
}

/// Hours per calendar day, newest first.
pub fn hours_by_day(store: &SqliteStore, days: i64) -> Result<Table> {
    let now = time::now_secs();
    let mut buckets: BTreeMap<String, Vec<SessionDetail>> = BTreeMap::new();
    for d in recent(store, days)? {
        let key = time::local_date(d.session.start)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "unknown".to_string());
        buckets.entry(key).or_default().push(d);
    }

    let mut table = Table::new(
        format!(
            "Hours per day (last {} days)",
            if days <= 0 { 0 } else { days }
        ),
        &["day", "sessions", "worked"],
    );
    for (day, group) in buckets.iter().rev() {
        table.push(vec![
            day.clone(),
            group.len().to_string(),
            Hour::from_secs(worked_secs(group, now)).to_string(),
        ]);
    }
    Ok(table)
}

/// A calendar day and the sessions that touch it.
struct DayWindow {
    day: NaiveDate,
    sessions: Vec<SessionDetail>,
}

/// The last `days` calendar days, today first, each with the sessions of its
/// half-open window `[midnight, next midnight)` read with the overlap rule of
/// `sessions_between`: a session that runs across midnight counts on both days,
/// and an open timer counts up to `now`. A `days` below 1 still yields today.
/// Days without sessions are kept: the sidebar shows a card for every day.
fn day_windows(store: &SqliteStore, days: i64) -> Result<Vec<DayWindow>> {
    let mut windows = Vec::new();
    let mut day = time::today();
    for _ in 0..days.max(1) {
        // An empty window on 9999-12-31, rather than a day reaching into a
        // year that does not exist.
        let from = time::day_start(day);
        let to = time::day_start(day.succ_opt().unwrap_or(day));
        windows.push(DayWindow {
            day,
            sessions: store.sessions_between(from, to)?,
        });
        let Some(previous) = day.pred_opt() else {
            break;
        };
        day = previous;
    }
    Ok(windows)
}

/// One day of the sidebar: what the day is, how much of it was worked, and what
/// was worked on.
#[derive(Debug)]
pub struct DayCard {
    /// The calendar day.
    pub date: NaiveDate,
    /// `Monday` .. `Sunday`.
    pub weekday: String,
    /// Sessions touching the day.
    pub sessions: usize,
    /// Hours worked, with an open timer counted up to `now`.
    pub worked_secs: i64,
    /// Project codes of that day, sorted, no repeats.
    pub projects: Vec<String>,
}

/// One card per day for the last `days` days, today first, empty days included
/// with nothing worked in them.
pub fn day_cards(store: &SqliteStore, days: i64) -> Result<Vec<DayCard>> {
    day_cards_at(store, days, time::now_secs())
}

fn day_cards_at(store: &SqliteStore, days: i64, now: i64) -> Result<Vec<DayCard>> {
    Ok(day_windows(store, days)?
        .into_iter()
        .map(|window| DayCard {
            date: window.day,
            weekday: time::weekday_of(window.day).to_string(),
            sessions: window.sessions.len(),
            worked_secs: worked_secs(&window.sessions, now) as i64,
            projects: window
                .sessions
                .iter()
                .map(|d| d.project.code.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        })
        .collect())
}

/// Hours per weekday: the "do I actually work on Fridays?" report.
pub fn hours_by_weekday(store: &SqliteStore, days: i64) -> Result<Table> {
    let now = time::now_secs();
    const ORDER: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];

    let mut totals: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut days_seen: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();

    for d in recent(store, days)? {
        let Some(day) = time::weekday_name(d.session.start) else {
            continue;
        };
        *totals.entry(day).or_default() += d.session.duration_secs(now);
        if let Some(date) = time::local_date(d.session.start) {
            let key = date.format("%Y-%m-%d").to_string();
            let seen = days_seen.entry(day).or_default();
            if !seen.contains(&key) {
                seen.push(key);
            }
        }
    }

    let mut table = Table::new(
        "Hours per weekday",
        &["weekday", "days worked", "worked", "avg/day"],
    );
    for day in ORDER {
        let secs = *totals.get(day).unwrap_or(&0);
        let n = days_seen.get(day).map(Vec::len).unwrap_or(0);
        let avg = if n == 0 { 0 } else { secs / n as u64 };
        table.push(vec![
            day.to_string(),
            n.to_string(),
            Hour::from_secs(secs).to_string(),
            Hour::from_secs(avg).to_string(),
        ]);
    }
    Ok(table)
}

/// Hours per project. Done in SQL because SQLite is good at grouping.
pub fn hours_by_project(store: &SqliteStore, days: i64) -> Result<Table> {
    let from = if days <= 0 {
        i64::MIN
    } else {
        time::since_start_of_day(days - 1)
    };
    let mut table = Table::new("Hours per project", &["project", "worked"]);
    for (code, secs) in store.seconds_by_project(from)? {
        table.push(vec![code, Hour::from_secs(secs).to_string()]);
    }
    Ok(table)
}

/// Hours per task kind, across projects: how much of my life is "testing"?
pub fn hours_by_task(store: &SqliteStore, days: i64) -> Result<Table> {
    let from = if days <= 0 {
        i64::MIN
    } else {
        time::since_start_of_day(days - 1)
    };
    let mut table = Table::new("Hours per task", &["project", "task", "worked"]);
    for (code, task, secs) in store.seconds_by_task(from)? {
        table.push(vec![code, task, Hour::from_secs(secs).to_string()]);
    }
    Ok(table)
}

/// Where one calendar day went: one row per project and task that has time in
/// it, biggest first, then a total row. The window is `[midnight, next
/// midnight)` and the overlap rule is the one the GUI's table uses, so the
/// total here is the total at the bottom of that table.
pub fn day_summary(store: &SqliteStore, day: NaiveDate) -> Result<Table> {
    summary_at(store, day, time::now_secs())
}

/// `now` is the moment an open timer is measured up to.
fn summary_at(store: &SqliteStore, day: NaiveDate, now: i64) -> Result<Table> {
    /// One project's share of the day: the total, and the tasks inside it.
    struct Share {
        worked: u64,
        tasks: Vec<(String, u64)>,
    }

    let from = time::day_start(day);
    // `succ_opt` is only None on 9999-12-31; an empty window beats a panic.
    let to = day.succ_opt().map_or(from, time::day_start);

    let mut shares: BTreeMap<String, Share> = BTreeMap::new();
    for (code, task, secs) in store.secs_by_task_between(from, to, now)? {
        let share = shares.entry(code).or_insert(Share {
            worked: 0,
            tasks: Vec::new(),
        });
        share.worked += secs;
        share.tasks.push((task, secs));
    }

    let mut projects: Vec<(String, Share)> = shares.into_iter().collect();
    projects.sort_by(|a, b| b.1.worked.cmp(&a.1.worked).then_with(|| a.0.cmp(&b.0)));

    let mut table = Table::new(format!("Day summary {day}"), &["project", "task", "worked"]);
    let mut total = 0;
    for (code, mut share) in projects {
        share
            .tasks
            .sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (task, secs) in share.tasks {
            total += secs;
            table.push(vec![code.clone(), task, Hour::from_secs(secs).to_string()]);
        }
    }
    if !table.is_empty() {
        table.push(vec![
            "total".to_string(),
            String::new(),
            Hour::from_secs(total).to_string(),
        ]);
    }
    Ok(table)
}

/// When do you first press start each day? That is the "how is time managed"
/// part of the brief.
pub fn first_start_per_day(store: &SqliteStore, days: i64) -> Result<Table> {
    let mut firsts: BTreeMap<String, i64> = BTreeMap::new();
    for d in recent(store, days)? {
        let Some(date) = time::local_date(d.session.start) else {
            continue;
        };
        let key = date.format("%Y-%m-%d").to_string();
        let entry = firsts.entry(key).or_insert(i64::MAX);
        *entry = (*entry).min(d.session.start);
    }

    let mut table = Table::new("First start of each day", &["day", "first start"]);
    for (day, start) in firsts.iter().rev() {
        table.push(vec![day.clone(), time::fmt_clock(*start)]);
    }
    Ok(table)
}

/// Project codes and task names that are suspiciously close to each other:
/// "development" vs "developmnt", "MMSNET001" vs "MMSNET011".
pub fn suspicious_names(store: &SqliteStore, max_distance: usize) -> Result<Table> {
    let mut table = Table::new(
        format!("Names within {max_distance} edits of each other"),
        &["kind", "a", "b", "distance"],
    );

    let codes: Vec<String> = store.projects()?.into_iter().map(|p| p.code).collect();
    for (a, b, d) in similarity::similar_pairs(&codes, max_distance) {
        table.push(vec!["project".into(), a, b, d.to_string()]);
    }
    for (a, b, d) in similarity::similar_pairs(&store.task_names()?, max_distance) {
        table.push(vec!["task".into(), a, b, d.to_string()]);
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    /// A clock on a fixed day, so a report test never depends on today.
    fn clock(day: NaiveDate, text: &str) -> i64 {
        time::parse_clock_on_day(text, day).unwrap()
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 25).unwrap()
    }

    #[test]
    fn reports_run_on_an_empty_database_without_panicking() {
        let store = SqliteStore::memory().unwrap();
        for days in [0, 7] {
            assert!(hours_by_day(&store, days).unwrap().is_empty());
            assert!(!hours_by_weekday(&store, days).unwrap().is_empty());
            assert!(hours_by_project(&store, days).unwrap().is_empty());
            assert!(hours_by_task(&store, days).unwrap().is_empty());
            assert!(first_start_per_day(&store, days).unwrap().is_empty());
            assert_eq!(
                day_cards(&store, days).unwrap().len(),
                if days <= 0 { 1 } else { days as usize },
                "a card per day, empty ones included"
            );
        }
        assert!(day_summary(&store, time::today()).unwrap().is_empty());
    }

    #[test]
    fn one_session_lands_in_one_day_bucket() {
        let mut store = SqliteStore::memory().unwrap();
        let now = time::now_secs();
        store
            .start("MMSNET001", "development", now - 3_600, false)
            .unwrap();
        store.stop(None, None, now).unwrap();

        let table = hours_by_day(&store, 7).unwrap();
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0][2], "01:00:00");
    }

    // ----------------------------------------------------------- day_cards

    fn date(day: chrono::NaiveDate) -> String {
        day.format("%Y-%m-%d").to_string()
    }

    /// A finished session from 09:00 local, `hours` long, on `day`.
    fn work_on(store: &mut SqliteStore, day: chrono::NaiveDate, hours: i64) {
        let morning = time::day_start(day) + 9 * 3_600;
        store
            .log_session("MMSNET001", "development", morning, morning + hours * 3_600)
            .unwrap();
    }

    #[test]
    fn day_cards_counts_a_row_across_midnight_on_both_days() {
        // Same rule as `a_row_that_crosses_midnight_belongs_to_both_days`: the
        // window is answered by overlap, and the whole session counts on each
        // day it touches.
        let mut store = SqliteStore::memory().unwrap();
        let midnight = time::day_start(time::today());
        store
            .log_session(
                "MMSNET001",
                "development",
                midnight - 3_600,
                midnight + 3_600,
            )
            .unwrap();

        let cards = day_cards(&store, 3).unwrap();
        let worked: Vec<(String, i64)> = cards
            .iter()
            .map(|c| (date(c.date), c.worked_secs))
            .filter(|(_, secs)| *secs > 0)
            .collect();
        assert_eq!(
            worked,
            vec![
                (date(time::today()), 2 * 3_600),
                (date(time::today().pred_opt().unwrap()), 2 * 3_600),
            ],
            "yesterday and today each hold the whole row"
        );
    }

    #[test]
    fn day_cards_counts_an_open_timer_up_to_now() {
        let mut store = SqliteStore::memory().unwrap();
        let now = time::now_secs();
        store
            .start("MMSNET001", "development", now - 3_600, false)
            .unwrap();

        let cards = day_cards_at(&store, 3, now).unwrap();
        assert_eq!(cards[0].sessions, 1);
        assert_eq!(cards[0].worked_secs, 3_600, "worked up to `now`");
    }

    #[test]
    fn day_cards_lists_the_projects_touched_that_day_once_each() {
        let mut store = SqliteStore::memory().unwrap();
        let morning = time::day_start(time::today()) + 9 * 3_600;
        store
            .log_session("TSSTEN006", "testing", morning, morning + 600)
            .unwrap();
        store
            .log_session("MMSNET001", "development", morning + 900, morning + 1_500)
            .unwrap();
        store
            .log_session("TSSTEN006", "review", morning + 2_000, morning + 2_300)
            .unwrap();

        let cards = day_cards(&store, 3).unwrap();
        assert_eq!(cards[0].sessions, 3);
        assert_eq!(cards[0].projects, ["MMSNET001", "TSSTEN006"]);
    }

    #[test]
    fn day_cards_cover_every_day_and_size_the_work() {
        let mut store = SqliteStore::memory().unwrap();
        let today = time::today();
        let quiet_day = today - TimeDelta::days(3);
        work_on(&mut store, today, 6);
        work_on(&mut store, quiet_day, 1);

        let cards = day_cards(&store, 14).unwrap();
        assert_eq!(cards.len(), 14, "a day with nothing in it gets one too");
        assert_eq!(cards[0].date, today, "today is the first card");
        assert_eq!(cards[13].date, today - TimeDelta::days(13));
        assert_eq!(cards[13].worked_secs, 0);
        assert!(cards[13].projects.is_empty());

        let busy = &cards[0];
        let quiet = &cards[3];
        assert_eq!(quiet.date, quiet_day);
        assert_eq!(quiet.weekday, time::weekday_of(quiet_day));
        assert_eq!(quiet.sessions, 1);
        assert_eq!(quiet.projects, ["MMSNET001"]);
        assert_eq!(busy.worked_secs, 6 * 3_600);
        assert!(
            quiet.worked_secs < busy.worked_secs,
            "the tint is only useful if the quiet day measures smaller"
        );
    }

    #[test]
    fn a_day_is_grouped_by_project_and_task_biggest_first() {
        let mut store = SqliteStore::memory().unwrap();
        let day = day();
        let tomorrow = day + TimeDelta::days(1);
        store
            .log_session(
                "MMSNET001",
                "development",
                clock(day, "11:00"),
                clock(day, "12:00"),
            )
            .unwrap();
        store
            .log_session(
                "MMSNET001",
                "testing",
                clock(day, "12:00"),
                clock(day, "12:30"),
            )
            .unwrap();
        store
            .log_session(
                "TSSTEN006",
                "development",
                clock(day, "09:00"),
                clock(day, "11:00"),
            )
            .unwrap();
        store
            .log_session(
                "TSSTEN006",
                "development",
                clock(tomorrow, "09:00"),
                clock(tomorrow, "15:00"),
            )
            .unwrap();

        let table = day_summary(&store, day).unwrap();
        let row = |code: &str, task: &str, worked: &str| {
            vec![code.to_string(), task.to_string(), worked.to_string()]
        };
        assert_eq!(
            table.rows,
            vec![
                // the bigger project first, and inside it the bigger task first
                row("TSSTEN006", "development", "02:00:00"),
                row("MMSNET001", "development", "01:00:00"),
                row("MMSNET001", "testing", "00:30:00"),
                row("total", "", "03:30:00"),
            ],
            "yesterday's rows and tomorrow's rows are not here"
        );
    }

    #[test]
    fn the_summary_total_is_the_total_of_the_day_table() {
        let mut store = SqliteStore::memory().unwrap();
        let day = day();
        store
            .log_session(
                "MMSNET001",
                "development",
                clock(day, "11:00"),
                clock(day, "12:00"),
            )
            .unwrap();
        store
            .log_session(
                "TSSTEN006",
                "testing",
                clock(day, "10:00"),
                clock(day, "10:20"),
            )
            .unwrap();

        let from = time::day_start(day);
        let to = time::day_start(day + TimeDelta::days(1));
        let summary = day_summary(&store, day).unwrap();
        let total = summary.rows.last().unwrap()[2].clone();
        assert_eq!(
            total,
            Hour::from_secs(store.total_secs_between(from, to).unwrap()).to_string()
        );
    }

    #[test]
    fn a_row_that_straddles_midnight_is_counted_on_both_days() {
        let mut store = SqliteStore::memory().unwrap();
        let day1 = day();
        let day2 = day1.succ_opt().unwrap();
        store
            .log_session(
                "MMSNET001",
                "development",
                clock(day1, "23:00"),
                clock(day2, "01:00"),
            )
            .unwrap();

        for day in [day1, day2] {
            let table = day_summary(&store, day).unwrap();
            assert_eq!(table.rows[0][2], "02:00:00", "{day} lists it whole");
            assert_eq!(table.rows[1][2], "02:00:00", "{day} totals it whole");
        }
        assert!(
            day_summary(&store, day2.succ_opt().unwrap())
                .unwrap()
                .is_empty(),
            "the day after is untouched"
        );
    }

    #[test]
    fn an_open_timer_counts_the_seconds_it_has_run_at_the_moment_it_is_read() {
        let mut store = SqliteStore::memory().unwrap();
        let day = day();
        store
            .start("MMSNET001", "development", clock(day, "10:00"), false)
            .unwrap();

        let at = |when: &str| summary_at(&store, day, clock(day, when)).unwrap().rows[0][2].clone();
        assert_eq!(at("10:20"), "00:20:00");
        assert_eq!(
            at("10:21"),
            "00:21:00",
            "read a minute later, it has run a minute more"
        );
    }

    #[test]
    fn the_running_timer_is_in_todays_summary() {
        let mut store = SqliteStore::memory().unwrap();
        store
            .start("MMSNET001", "development", time::now_secs() - 90, false)
            .unwrap();

        let table = day_summary(&store, time::today()).unwrap();
        assert_eq!(table.rows[0][0], "MMSNET001");
        assert_eq!(table.rows[0][1], "development");
        // The same seconds the ticking table shows; a second may pass between
        // the two reads of the clock.
        let worked = table.rows[0][2].parse::<Hour>().unwrap().as_secs();
        assert!((90..=92).contains(&worked), "{worked} seconds");
    }
}
