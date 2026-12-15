//! wamt-core: everything that is *not* a screen and *not* a command line.
//!
//! If a piece of logic here ever needs to know about iced widgets or clap
//! arguments, it is in the wrong crate: move it to wamt-gui / wamt-cli.

pub mod analysis;
pub mod constants;
pub mod error;
pub mod export;
pub mod model;
pub mod paths;
pub mod plugin;
pub mod settings;
pub mod store;
pub mod time;

pub use error::{Result, WamtError};
pub use model::{
    ActiveSession, Guess, Hour, Project, SOURCE_MANUAL, SOURCE_TIMER, Session, SessionDetail, Task,
};
pub use settings::SettingsFile;
pub use store::SqliteStore;
