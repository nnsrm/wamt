use serde::{Deserialize, Serialize};

use crate::analysis::similarity::distance;
use crate::{Result, WamtError};

/// A project is the outer box. `MMSNET001` is a project; "development",
/// "testing" and "reviewing" are tasks inside it.
///
/// `id` is stable and internal; `code` is what you type. That split is what
/// lets you rename or re-code a project later without losing the hours that
/// were logged against it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub code: String,
    pub description: Option<String>,
}

/// What an input means, checked against the names that are already stored.
/// Projects and tasks both answer "what did you mean?" with this.
///
/// Nobody has to remember how a project was named: "mms" finds `MMSNET001`,
/// and something that matches nothing starts a new project instead of being
/// refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guess {
    /// Typed the way it is stored.
    Known(String),
    /// Not typed the way it is stored, but only one stored name fits.
    Corrected(String),
    /// Matches nothing stored; this is the name a new one would get.
    New(String),
    /// Several stored names fit equally well, so we refuse to pick one.
    Ambiguous {
        input: String,
        candidates: Vec<String>,
    },
}

impl Guess {
    /// The project to use, or the reason the input cannot be used. Tasks do not
    /// come through here: an ambiguous task is kept as typed, never refused.
    pub fn code(&self) -> Result<String> {
        match self {
            Guess::Known(code) | Guess::Corrected(code) => Ok(code.clone()),
            Guess::New(name) => Project::canonical(name),
            Guess::Ambiguous { input, candidates } => Err(WamtError::AmbiguousProject {
                input: input.clone(),
                candidates: candidates.clone(),
            }),
        }
    }
}

/// Letters, digits and the few separators a project name may hold.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == ' ' || c == '-' || c == '.' || c == '_'
}

/// How far a typo may be: one edit for short names, two for long ones.
fn tolerance(len: usize) -> usize {
    usize::from(len >= 8) + 1
}

/// More than one stored project fits, which is the one answer we will not guess.
fn ambiguous(input: &str, hits: Vec<&String>) -> Guess {
    Guess::Ambiguous {
        input: input.to_string(),
        candidates: hits.into_iter().cloned().collect(),
    }
}

impl Project {
    /// Projects are stored in uppercase everywhere, so normalise once, here.
    pub fn normalize(code: &str) -> String {
        code.trim().to_uppercase()
    }

    /// The letters and digits of a name with every separator dropped, so
    /// "MMS-NET 001", "mms net 001" and "MMSNET001" compare equal.
    fn compact(text: &str) -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    }

    /// The shape the codes in the test fixtures take: MMSNET001, TSSTEN006,
    /// SMPLIC008R1.
    ///
    /// This is no longer a rule anyone has to follow; it only tells us when an
    /// input is a code of its own rather than a half-typed name. "MMSNET002"
    /// next to a stored "MMSNET001" is a different project, not a typo.
    ///
    /// Written as a scanner instead of a regex so you can see what a regex like
    /// `^[A-Z]{3,10}\d{3}(R\d+)?$` actually does: walk the string once, require
    /// letters, then digits, then an optional revision.
    pub fn looks_like_code(code: &str) -> bool {
        let code = Self::normalize(code);
        let bytes = code.as_bytes();
        let mut i = 0;

        let letters_start = i;
        while i < bytes.len() && bytes[i].is_ascii_uppercase() {
            i += 1;
        }
        let letters = i - letters_start;
        if !(3..=10).contains(&letters) {
            return false;
        }

        let digits_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let digits = i - digits_start;
        if !(1..=5).contains(&digits) {
            return false;
        }

        // optional revision: R1, R2, R10 ...
        if i < bytes.len() {
            if bytes[i] != b'R' {
                return false;
            }
            i += 1;
            let rev_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == rev_start {
                return false;
            }
        }

        i == bytes.len()
    }

    /// A name we are willing to store: what you typed, uppercased, with the
    /// spaces tidied. Anything outside letters, digits and `-. _` is refused.
    pub fn canonical(name: &str) -> Result<String> {
        let name = Self::normalize(&name.split_whitespace().collect::<Vec<_>>().join(" "));
        if name.is_empty() {
            return Err(WamtError::Input("a project needs a name".to_string()));
        }
        if !name.chars().all(is_name_char) {
            return Err(WamtError::Input(format!(
                "'{name}' has characters a project name cannot have"
            )));
        }
        Ok(name)
    }

    /// Which project does `input` name? Stored projects win over new ones, and
    /// a near miss is corrected instead of refused. In order:
    ///
    /// 1. the same name, ignoring case
    /// 2. the same letters and digits: "mms net 001" is MMSNET001
    /// 3. the start of one stored name: "mms" is MMSNET001
    /// 4. digits only: "001" is the project whose name ends in 001
    /// 5. a typo, unless the input is a code of its own (see `looks_like_code`)
    ///    and the same length as a stored one: MMSNET002 next to MMSNET001 is
    ///    a different project, while MMSNET01 only lost a digit.
    ///
    /// Whatever is left over is a new project.
    pub fn guess(input: &str, known: &[String]) -> Guess {
        let want = Self::normalize(input);
        if want.is_empty() {
            return Guess::New(String::new());
        }

        if let Some(hit) = known.iter().find(|p| Self::normalize(p) == want) {
            return Guess::Known(hit.clone());
        }

        let key = Self::compact(&want);
        let keys: Vec<(String, &String)> = known.iter().map(|p| (Self::compact(p), p)).collect();

        let same: Vec<&String> = keys
            .iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, p)| *p)
            .collect();
        if same.len() == 1 {
            return Guess::Corrected(same[0].clone());
        }
        if same.len() > 1 {
            return ambiguous(input, same);
        }

        let starts: Vec<&String> = keys
            .iter()
            .filter(|(k, _)| k.starts_with(&key))
            .map(|(_, p)| *p)
            .collect();
        if starts.len() == 1 {
            return Guess::Corrected(starts[0].clone());
        }
        if starts.len() > 1 {
            return ambiguous(input, starts);
        }

        if key.chars().all(|c| c.is_ascii_digit()) {
            let ends: Vec<&String> = keys
                .iter()
                .filter(|(k, _)| k.ends_with(&key))
                .map(|(_, p)| *p)
                .collect();
            if ends.len() == 1 {
                return Guess::Corrected(ends[0].clone());
            }
            if ends.len() > 1 {
                return ambiguous(input, ends);
            }
        }

        let near: Vec<(usize, &String)> = keys
            .iter()
            .filter(|(k, _)| !Self::looks_like_code(&want) || k.len() != key.len())
            .map(|(k, p)| (distance(&key, k), *p))
            .filter(|(d, _)| *d <= tolerance(key.len()))
            .collect();

        if let Some(best) = near.iter().map(|(d, _)| *d).min() {
            let hits: Vec<&String> = near
                .iter()
                .filter(|(d, _)| *d == best)
                .map(|(_, p)| *p)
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

    fn known(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn real_codes_are_recognised() {
        for code in ["MMSNET001", "TSSTEN006", "SMPLIC008R1", "vmsgac010"] {
            assert!(
                Project::looks_like_code(code),
                "{code} should look like a code"
            );
        }
        for code in [
            "",
            "MMS",
            "MMSNET",
            "001",
            "MMSNET001X",
            "MMS_NET001",
            "MMSNET001R",
        ] {
            assert!(
                !Project::looks_like_code(code),
                "{code} should not look like a code"
            );
        }
    }

    #[test]
    fn names_are_stored_uppercase_and_tidy() {
        assert_eq!(Project::canonical("  billing ").unwrap(), "BILLING");
        assert_eq!(
            Project::canonical("machine  learning").unwrap(),
            "MACHINE LEARNING"
        );
        assert_eq!(Project::canonical("mms-net 001").unwrap(), "MMS-NET 001");
    }

    #[test]
    fn a_name_needs_letters_or_digits() {
        assert!(Project::canonical("").is_err());
        assert!(Project::canonical("   ").is_err());
        assert!(Project::canonical("billing/2024").is_err());
        assert!(Project::canonical("billing?").is_err());
    }

    #[test]
    fn a_project_that_exists_is_found_whatever_the_case() {
        let known = known(&["MMSNET001", "VMSGAC010"]);
        assert_eq!(
            Project::guess("mmsnet001", &known),
            Guess::Known("MMSNET001".into())
        );
        assert_eq!(
            Project::guess(" MMSNET001 ", &known),
            Guess::Known("MMSNET001".into())
        );
    }

    #[test]
    fn separators_do_not_matter() {
        let known = known(&["MMSNET001", "SMPLIC008R1"]);
        assert_eq!(
            Project::guess("mms net 001", &known),
            Guess::Corrected("MMSNET001".into())
        );
        assert_eq!(
            Project::guess("smp-lic008-r1", &known),
            Guess::Corrected("SMPLIC008R1".into())
        );
    }

    #[test]
    fn the_start_of_a_name_is_enough_when_only_one_project_starts_that_way() {
        let known = known(&["MMSNET001", "VMSGAC010"]);
        assert_eq!(
            Project::guess("mms", &known),
            Guess::Corrected("MMSNET001".into())
        );
        assert_eq!(
            Project::guess("vmsgac", &known),
            Guess::Corrected("VMSGAC010".into())
        );
    }

    #[test]
    fn two_projects_starting_the_same_way_are_not_a_coin() {
        let known = known(&["MMSNET001", "MMSNET002"]);
        let guess = Project::guess("mms", &known);
        assert_eq!(
            guess,
            Guess::Ambiguous {
                input: "mms".into(),
                candidates: known.clone(),
            }
        );
        assert!(guess.code().is_err());
    }

    #[test]
    fn digits_alone_find_the_project_that_ends_with_them() {
        let known = known(&["MMSNET001", "VMSGAC010"]);
        assert_eq!(
            Project::guess("001", &known),
            Guess::Corrected("MMSNET001".into())
        );
        assert_eq!(
            Project::guess("010", &known),
            Guess::Corrected("VMSGAC010".into())
        );
    }

    #[test]
    fn a_typo_is_corrected_but_a_different_code_is_not() {
        let known = known(&["MMSNET001"]);
        assert_eq!(
            Project::guess("mmsnet01", &known),
            Guess::Corrected("MMSNET001".into())
        );
        assert_eq!(
            Project::guess("mmsne001", &known),
            Guess::Corrected("MMSNET001".into())
        );
        // one edit away, but it is a code of its own: a new project, not a typo
        assert_eq!(
            Project::guess("MMSNET002", &known),
            Guess::New("MMSNET002".into())
        );
    }

    #[test]
    fn a_plain_word_that_matches_nothing_is_a_new_project() {
        let known = known(&["MMSNET001"]);
        assert_eq!(
            Project::guess("billing", &known),
            Guess::New("BILLING".into())
        );
        assert_eq!(Project::guess("billing", &known).code().unwrap(), "BILLING");
    }

    #[test]
    fn an_empty_input_cannot_be_a_project() {
        assert_eq!(
            Project::guess("  ", &known(&["MMSNET001"])),
            Guess::New(String::new())
        );
        assert!(Project::guess("", &[]).code().is_err());
    }
}
