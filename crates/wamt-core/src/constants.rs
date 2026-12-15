//! Names that must match in more than one place, so they live in one spot.

/// Environment variable that overrides where wamt keeps its files.
/// `WAMT_DATA_DIR=/tmp/wamt-test wamt list`
pub const ENV_DATA_DIR: &str = "WAMT_DATA_DIR";

/// Environment variable that overrides the database file itself.
pub const ENV_DB: &str = "WAMT_DB";

pub const APP_DIR_NAME: &str = "wamt";
pub const DEFAULT_DB_FILENAME: &str = "wamt.db";

/// The file every setting lives in, next to the database.
pub const SETTINGS_FILENAME: &str = "settings.toml";

/// The `settings.toml` key that names the database file itself: the one
/// setting that cannot live in the database.
pub const KEY_DATABASE: &str = "database";
pub const PLUGINS_DIR_NAME: &str = "plugins";
