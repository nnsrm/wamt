//! All clock reading goes through this file.
//!
//! Storing moments as plain unix seconds (`i64`) keeps SQLite boring and makes
//! arithmetic trivial. Time zones and calendar names appear only here, at the
//! edges, when we need to show or group by a *local* day.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Weekday};

use crate::{Result, WamtError};

/// Seconds since 1970, in the machine's local clock.
pub fn now_secs() -> i64 {
    Local::now().timestamp()
}

fn at(secs: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(secs, 0).single()
}

/// "2026-11-12 09:14" — for tables.
pub fn fmt_moment(secs: i64) -> String {
    match at(secs) {
        Some(t) => t.format("%Y-%m-%d %H:%M").to_string(),
        None => format!("{secs}"),
    }
}

/// "09:14" — for "when did you first start working".
pub fn fmt_clock(secs: i64) -> String {
    match at(secs) {
        Some(t) => t.format("%H:%M").to_string(),
        None => format!("{secs}"),
    }
}

/// "22:07:59" — the same clock as `fmt_clock`, but exact enough to type back
/// in. `parse_clock_on_day` already reads seconds.
///
/// Showing a stored row in an input cell with `fmt_clock` would round `22:07:59`
/// down to `22:07:00`, so every edit would quietly move the row by a minute.
pub fn fmt_clock_secs(secs: i64) -> String {
    match at(secs) {
        Some(t) => t.format("%H:%M:%S").to_string(),
        None => format!("{secs}"),
    }
}

/// The local calendar day, used as the bucket for "hours per day".
pub fn local_date(secs: i64) -> Option<NaiveDate> {
    at(secs).map(|t| t.date_naive())
}

pub fn weekday_name(secs: i64) -> Option<&'static str> {
    Some(weekday_of(at(secs)?.date_naive()))
}

/// "Wednesday" for a calendar day.
pub fn weekday_of(day: NaiveDate) -> &'static str {
    match day.weekday() {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

/// `secs` is at or after the start of the local day `days_ago` days back.
/// Used by `wamt report --days 7`.
pub fn since_start_of_day(days_ago: i64) -> i64 {
    let now = Local::now();
    let delta = chrono::TimeDelta::try_days(days_ago).unwrap_or_else(chrono::TimeDelta::zero);
    let day = (now.date_naive() - delta)
        .and_hms_opt(0, 0, 0)
        .expect("midnight always exists");
    Local
        .from_local_datetime(&day)
        .single()
        .map(|t| t.timestamp())
        .unwrap_or(now.timestamp() - days_ago * 86_400)
}

/// Today's local calendar day.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Midnight at the start of `day`, in unix seconds.
pub fn day_start(day: NaiveDate) -> i64 {
    let midnight = day.and_hms_opt(0, 0, 0).expect("midnight always exists");
    Local
        .from_local_datetime(&midnight)
        .single()
        .map(|t| t.timestamp())
        .unwrap_or(0)
}

/// Turns a clock the human typed — `10:30`, `10:30:15`, `8:05` — into unix
/// seconds on the day `day`.
///
/// Hand-rolled instead of `chrono::NaiveTime::parse_from_str` because we want
/// to say exactly what is wrong ("10:70" has a minute of 70) instead of
/// "invalid format".
pub fn parse_clock_on_day(text: &str, day: NaiveDate) -> Result<i64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    let bad = || {
        WamtError::Input(format!(
            "'{text}' is not a time; type HH:MM (for example 10:30)"
        ))
    };
    if parts.len() < 2 || parts.len() > 3 {
        return Err(bad());
    }
    let mut numbers = Vec::with_capacity(3);
    for part in &parts {
        if part.len() > 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        numbers.push(part.parse::<u32>().map_err(|_| bad())?);
    }
    let (h, m, s) = (numbers[0], numbers[1], *numbers.get(2).unwrap_or(&0));
    if h > 23 || m > 59 || s > 59 {
        return Err(WamtError::Input(format!(
            "'{text}' is not a time; hours go to 23 and minutes to 59"
        )));
    }
    let time = day.and_hms_opt(h, m, s).ok_or_else(bad)?;
    Local
        .from_local_datetime(&time)
        .single()
        .map(|t| t.timestamp())
        .ok_or_else(|| WamtError::Input(format!("'{text}' does not exist on {day}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 25).unwrap()
    }

    #[test]
    fn a_clock_lands_on_the_day_it_was_asked_for() {
        let secs = parse_clock_on_day("10:30", day()).unwrap();
        assert_eq!(fmt_moment(secs), "2026-11-25 10:30");
        assert_eq!(secs - day_start(day()), 10 * 3_600 + 30 * 60);
    }

    #[test]
    fn seconds_and_one_digit_hours_are_allowed() {
        assert_eq!(
            parse_clock_on_day("8:05", day()).unwrap() - day_start(day()),
            8 * 3_600 + 5 * 60
        );
        assert_eq!(
            parse_clock_on_day("08:05:30", day()).unwrap() - day_start(day()),
            8 * 3_600 + 5 * 60 + 30
        );
    }

    #[test]
    fn a_clock_shown_with_seconds_can_be_typed_straight_back_in() {
        let secs = parse_clock_on_day("22:07:59", day()).unwrap();
        assert_eq!(fmt_clock_secs(secs), "22:07:59");
        // The reason the helper exists: `fmt_clock` drops the seconds, so a
        // round trip through it would move the row.
        assert_eq!(fmt_clock(secs), "22:07");
        assert_eq!(
            parse_clock_on_day(&fmt_clock_secs(secs), day()).unwrap(),
            secs
        );
    }

    #[test]
    fn nonsense_clocks_are_rejected_not_panicking() {
        for bad in [
            "10:70",
            "24:00",
            "abc",
            "10",
            "10:30:15:00",
            "1o:30",
            "-1:00",
        ] {
            assert!(
                parse_clock_on_day(bad, day()).is_err(),
                "{bad} should not parse"
            );
        }
    }
}
