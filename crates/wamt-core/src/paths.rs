//! Where wamt puts its files, and how the user changes that.
//!
//! `directories-next` gives the platform-correct place:
//!   Linux   ~/.local/share/wamt
//!   macOS   ~/Library/Application Support/wamt
//!   Windows %APPDATA%\wamt
//!
//! The database and `settings.toml` live in that one directory, and
//! `settings.toml` can name the database (`KEY_DATABASE`) — which is what
//! makes the in-app choice survive a desktop launcher that passes no flag.
//!
//! Database precedence (highest wins):
//!   1. --db <path>        (a flag the CLI passes straight to `SqliteStore::open`)
//!   2. the `database` key of <data dir>/settings.toml
//!   3. WAMT_DB=<file>
//!   4. WAMT_DATA_DIR=<dir>/wamt.db
//!   5. <platform data dir>/wamt/wamt.db

use std::path::{Path, PathBuf};
use std::{env, fs};

use directories_next::BaseDirs;

use crate::Result;
use crate::constants::{
    APP_DIR_NAME, DEFAULT_DB_FILENAME, ENV_DATA_DIR, ENV_DB, PLUGINS_DIR_NAME, SETTINGS_FILENAME,
};
use crate::settings::SettingsFile;

pub fn data_dir() -> PathBuf {
    if let Ok(from_env) = env::var(ENV_DATA_DIR) {
        return PathBuf::from(from_env);
    }
    match BaseDirs::new() {
        Some(dirs) => dirs.data_dir().join(APP_DIR_NAME),
        None => PathBuf::from(".").join(APP_DIR_NAME),
    }
}

pub fn settings_path() -> PathBuf {
    data_dir().join(SETTINGS_FILENAME)
}

pub fn db_path() -> PathBuf {
    db_path_in(
        &SettingsFile::open(&settings_path()),
        env::var_os(ENV_DB).map(PathBuf::from).as_deref(),
        &data_dir(),
    )
}

fn db_path_in(settings: &SettingsFile, from_env: Option<&Path>, data_dir: &Path) -> PathBuf {
    settings
        .get(crate::constants::KEY_DATABASE)
        .map(PathBuf::from)
        .or_else(|| from_env.map(Path::to_path_buf))
        .unwrap_or_else(|| data_dir.join(DEFAULT_DB_FILENAME))
}

pub fn plugins_dir() -> PathBuf {
    data_dir().join(PLUGINS_DIR_NAME)
}

/// Creates the data directory if it is not there yet. `fs::create_dir_all`
/// is the "mkdir -p" of Rust: it also creates missing parents and does not
/// complain if the directory already exists.
pub fn ensure_data_dir() -> Result<PathBuf> {
    let dir = data_dir();
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Used by `wamt data path` and `wamt data reset`. Never fails: a missing
/// database is information, not an error.
pub fn describe_data(db: &Path) -> String {
    let exists = db.exists();
    let size = fs::metadata(db).map(|m| m.len()).unwrap_or(0);

    let mut lines = vec![
        format!("data dir : {}", data_dir().display()),
        format!(
            "database : {} ({} bytes)",
            db.display(),
            if exists {
                size.to_string()
            } else {
                "missing, 0".to_string()
            }
        ),
    ];
    if plugins_dir().is_dir() {
        lines.push(format!("plugins  : {}", plugins_dir().display()));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::KEY_DATABASE;
    use crate::settings::SettingsFile;

    #[test]
    fn the_settings_file_names_the_database_before_the_environment_does() {
        let dir = std::env::temp_dir().join(format!("wamt-core-dbpath-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let mut file = SettingsFile::open(&dir.join(SETTINGS_FILENAME));

        assert_eq!(
            db_path_in(&file, None, &dir),
            dir.join(DEFAULT_DB_FILENAME),
            "nothing written guesses the platform place"
        );
        assert_eq!(
            db_path_in(&file, Some(Path::new("/from/env")), &dir),
            PathBuf::from("/from/env"),
            "WAMT_DB beats the guess"
        );

        file.set(KEY_DATABASE, "/from/file").expect("a write");
        assert_eq!(
            db_path_in(&file, Some(Path::new("/from/env")), &dir),
            PathBuf::from("/from/file"),
            "the in-app choice beats WAMT_DB"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_settings_file_lives_next_to_the_database() {
        let settings = settings_path();
        assert_eq!(settings.file_name().unwrap(), SETTINGS_FILENAME);
        assert_eq!(settings.parent().unwrap(), data_dir());
    }
}
