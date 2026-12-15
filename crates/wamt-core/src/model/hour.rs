use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{Result, WamtError};

/// Your original struct, kept on purpose: one simple type for "1:23:05".
///
/// The one thing to remember: this type is a *quantity* of time (a duration),
/// not a *moment* on the clock. When you later add daily plans ("start at
/// 09:00"), do not store that in `Hour` and then add the two together; store
/// moments as unix seconds (`i64`) and convert to `Hour` only to display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hour {
    pub hour: u64,
    pub minute: u64,
    pub second: u64,
}

impl Hour {
    pub const ZERO: Hour = Hour {
        hour: 0,
        minute: 0,
        second: 0,
    };

    /// 4985 seconds -> Hour { hour: 1, minute: 23, second: 5 }
    pub fn from_secs(total: u64) -> Self {
        Self {
            hour: total / 3600,
            minute: (total % 3600) / 60,
            second: total % 60,
        }
    }

    /// The inverse of `from_secs`.
    pub fn as_secs(&self) -> u64 {
        self.hour * 3600 + self.minute * 60 + self.second
    }

    pub fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }
}

/// `FromStr` is the trait behind `.parse()`. Your old version called
/// `.unwrap()` four times, so `"9"` or `"a:b:c"` crashed the program.
/// A `from_str` that panics is a bug: the whole point of `Result` is to hand
/// the failure to the caller instead of dying.
impl FromStr for Hour {
    type Err = WamtError;

    fn from_str(text: &str) -> Result<Self> {
        let parts: Vec<&str> = text.trim().split(':').collect();
        if parts.len() != 3 {
            return Err(WamtError::Input(format!(
                "'{text}' is not hh:mm:ss (found {} parts)",
                parts.len()
            )));
        }

        let parsed: Vec<u64> = parts
            .iter()
            .map(|p| {
                p.parse::<u64>()
                    .map_err(|_| WamtError::Input(format!("'{p}' is not a number in '{text}'")))
            })
            .collect::<std::result::Result<_, _>>()?;

        if parsed[1] > 59 || parsed[2] > 59 {
            return Err(WamtError::Input(format!(
                "minutes and seconds must be 0..=59 in '{text}'"
            )));
        }

        Ok(Self {
            hour: parsed[0],
            minute: parsed[1],
            second: parsed[2],
        })
    }
}

/// `Display` is the trait behind `{}` in `println!`. `{:02}` means "width 2,
/// padded with zeros".
impl fmt::Display for Hour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secs_round_trip() {
        assert_eq!(Hour::from_secs(4985).to_string(), "01:23:05");
        assert_eq!("01:23:05".parse::<Hour>().unwrap().as_secs(), 4985);
    }

    #[test]
    fn garbage_is_rejected_not_panicking() {
        assert!("9".parse::<Hour>().is_err());
        assert!("a:b:c".parse::<Hour>().is_err());
        assert!("1:75:0".parse::<Hour>().is_err());
    }
}
