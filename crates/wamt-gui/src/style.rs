//! The window should look like the rest of the desktop, and it does not: iced
//! paints the palette it ships with. So we ask the desktop for the two numbers
//! it publishes — whether the user wants dark, and what colour the desktop is
//! highlighted with — and build iced's palette around them. Only the values
//! come from the desktop; the design stays wamt's.
//!
//! Like the font, the desktop is asked once, at startup. What the user saved
//! outranks everything: the accent is decided in `settings`, and `WAMT_ACCENT`
//! only applies when the settings file holds no accent at all.

use std::sync::OnceLock;

use iced::theme::Palette;
use iced::theme::palette::Extended;
use iced::{Color, Theme, color};

use crate::font::ask;
use crate::settings::ThemeChoice;

/// The accent iced would have used anyway. A desktop that answers nothing, or
/// one this build cannot read, keeps the window it has always drawn.
const DEFAULT_ACCENT: Color = Palette::LIGHT.primary;

/// How far the window background mixes towards the accent. Small on purpose:
/// the window should feel warm, not painted. One mix answers both themes: on
/// the light ramp it darkens the background a little, on the dark ramp it
/// lightens it.
pub(crate) const BACKGROUND_TINT: f32 = 0.04;

/// What the desktop published.
struct Desktop {
    dark: bool,
    accent: Color,
}

/// Asks the desktop once per run; the setting programs are separate processes
/// and the answer does not change while the window is open.
fn desktop() -> &'static Desktop {
    static ONCE: OnceLock<Desktop> = OnceLock::new();
    ONCE.get_or_init(|| Desktop {
        dark: prefer_dark(),
        accent: desktop_accent().unwrap_or(DEFAULT_ACCENT),
    })
}

/// The theme for one of the three choices the bottom row offers, highlighted
/// with the accent the window resolved to. The two ramps are iced's own, so
/// light and dark change only light versus dark, and both carry their
/// background a little towards the accent.
pub fn theme(choice: ThemeChoice, accent: Color) -> Theme {
    let dark = match choice {
        ThemeChoice::System => desktop().dark,
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
    };
    let ramp = if dark { Palette::DARK } else { Palette::LIGHT };
    let label = accent_label(accent, dark);
    Theme::custom_with_fn(
        if dark { "wamt dark" } else { "wamt light" },
        Palette {
            primary: accent,
            background: mix(ramp.background, accent, BACKGROUND_TINT),
            ..ramp
        },
        |palette| {
            let mut extended = Extended::generate(palette);
            extended.primary.base.text = label;
            extended.primary.weak.text = label;
            extended.primary.strong.text = label;
            extended
        },
    )
}

/// The label iced paints on buttons filled with the accent. Left alone, iced
/// asks `readable()` for 6.0 contrast, no saturated accent reaches it, and the
/// tiebreak then flips on the accent's exact luminance — which is how the same
/// red gave white labels on one machine and black on another. We decide the
/// same label ourselves: the theme's own ink when it is legible on the accent
/// (WCAG 3.0, the floor for the large bold labels buttons carry), the other
/// ink only when it is not.
fn accent_label(accent: Color, dark: bool) -> Color {
    let wanted = if dark { Color::WHITE } else { Color::BLACK };
    let other = if dark { Color::BLACK } else { Color::WHITE };
    if contrast(wanted, accent) >= 3.0 {
        wanted
    } else {
        other
    }
}

/// WCAG contrast ratio of two colours, 1.0 to 21.0.
fn contrast(a: Color, b: Color) -> f32 {
    let channel = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lightness =
        |c: Color| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
    let (hi, lo) = if lightness(a) >= lightness(b) {
        (lightness(a), lightness(b))
    } else {
        (lightness(b), lightness(a))
    };
    (hi + 0.05) / (lo + 0.05)
}

/// The accent when nothing is saved: `WAMT_ACCENT` if it holds a colour,
/// and otherwise what the desktop published.
pub fn accent() -> Color {
    crate::settings::resolve_accent(
        None,
        std::env::var("WAMT_ACCENT").ok().as_deref(),
        probe_accent(),
    )
}

/// The accent the desktop published, before the variable and before any
/// saved choice.
pub fn probe_accent() -> Color {
    desktop().accent
}

/// The nine accents GNOME 47 offers, named and coloured by libadwaita: the
/// picker's swatches and the probe's name table at once.
pub const SWATCHES: [(&str, Color); 9] = [
    ("blue", color!(0x3584e4)),
    ("teal", color!(0x2190a4)),
    ("green", color!(0x3a944a)),
    ("yellow", color!(0xc88800)),
    ("orange", color!(0xed5b00)),
    ("red", color!(0xe62d42)),
    ("pink", color!(0xd56199)),
    ("purple", color!(0x9141ac)),
    ("slate", color!(0x6f8396)),
];

/// The name of a swatch, if this colour is one.
pub(crate) fn swatch_name(color: Color) -> Option<&'static str> {
    SWATCHES.iter().find(|(_, c)| *c == color).map(|(n, _)| *n)
}

/// Linear mix of one colour into another: `t` of `other`, the rest of `base`.
pub(crate) fn mix(base: Color, other: Color, t: f32) -> Color {
    Color::from_rgb(
        base.r + (other.r - base.r) * t,
        base.g + (other.g - base.g) * t,
        base.b + (other.b - base.b) * t,
    )
}

/// `#rrggbb` for a colour, the shape the settings file keeps accents in.
pub(crate) fn to_hex(color: Color) -> String {
    let byte = |value: f32| (value * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    )
}

// ---- light or dark -------------------------------------------------------

fn prefer_dark() -> bool {
    match std::env::consts::OS {
        // The one key Windows publishes; 1 means the desktop is light.
        "windows" => ask(
            "reg",
            &[
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ],
        )
        .is_some_and(|printed| windows_is_dark(&printed)),
        // The key does not exist when the desktop is light, so `defaults`
        // failing is the answer, and the answer is light.
        "macos" => ask("defaults", &["read", "-g", "AppleInterfaceStyle"]).is_some(),
        _ => match kde_scheme() {
            Some(scheme) => kde_is_dark(&scheme),
            None => gnome_scheme().is_some_and(|scheme| gnome_is_dark(&scheme)),
        },
    }
}

fn kde_scheme() -> Option<String> {
    ask(
        "kreadconfig6",
        &[
            "--file",
            "kdeglobals",
            "--group",
            "General",
            "--key",
            "ColorScheme",
        ],
    )
}

fn gnome_scheme() -> Option<String> {
    ask(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
    )
}

/// Plasma has no light/dark flag: the scheme name says it, and every dark
/// scheme this build has seen ends in `Dark` (`BreezeDark`).
fn kde_is_dark(scheme: &str) -> bool {
    scheme.trim().to_ascii_lowercase().ends_with("dark")
}

fn gnome_is_dark(scheme: &str) -> bool {
    scheme
        .trim()
        .trim_matches('\'')
        .eq_ignore_ascii_case("prefer-dark")
}

fn windows_is_dark(printed: &str) -> bool {
    dword(printed) == Some(0)
}

// ---- the accent ----------------------------------------------------------

fn desktop_accent() -> Option<Color> {
    match std::env::consts::OS {
        "windows" => ask(
            "reg",
            &[
                "query",
                r"HKCU\Software\Microsoft\Windows\DWM",
                "/v",
                "AccentColor",
            ],
        )
        .and_then(|printed| windows_color(&printed)),
        // macOS keeps its accents in AppKit. `AppleAccentColor` is an index
        // into a table Apple does not publish, and the colours behind it change
        // with the appearance, so reading it would mean inventing numbers:
        // macOS keeps the default accent.
        "macos" => None,
        _ => kde_accent().or_else(gnome_accent),
    }
}

/// Plasma keeps the selection colour in `Colors:Selection`. Plasma 6 leaves
/// `Highlight` empty and puts the colour in `BackgroundNormal`.
fn kde_accent() -> Option<Color> {
    ["Highlight", "BackgroundNormal"].iter().find_map(|key| {
        rgb(&ask(
            "kreadconfig6",
            &[
                "--file",
                "kdeglobals",
                "--group",
                "Colors:Selection",
                "--key",
                key,
            ],
        )?)
    })
}

fn gnome_accent() -> Option<Color> {
    ask(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "accent-color"],
    )
    .and_then(|printed| gnome_color(&printed))
}

/// `r,g,b`, which is how KDE writes its colours and how GNOME writes them when
/// it does not have a name for them.
fn rgb(spec: &str) -> Option<Color> {
    let numbers: Vec<u8> = spec
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<Vec<u8>>>()?;
    match numbers.as_slice() {
        [r, g, b] => Some(Color::from_rgb8(*r, *g, *b)),
        _ => None,
    }
}

/// `#rrggbb`, which is also the shape `WAMT_ACCENT` and the settings file
/// keep colours in.
pub(crate) fn hex(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(Color::from_rgb8(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

/// What `gsettings get ... accent-color` prints: a name since GNOME 47, an
/// `rgb(...)` or a `#rrggbb` on the distributions that patched the key, and
/// nothing at all on a GNOME that never had it.
fn gnome_color(printed: &str) -> Option<Color> {
    let value = printed.trim().trim_matches('\'').trim();
    match value
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Some(inner) => rgb(inner),
        None => hex(value).or_else(|| gnome_name(&value.to_ascii_lowercase())),
    }
}

/// The nine accents GNOME 47 offers: the names and colours live in `SWATCHES`.
fn gnome_name(name: &str) -> Option<Color> {
    SWATCHES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, colour)| *colour)
}

/// The number a `reg query` line holds.
fn dword(printed: &str) -> Option<u32> {
    let digits = printed
        .split_whitespace()
        .find_map(|word| word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")))?;
    u32::from_str_radix(digits, 16).ok()
}

/// DWM prints its accent as `0xAABBGGRR`: the three bytes of the colour in the
/// opposite order.
fn windows_color(printed: &str) -> Option<Color> {
    let value = dword(printed)?;
    Some(Color::from_rgb8(
        value as u8,
        (value >> 8) as u8,
        (value >> 16) as u8,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kde_writes_its_accent_as_r_g_b() {
        assert_eq!(rgb("61,174,233"), Some(Color::from_rgb8(61, 174, 233)));
        assert_eq!(rgb("61, 174, 233"), Some(Color::from_rgb8(61, 174, 233)));
        assert_eq!(rgb(""), None);
        assert_eq!(rgb("61,174"), None);
        assert_eq!(rgb("61,174,233,255"), None);
        assert_eq!(rgb("61,174,none"), None);
    }

    #[test]
    fn the_override_is_a_hash_and_six_digits() {
        assert_eq!(hex("#1a5fb4"), Some(Color::from_rgb8(0x1a, 0x5f, 0xb4)));
        assert_eq!(hex("1a5fb4"), Some(Color::from_rgb8(0x1a, 0x5f, 0xb4)));
        assert_eq!(hex("#1a5fb"), None);
        assert_eq!(hex("blue"), None);
    }

    #[test]
    fn the_window_background_tints_a_little_towards_the_accent() {
        let total = |c: Color| c.r + c.g + c.b;
        for (name, accent) in SWATCHES {
            let light = theme(ThemeChoice::Light, accent).palette().background;
            let dark = theme(ThemeChoice::Dark, accent).palette().background;
            // One mix, two directions: the same accent meeting the light ramp
            // sinks it, meeting the dark ramp lifts it.
            assert!(
                total(light) < total(Palette::LIGHT.background),
                "the light ramp must sit towards its accent: {name}"
            );
            assert!(
                total(dark) > total(Palette::DARK.background),
                "the dark ramp must sit towards its accent: {name}"
            );
            // A few percent and no more: the window keeps its ramp.
            for (before, after) in [
                (Palette::LIGHT.background.r, light.r),
                (Palette::LIGHT.background.g, light.g),
                (Palette::LIGHT.background.b, light.b),
                (Palette::DARK.background.r, dark.r),
                (Palette::DARK.background.g, dark.g),
                (Palette::DARK.background.b, dark.b),
            ] {
                assert!(
                    (after - before).abs() <= 0.05,
                    "the tint must stay subtle: {name}"
                );
            }
        }
    }

    #[test]
    fn the_tint_leaves_every_colour_but_the_background_alone() {
        let red = color!(0xe62d42);
        let light = theme(ThemeChoice::Light, red).palette();
        assert_eq!(light.text, Palette::LIGHT.text);
        assert_eq!(light.success, Palette::LIGHT.success);
        assert_eq!(light.primary, red);
        let dark = theme(ThemeChoice::Dark, red).palette();
        assert_eq!(dark.text, Palette::DARK.text);
        assert_eq!(dark.danger, Palette::DARK.danger);
        assert_eq!(dark.primary, red);
    }

    #[test]
    fn button_labels_over_the_accent_follow_the_theme_and_stay_legible() {
        for (name, accent) in SWATCHES {
            let light = theme(ThemeChoice::Light, accent).extended_palette().primary;
            let dark = theme(ThemeChoice::Dark, accent).extended_palette().primary;
            // The label is the theme's own ink: dark text on the light ramp,
            // light text on the dark ramp, whichever ramp asks for it.
            assert_eq!(light.base.text, Color::BLACK, "light label: {name}");
            assert_eq!(dark.base.text, Color::WHITE, "dark label: {name}");
            // And on every accent that ink still clears the floor. (An
            // accent lighter than 3.0 against black, or the reverse, would
            // flip the label the other way; no swatch does.)
            assert!(
                contrast(light.base.text, light.base.color) >= 3.0,
                "light base: {name}"
            );
            assert!(
                contrast(dark.base.text, dark.base.color) >= 3.0,
                "dark base: {name}"
            );
            // Hover and weak variants wear the same label, so a press
            // never changes the ink under it.
            assert_eq!(light.strong.text, light.base.text, "light hover: {name}");
            assert_eq!(dark.strong.text, dark.base.text, "dark hover: {name}");
        }
        // The red the user reported black-on: iced's own readable() ties on
        // it (4.6 black vs 4.5 white) and hands the win to the tiebreak; ours
        // answers from the theme instead.
        let red = color!(0xe62d42);
        assert_eq!(
            theme(ThemeChoice::Dark, red)
                .extended_palette()
                .primary
                .base
                .text,
            Color::WHITE
        );
        assert_eq!(
            theme(ThemeChoice::Light, red)
                .extended_palette()
                .primary
                .base
                .text,
            Color::BLACK
        );
    }

    #[test]
    fn the_nine_swatches_are_the_colours_gnome_names() {
        assert_eq!(SWATCHES.len(), 9);
        for (name, colour) in SWATCHES {
            assert_eq!(gnome_name(name), Some(colour));
        }
    }

    #[test]
    fn gnome_names_its_accent_since_47() {
        assert_eq!(gnome_color("'blue'"), Some(color!(0x3584e4)));
        assert_eq!(gnome_color("'slate'"), Some(color!(0x6f8396)));
        // Ubuntu and friends patch the key to hold a real colour instead.
        assert_eq!(gnome_color("'#1a5fb4'"), Some(color!(0x1a5fb4)));
        assert_eq!(
            gnome_color("'rgb(26, 95, 180)'"),
            Some(Color::from_rgb8(26, 95, 180))
        );
        // An older GNOME has no such key, and a name this build does not know
        // is answered the same way: no accent, so the default one.
        assert_eq!(gnome_color(""), None);
        assert_eq!(gnome_color("nothing"), None);
        assert_eq!(gnome_color("'fuchsia'"), None);
    }

    #[test]
    fn windows_prints_its_accent_backwards() {
        assert_eq!(
            windows_color(
                "\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\DWM\n    AccentColor    REG_DWORD    0xff3daee9\n\n"
            ),
            Some(Color::from_rgb8(0xe9, 0xae, 0x3d))
        );
        assert_eq!(windows_color("0xff3daee9"), Some(color!(0xe9ae3d)));
        assert_eq!(windows_color("0x0"), Some(Color::BLACK));
        assert_eq!(windows_color("nothing"), None);
    }

    #[test]
    fn a_dark_plasma_scheme_is_one_whose_name_ends_in_dark() {
        assert!(kde_is_dark("BreezeDark"));
        assert!(kde_is_dark("BreathDark"));
        assert!(!kde_is_dark("Breeze"));
        assert!(!kde_is_dark("BreezeLight"));
    }

    #[test]
    fn gnome_says_what_it_prefers() {
        assert!(gnome_is_dark("'prefer-dark'"));
        assert!(!gnome_is_dark("'default'"));
        assert!(!gnome_is_dark("'prefer-light'"));
    }

    #[test]
    fn windows_means_it_when_light_theme_is_zero() {
        assert!(windows_is_dark(
            "    AppsUseLightTheme    REG_DWORD    0x0\n"
        ));
        assert!(!windows_is_dark(
            "    AppsUseLightTheme    REG_DWORD    0x1\n"
        ));
        // No key at all is not a dark desktop.
        assert!(!windows_is_dark(
            "ERROR: The system was unable to find the specified registry key."
        ));
    }

    /// What this desktop publishes, so a wrong-looking window can be checked
    /// without a screenshot: `cargo test -p wamt-gui -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn what_this_desktop_publishes() {
        let hex = |color: Color| {
            let byte = |value: f32| (value * 255.0).round() as u8;
            format!(
                "#{:02x}{:02x}{:02x}",
                byte(color.r),
                byte(color.g),
                byte(color.b)
            )
        };
        println!("os:           {}", std::env::consts::OS);
        println!("dark:         {}", desktop().dark);
        println!("kde scheme:   {:?}", kde_scheme());
        println!("kde accent:   {:?}", kde_accent().map(hex));
        println!("gnome scheme: {:?}", gnome_scheme());
        println!("gnome accent: {:?}", gnome_accent().map(hex));
        println!("used accent:  {}", hex(accent()));
    }
}
