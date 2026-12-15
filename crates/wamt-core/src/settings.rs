//! `settings.toml`: every setting, in the data directory, as one table of
//! string pairs.
//!
//! Core only moves strings: deciding what a key means is the GUI's job, and
//! the file's shape is the shape the database's `settings` table had. The
//! file lives next to the database (`paths::settings_path`), so
//! `WAMT_DATA_DIR` redirects it too, and its `database` key (`KEY_DATABASE`)
//! can name the database itself.
//!
//! A file that is missing, unreadable, or not a table of strings reads as
//! empty — the same all-or-nothing answer a badly answered row gets.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::Result;

/// The file's keys and values, read once when it is opened.
#[derive(Debug, Clone)]
pub struct SettingsFile {
    path: PathBuf,
    values: BTreeMap<String, String>,
}

impl SettingsFile {
    /// Reads the file. It never fails and creates nothing: a run that
    /// changes no setting grows no file.
    pub fn open(path: &Path) -> Self {
        let values = fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            values,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Writes one key, then the whole file: a setting is on disk before the
    /// message that changed it is handled.
    pub fn set(&mut self, key: &str, value: &str) -> Result<()> {
        self.values.insert(key.to_string(), value.to_string());
        self.write()
    }

    /// Adds rows only for keys the file does not already have, then writes
    /// once: a file a user edited is the fresh store, and the database's
    /// table is a one-time import.
    pub fn copy_missing(&mut self, rows: &[(String, String)]) -> Result<()> {
        let mut grew = false;
        for (key, value) in rows {
            if !self.values.contains_key(key) {
                self.values.insert(key.clone(), value.clone());
                grew = true;
            }
        }
        if grew { self.write() } else { Ok(()) }
    }

    fn write(&self) -> Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(self.path(), toml::to_string(&self.values)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::SettingsFile;
    use std::path::PathBuf;

    /// A unique path under the system temp dir, named after the test that
    /// asked for it, so no two runs share one settings file.
    fn temp_settings(what: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "wamt-core-{what}-{}-{nanos}.toml",
            std::process::id()
        ))
    }

    #[test]
    fn a_written_key_comes_back_from_a_reopen() {
        let path = temp_settings("roundtrip");
        std::fs::remove_file(&path).ok();
        let mut file = SettingsFile::open(&path);
        assert_eq!(file.get("theme"), None);
        file.set("theme", "dark").expect("a write");
        file.set("days", "14").expect("a write");
        file.set("theme", "light").expect("a write");

        let again = SettingsFile::open(&path);
        assert_eq!(again.get("theme"), Some("light"), "one key is one value");
        assert_eq!(again.get("days"), Some("14"));
        assert_eq!(again.get("nobody-wrote-this"), None);

        // The whole file, exactly: one table of string pairs, keys in order.
        let text = std::fs::read_to_string(&path).expect("the file is there");
        assert_eq!(text, "days = \"14\"\ntheme = \"light\"\n");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn reading_a_file_that_is_not_there_grows_nothing() {
        let path = temp_settings("missing");
        let file = SettingsFile::open(&path);
        assert_eq!(file.get("theme"), None);
        assert!(!path.exists(), "a run that changes nothing grows no file");
    }

    #[test]
    fn a_file_that_is_not_a_table_of_strings_reads_as_empty() {
        let path = temp_settings("broken");
        std::fs::write(&path, "theme = [[not toml").expect("a write");
        assert_eq!(SettingsFile::open(&path).get("theme"), None);

        // One value that is not a string fails the whole table, not just the
        // key: the same all-or-nothing answer a badly written row gets.
        std::fs::write(&path, "theme = \"dark\"\ndays = 30\n").expect("a write");
        assert_eq!(SettingsFile::open(&path).get("theme"), None);

        // Writing over a broken file replaces it entirely.
        let mut file = SettingsFile::open(&path);
        file.set("theme", "dark").expect("a write");
        assert_eq!(
            std::fs::read_to_string(&path).expect("the file is there"),
            "theme = \"dark\"\n"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn copy_missing_adds_only_the_keys_the_file_lacks() {
        let path = temp_settings("copy");
        std::fs::remove_file(&path).ok();
        let mut file = SettingsFile::open(&path);
        file.set("theme", "light").expect("a write");
        file.copy_missing(&[
            ("theme".to_string(), "dark".to_string()),
            ("days".to_string(), "30".to_string()),
        ])
        .expect("a write");

        let again = SettingsFile::open(&path);
        assert_eq!(
            again.get("theme"),
            Some("light"),
            "the file's own answer wins"
        );
        assert_eq!(
            again.get("days"),
            Some("30"),
            "a key the file lacks arrives"
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the file is there"),
            "days = \"30\"\ntheme = \"light\"\n"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_set_creates_the_folder_it_needs() {
        let root = std::env::temp_dir().join(format!("wamt-core-nested-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let path = root.join("deeper").join("settings.toml");

        let mut file = SettingsFile::open(&path);
        file.set("theme", "dark").expect("a write");
        assert_eq!(SettingsFile::open(&path).get("theme"), Some("dark"));
        std::fs::remove_dir_all(&root).ok();
    }
}
