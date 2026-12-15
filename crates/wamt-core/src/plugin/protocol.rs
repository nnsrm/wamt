//! The contract between wamt and a plugin.
//!
//! A plugin is just a program. wamt writes one `Request` as JSON to its stdin,
//! the plugin writes one `Response` as JSON to its stdout and exits 0.
//! Anything on stderr is shown to the human; a non-zero exit code is an error.
//!
//! Why a subprocess and not a `.so`? Because a `.so` plugin must be compiled
//! against the exact same Rust compiler and the exact same version of
//! wamt-core, or it corrupts memory. A subprocess can be written in bash,
//! python, or C, and if it crashes wamt keeps running.

use serde::{Deserialize, Serialize};

use crate::analysis::table::Table;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    /// What the plugin is being asked to do, e.g. "report".
    pub command: String,
    /// Free-form arguments, e.g. `{"kind": "by-project", "days": 7}`.
    #[serde(default)]
    pub args: serde_json::Value,
}

impl Request {
    pub fn new(command: &str, args: serde_json::Value) -> Self {
        Self {
            command: command.to_string(),
            args,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Response {
    pub title: String,
    #[serde(default)]
    pub columns: Vec<String>,
    /// Rows of strings: the plugin formats its own numbers.
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
}

impl Response {
    pub fn into_table(self) -> Table {
        Table {
            title: self.title,
            columns: self.columns,
            rows: self.rows,
        }
    }
}
