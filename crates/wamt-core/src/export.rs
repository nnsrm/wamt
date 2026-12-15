//! Writing the log out so it outlives this program. The store answers the
//! query; this file only decides what a row looks like.

use crate::Result;
use crate::store::SqliteStore;
use crate::time;

const HEADER: &str = "start,end,day,project,task,worked,source";

/// One line per session, oldest first.
///
/// `start` and `end` stay the plain unix seconds the database holds, so an
/// import cannot quietly move a row; `day` is the local calendar day, which is
/// what a spreadsheet wants to group by and cannot work out from the seconds.
/// A running session has an empty `end` and an empty `worked` because there is
/// no honest number for it yet.
///
/// `days` is the window in days counted the way the reports count it: `1` is
/// today alone, `0` is everything.
pub fn sessions_csv(store: &SqliteStore, days: i64) -> Result<String> {
    let from = if days <= 0 {
        i64::MIN
    } else {
        time::since_start_of_day(days - 1)
    };

    let mut out = format!("{HEADER}\n");
    for detail in store.sessions_since(from)? {
        let start = detail.session.start.to_string();
        let end = detail
            .session
            .end
            .map(|end| end.to_string())
            .unwrap_or_default();
        let day = time::local_date(detail.session.start)
            .map(|day| day.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let worked = detail
            .session
            .end
            .map(|end| (end - detail.session.start).to_string())
            .unwrap_or_default();

        let fields = [
            start.as_str(),
            end.as_str(),
            day.as_str(),
            detail.project.code.as_str(),
            detail.task.name.as_str(),
            worked.as_str(),
            detail.session.source.as_str(),
        ];
        out.push_str(&fields.map(csv_field).join(","));
        out.push('\n');
    }
    Ok(out)
}

/// A field is wrapped in quotes only when it holds something a csv reader
/// would read as structure; a quote inside it is doubled.
fn csv_field(field: &str) -> String {
    if field.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    fn rows(csv: &str) -> Vec<String> {
        csv.lines().skip(1).map(str::to_string).collect()
    }

    /// Morning of today, in local seconds, for a row that is always in range.
    fn morning() -> i64 {
        time::day_start(time::today()) + 9 * 3_600
    }

    fn day_of(secs: i64) -> String {
        time::local_date(secs)
            .unwrap()
            .format("%Y-%m-%d")
            .to_string()
    }

    #[test]
    fn an_empty_database_is_only_the_header() {
        let store = SqliteStore::memory().unwrap();
        assert_eq!(sessions_csv(&store, 0).unwrap(), format!("{HEADER}\n"));
    }

    #[test]
    fn a_finished_session_becomes_one_line() {
        let mut store = SqliteStore::memory().unwrap();
        let start = morning();
        store
            .log_session("MMSNET001", "development", start, start + 3_600)
            .unwrap();

        assert_eq!(
            sessions_csv(&store, 0).unwrap(),
            format!(
                "{HEADER}\n{start},{},{},MMSNET001,development,3600,manual\n",
                start + 3_600,
                day_of(start),
            )
        );
    }

    #[test]
    fn quoting_is_only_needed_for_a_comma_or_a_quote() {
        assert_eq!(csv_field("development"), "development");
        assert_eq!(csv_field(""), "");
        assert_eq!(csv_field("1,5"), "\"1,5\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("two\nlines"), "\"two\nlines\"");
        assert_eq!(csv_field("carriage\rreturn"), "\"carriage\rreturn\"");
    }

    #[test]
    fn a_task_holding_a_comma_and_quotes_is_wrapped_and_its_quotes_doubled() {
        let mut store = SqliteStore::memory().unwrap();
        let start = morning();
        store
            .log_session("MMSNET001", "fix, the \"report\"", start, start + 600)
            .unwrap();

        assert_eq!(
            rows(&sessions_csv(&store, 0).unwrap()),
            [format!(
                "{start},{},{},MMSNET001,\"fix, the \"\"report\"\"\",600,manual",
                start + 600,
                day_of(start),
            )]
        );
    }

    #[test]
    fn a_task_spanning_two_lines_stays_one_row() {
        let mut store = SqliteStore::memory().unwrap();
        let start = morning();
        store
            .log_session("MMSNET001", "fix,\nthen \"ship\"", start, start + 600)
            .unwrap();

        let csv = sessions_csv(&store, 0).unwrap();
        // The newline is inside the quotes, so the raw text holds both the
        // break and the doubled quotes; splitting the file on lines would cut
        // this row in half, which is exactly what the quoting prevents.
        assert!(
            csv.contains("\"fix,\nthen \"\"ship\"\"\",600,manual\n"),
            "{csv}"
        );
        assert_eq!(csv.matches('\n').count(), 3, "header, row, trailing break");
    }

    #[test]
    fn a_running_session_has_an_empty_end_and_an_empty_worked() {
        let mut store = SqliteStore::memory().unwrap();
        let start = time::now_secs() - 60;
        store
            .start("MMSNET001", "development", start, false)
            .unwrap();

        let csv = sessions_csv(&store, 0).unwrap();
        let row = rows(&csv);
        assert_eq!(row.len(), 1);
        let fields: Vec<&str> = row[0].split(',').collect();
        assert_eq!(fields.len(), 7, "{}", row[0]);
        assert_eq!(fields[0], start.to_string());
        assert_eq!(fields[1], "", "no end yet");
        assert_eq!(fields[5], "", "no worked yet");
        assert_eq!(fields[6], "timer");
    }

    #[test]
    fn days_one_drops_a_session_from_three_days_ago_and_zero_keeps_it() {
        let mut store = SqliteStore::memory().unwrap();
        let long_ago = time::day_start(time::today() - TimeDelta::days(3)) + 9 * 3_600;
        store
            .log_session("MMSNET001", "development", long_ago, long_ago + 3_600)
            .unwrap();
        let today = morning();
        store
            .log_session("MMSNET001", "testing", today, today + 600)
            .unwrap();

        assert_eq!(rows(&sessions_csv(&store, 1).unwrap()).len(), 1);
        assert_eq!(rows(&sessions_csv(&store, 3).unwrap()).len(), 1);
        let csv = sessions_csv(&store, 0).unwrap();
        let all = rows(&csv);
        assert_eq!(all.len(), 2, "everything includes the old row");
        assert!(all[0].starts_with(&long_ago.to_string()));
    }
}
