use serde::{Deserialize, Serialize};

use crate::Guess;
use crate::analysis::similarity::distance;

/// A task is the *kind of work* inside a project: development, testing,
/// reviewing. It is not a time span — time spans are `Session`s.
///
/// This is the fix for the problem in your old code: a `Task` there *was* a
/// time span (`start_time`/`end_time`), so stopping it destroyed the record of
/// it having run, and starting it again created a duplicate row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
}

/// How far a typo may be: nothing for a short word, one edit from six
/// characters, two from ten. Below six, "test" and "testt" are two words
/// rather than one word mistyped.
fn tolerance(len: usize) -> usize {
    if len >= 10 {
        2
    } else if len >= 6 {
        1
    } else {
        0
    }
}

/// The shortest abbreviation allowed to guess. "d" is the start of every task
/// that starts with a d, which is a coin toss, not a guess.
const MIN_PREFIX: usize = 3;

/// More than one stored task fits, which is the one answer we will not pick.
fn ambiguous(input: &str, hits: Vec<&String>) -> Guess {
    Guess::Ambiguous {
        input: input.to_string(),
        candidates: hits.into_iter().cloned().collect(),
    }
}

impl Task {
    pub fn normalize(name: &str) -> String {
        name.trim().to_lowercase()
    }

    /// Which task does `input` name? Checked against the tasks of one project,
    /// because "testing" in MMSNET001 and "testing" in TSSTEN006 are different
    /// rows. In order:
    ///
    /// 1. the same name, ignoring case
    /// 2. the start of one stored name: "dev" is development, but only from
    ///    three typed characters up
    /// 3. a typo: "developmnt" is development
    ///
    /// Whatever is left over is a new task. Names are words, not codes, so the
    /// spaces a human typed stay part of the word.
    pub fn guess(input: &str, known: &[String]) -> Guess {
        let want = Self::normalize(input);
        if want.is_empty() {
            return Guess::New(String::new());
        }

        if let Some(hit) = known.iter().find(|t| Self::normalize(t) == want) {
            return Guess::Known(hit.clone());
        }

        let starts: Vec<&String> = if want.chars().count() >= MIN_PREFIX {
            known
                .iter()
                .filter(|t| Self::normalize(t).starts_with(&want))
                .collect()
        } else {
            Vec::new()
        };
        if starts.len() == 1 {
            return Guess::Corrected(starts[0].clone());
        }
        if starts.len() > 1 {
            return ambiguous(input, starts);
        }

        let near: Vec<(usize, &String)> = known
            .iter()
            .map(|t| (distance(&want, &Self::normalize(t)), t))
            .filter(|(d, _)| *d <= tolerance(want.chars().count()))
            .collect();

        if let Some(best) = near.iter().map(|(d, _)| *d).min() {
            let hits: Vec<&String> = near
                .iter()
                .filter(|(d, _)| *d == best)
                .map(|(_, t)| *t)
                .collect();
            if hits.len() == 1 {
                return Guess::Corrected(hits[0].clone());
            }
            return ambiguous(input, hits);
        }

        Guess::New(want)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_task_that_exists_is_found_whatever_the_case() {
        assert_eq!(
            Task::guess("  Development ", &known(&["development"])),
            Guess::Known("development".into())
        );
    }

    #[test]
    fn a_typo_is_corrected_and_a_short_word_is_not() {
        assert_eq!(
            Task::guess("developmnt", &known(&["development"])),
            Guess::Corrected("development".into())
        );
        assert_eq!(
            Task::guess("documenttion", &known(&["documentation"])),
            Guess::Corrected("documentation".into()),
            "two edits are allowed once the word is ten characters long"
        );
        // below six typed characters nothing is close enough to correct
        assert_eq!(
            Task::guess("testn", &known(&["testing"])),
            Guess::New("testn".into())
        );
        assert_eq!(
            Task::guess("testng", &known(&["testing"])),
            Guess::Corrected("testing".into())
        );
    }

    #[test]
    fn the_start_of_a_word_is_enough_when_only_one_task_starts_that_way() {
        assert_eq!(
            Task::guess("doc", &known(&["documentation", "testing"])),
            Guess::Corrected("documentation".into())
        );
        assert_eq!(
            Task::guess("devel", &known(&["development"])),
            Guess::Corrected("development".into())
        );
    }

    #[test]
    fn two_letters_and_two_tasks_are_not_a_coin() {
        let tasks = known(&["development", "devops"]);
        assert_eq!(Task::guess("de", &tasks), Guess::New("de".into()));
        assert_eq!(
            Task::guess("dev", &tasks),
            Guess::Ambiguous {
                input: "dev".into(),
                candidates: tasks.clone(),
            }
        );
    }

    #[test]
    fn a_word_nobody_has_used_is_a_new_task() {
        assert_eq!(
            Task::guess("Reviewing", &known(&["development", "testing"])),
            Guess::New("reviewing".into())
        );
        assert_eq!(
            Task::guess("", &known(&["development"])),
            Guess::New("".into())
        );
    }
}
