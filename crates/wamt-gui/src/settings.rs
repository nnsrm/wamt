//! What the bottom row of the window holds: four keys, their controls, and
//! what a stored value that this build does not know means.
//!
//! Core only moves strings, and the file beside the database keeps them.
//! Deciding that `days` is a number out of a list, that `theme` is one of
//! three words, and that an accent is a saved colour, the desktop, or the
//! variable beneath them, is this file's job.

use std::fmt;

use iced::Color;
use wamt_core::SettingsFile;

use crate::style;

pub const KEY_THEME: &str = "theme";
pub const KEY_DAYS: &str = "days";
pub const KEY_SOUND: &str = "sound";
pub const KEY_ACCENT: &str = "accent";

/// The theme the window is drawn with.
///
/// `System` asks the desktop whether it wants a dark palette and light and dark
/// answer that themselves; `style` asks it once, at startup. All three choices
/// are highlighted with the accent this desktop publishes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

pub const THEMES: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

const DEFAULT_THEME: ThemeChoice = ThemeChoice::System;

impl ThemeChoice {
    fn parse(text: &str) -> Option<Self> {
        THEMES
            .iter()
            .find(|choice| choice.to_string() == text)
            .copied()
    }
}

impl fmt::Display for ThemeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        })
    }
}
/// The highlight colour of the window: the desktop's answer, or one colour
/// the user picked instead. The file holds `system` or a hex; the names the
/// control shows are style's, so a hand-written hex of its own is honoured
/// and shown as the hex itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AccentChoice {
    System,
    Custom(Color),
}

/// The options of the accent control: `System` and the nine colours GNOME 47
/// offers, the same list the desktop probe reads names from.
pub const ACCENTS: [AccentChoice; 1 + style::SWATCHES.len()] = {
    let mut choices = [AccentChoice::System; 1 + style::SWATCHES.len()];
    let mut i = 0;
    while i < style::SWATCHES.len() {
        choices[i + 1] = AccentChoice::Custom(style::SWATCHES[i].1);
        i += 1;
    }
    choices
};

impl AccentChoice {
    fn parse(text: &str) -> Option<Self> {
        if text == "system" {
            return Some(Self::System);
        }
        style::hex(text).map(Self::Custom)
    }

    /// What the file keeps for this choice.
    pub fn to_stored(self) -> String {
        match self {
            Self::System => "system".to_string(),
            Self::Custom(color) => style::to_hex(color),
        }
    }
}

impl fmt::Display for AccentChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System => f.write_str("system"),
            Self::Custom(color) => match style::swatch_name(*color) {
                Some(name) => f.write_str(name),
                None => f.write_str(&style::to_hex(*color)),
            },
        }
    }
}

/// The colour the window is highlighted with: a saved choice beats the
/// variable, the variable beats the desktop. `system` is a saved choice too,
/// so it sends the variable away as well; the probe behind `probe` already
/// falls back to iced's own colour when the desktop answers nothing.
pub fn resolve_accent(saved: Option<AccentChoice>, variable: Option<&str>, probe: Color) -> Color {
    match saved {
        Some(AccentChoice::System) => probe,
        Some(AccentChoice::Custom(color)) => color,
        None => variable.and_then(style::hex).unwrap_or(probe),
    }
}

/// The four choices the window remembers. The accent is `None` until
/// something is saved, because an unsaved accent still lets `WAMT_ACCENT`
/// speak and a saved one, `system` included, does not.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub days: i64,
    pub sound: Sound,
    pub accent: Option<AccentChoice>,
}
/// offered, so anything else in the table is a value this build cannot draw.
pub const DAYS: [i64; 3] = [7, 14, 30];

const DEFAULT_DAYS: i64 = 14;

/// Whether the sound at the end of a session should play. The choice is stored
/// now so the notification feature finds it waiting; nothing plays it yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sound {
    Off,
    On,
}

pub const SOUNDS: [Sound; 2] = [Sound::Off, Sound::On];

const DEFAULT_SOUND: Sound = Sound::Off;

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: DEFAULT_THEME,
            days: DEFAULT_DAYS,
            sound: DEFAULT_SOUND,
            accent: None,
        }
    }
}

impl Sound {
    fn parse(text: &str) -> Option<Self> {
        SOUNDS
            .iter()
            .find(|sound| sound.to_string() == text)
            .copied()
    }
}

impl fmt::Display for Sound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::On => "on",
        })
    }
}

impl Settings {
    /// Reads the keys. Nothing here can fail: a file that answers badly is
    /// answered with the defaults, the same as the rest of the window does.
    pub fn load(file: &mut SettingsFile) -> Self {
        Self {
            theme: read(file, KEY_THEME, DEFAULT_THEME, ThemeChoice::parse),
            days: read(file, KEY_DAYS, DEFAULT_DAYS, |text| {
                text.parse().ok().filter(|days| DAYS.contains(days))
            }),
            sound: read(file, KEY_SOUND, DEFAULT_SOUND, Sound::parse),
            accent: read_accent(file),
        }
    }
}

/// The accent key. No line is no choice at all, which leaves `WAMT_ACCENT`
/// free to speak; a line this build cannot read becomes `system` in the
/// file, so the control never shows a guess the file disagrees with.
fn read_accent(file: &mut SettingsFile) -> Option<AccentChoice> {
    match file.get(KEY_ACCENT).map(AccentChoice::parse) {
        Some(Some(choice)) => Some(choice),
        Some(None) => {
            file.set(KEY_ACCENT, "system").ok();
            Some(AccentChoice::System)
        }
        None => None,
    }
}

/// One key, answered as one of the control's choices.
///
/// A key that was never written is simply the default: no line is added,
/// because nobody asked for one. A key that holds something outside the list
/// is the default *and* is rewritten, so the control never shows a guess the
/// file disagrees with.
fn read<T>(file: &mut SettingsFile, key: &str, default: T, parse: impl Fn(&str) -> Option<T>) -> T
where
    T: Copy + fmt::Display,
{
    let stored = file.get(key).map(str::to_owned);
    match stored.as_deref().and_then(parse) {
        Some(value) => value,
        None => {
            if stored.is_some() {
                file.set(key, &default.to_string()).ok();
            }
            default
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::color;
    use std::path::PathBuf;

    /// A settings file of this run, named after the test that asked for it, so
    /// no two tests share one and nobody's real settings.toml is touched.
    fn temp_settings(what: &str) -> PathBuf {
        std::env::temp_dir().join(format!("wamt-gui-{what}-{}.toml", std::process::id()))
    }

    /// A settings file holding exactly one key, and the path it lives at.
    fn file_with(what: &str, key: &str, value: &str) -> (PathBuf, SettingsFile) {
        let path = temp_settings(what);
        std::fs::remove_file(&path).ok();
        let mut file = SettingsFile::open(&path);
        file.set(key, value).expect("a write");
        (path, file)
    }

    #[test]
    fn nothing_written_means_the_defaults() {
        let path = temp_settings("defaults");
        std::fs::remove_file(&path).ok();
        let mut file = SettingsFile::open(&path);
        let settings = Settings::load(&mut file);
        assert_eq!(settings.theme, ThemeChoice::System);
        assert_eq!(settings.days, 14);
        assert_eq!(settings.sound, Sound::Off);
        assert_eq!(settings.accent, None);
        assert!(
            !path.exists(),
            "a default nobody asked for is not a line in the file"
        );
    }

    #[test]
    fn a_stored_value_comes_back_as_the_control_it_belongs_to() {
        let (_p, mut file) = file_with("theme", KEY_THEME, "dark");
        assert_eq!(Settings::load(&mut file).theme, ThemeChoice::Dark);
        let (_p, mut file) = file_with("days", KEY_DAYS, "30");
        assert_eq!(Settings::load(&mut file).days, 30);
        let (_p, mut file) = file_with("sound", KEY_SOUND, "on");
        assert_eq!(Settings::load(&mut file).sound, Sound::On);
    }

    #[test]
    fn a_value_that_is_not_one_of_the_choices_is_replaced_in_the_file() {
        let (path, mut file) = file_with("neon", KEY_THEME, "neon");
        assert_eq!(Settings::load(&mut file).theme, ThemeChoice::System);
        assert_eq!(SettingsFile::open(&path).get(KEY_THEME), Some("system"));

        // A day count is only accepted if the sidebar can be asked for it.
        let (path, mut file) = file_with("twenty-one", KEY_DAYS, "21");
        assert_eq!(Settings::load(&mut file).days, 14);
        assert_eq!(SettingsFile::open(&path).get(KEY_DAYS), Some("14"));

        let (_p, mut file) = file_with("twelve", KEY_DAYS, "twelve");
        assert_eq!(Settings::load(&mut file).days, 14);

        let (path, mut file) = file_with("maybe", KEY_SOUND, "maybe");
        assert_eq!(Settings::load(&mut file).sound, Sound::Off);
        assert_eq!(SettingsFile::open(&path).get(KEY_SOUND), Some("off"));
    }

    #[test]
    fn the_accent_key_holds_the_word_system_or_one_colour() {
        let (_p, mut file) = file_with("system", KEY_ACCENT, "system");
        assert_eq!(Settings::load(&mut file).accent, Some(AccentChoice::System));

        let (_p, mut file) = file_with("blue", KEY_ACCENT, "#3584e4");
        assert_eq!(
            Settings::load(&mut file).accent,
            Some(AccentChoice::Custom(color!(0x3584e4)))
        );

        // A colour nobody offered is still a colour, and comes back whole.
        let (_p, mut file) = file_with("violet", KEY_ACCENT, "#8a2be2");
        assert_eq!(
            Settings::load(&mut file).accent,
            Some(AccentChoice::Custom(color!(0x8a2be2)))
        );

        // The names are what the control shows, not what the file holds: a
        // name is a value this build does not store, and is replaced like any
        // other, with `system` as the answer.
        let (path, mut file) = file_with("purple-name", KEY_ACCENT, "purple");
        assert_eq!(Settings::load(&mut file).accent, Some(AccentChoice::System));
        assert_eq!(SettingsFile::open(&path).get(KEY_ACCENT), Some("system"));
    }

    #[test]
    fn the_accent_control_offers_the_desktop_and_the_nine_gnome_colours() {
        assert_eq!(ACCENTS[0], AccentChoice::System);
        assert_eq!(ACCENTS.len(), 1 + 9);
        for (name, colour) in style::SWATCHES {
            let choice = AccentChoice::Custom(colour);
            assert!(ACCENTS.contains(&choice));
            assert_eq!(choice.to_string(), name);
            // What the control writes, the file reads back as the same choice.
            assert_eq!(AccentChoice::parse(&choice.to_stored()), Some(choice));
        }
        assert_eq!(AccentChoice::System.to_stored(), "system");
        assert_eq!(
            AccentChoice::Custom(color!(0x8a2be2)).to_stored(),
            "#8a2be2"
        );
        // A colour outside the list shows itself as the hex it was stored as.
        assert_eq!(
            AccentChoice::Custom(color!(0x8a2be2)).to_string(),
            "#8a2be2"
        );
    }

    #[test]
    fn a_saved_accent_beats_the_variable_and_the_desktop_beats_nothing() {
        let probe = color!(0x112233);
        let blue = color!(0x3584e4);
        // Nothing saved: the variable is the accent.
        assert_eq!(resolve_accent(None, Some("#3584e4"), probe), blue);
        // Nothing saved, no variable: what the desktop published.
        assert_eq!(resolve_accent(None, None, probe), probe);
        // A variable that is not a colour counts as no variable.
        assert_eq!(resolve_accent(None, Some("teal"), probe), probe);
        // `system` saved is a saved choice too: the variable is sent away.
        assert_eq!(
            resolve_accent(Some(AccentChoice::System), Some("#3584e4"), probe),
            probe
        );
        // A colour saved is the strongest thing there is.
        assert_eq!(
            resolve_accent(Some(AccentChoice::Custom(blue)), Some("#ff0000"), probe),
            blue
        );
    }

    #[test]
    fn the_words_the_controls_write_are_the_words_the_file_keeps() {
        let path = temp_settings("words");
        std::fs::remove_file(&path).ok();
        let mut file = SettingsFile::open(&path);
        for choice in THEMES {
            file.set(KEY_THEME, &choice.to_string()).unwrap();
            assert_eq!(Settings::load(&mut file).theme, choice);
        }
        for days in DAYS {
            file.set(KEY_DAYS, &days.to_string()).unwrap();
            assert_eq!(Settings::load(&mut file).days, days);
        }
        for sound in SOUNDS {
            file.set(KEY_SOUND, &sound.to_string()).unwrap();
            assert_eq!(Settings::load(&mut file).sound, sound);
        }
        for choice in ACCENTS {
            file.set(KEY_ACCENT, &choice.to_stored()).unwrap();
            assert_eq!(Settings::load(&mut file).accent, Some(choice));
        }
        // One value per key, whatever the path through them was.
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "accent = \"#6f8396\"\ndays = \"30\"\nsound = \"on\"\ntheme = \"dark\"\n"
        );
    }
}
