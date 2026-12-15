//! The window should look like the rest of the desktop, and it does not:
//! cosmic-text (what iced draws text with) hard-codes its sans-serif to
//! "Open Sans" instead of asking the system. So we ask, and hand iced the
//! family the desktop actually uses.

use std::process::Command;

use iced::Font;

/// Run a helper program and take its trimmed output. `None` when the program
/// is not installed, failed, or printed nothing. The accent and the light or
/// dark ask the same way (`style`).
pub(crate) fn ask(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The family name, without the size and flags the desktop settings keep after
/// it: KDE stores "Roboto,10,-1,5,400,...", GNOME stores "Roboto  10".
fn family_only(spec: &str) -> String {
    spec.split(',')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .filter(|word| !word.chars().all(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The font the desktop is configured with, if one of the settings programs is
/// around to tell us.
fn desktop_font() -> Option<String> {
    let spec = ask(
        "kreadconfig6",
        &[
            "--file",
            "kdeglobals",
            "--group",
            "General",
            "--key",
            "font",
        ],
    )
    .or_else(|| {
        ask(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "font-name"],
        )
    })?;

    let family = family_only(spec.trim_matches('\''));
    (!family.is_empty()).then_some(family)
}

/// What a family name really resolves to on this machine. `sans-serif` is
/// fontconfig's own default, which is the best answer when the desktop has no
/// setting of its own.
fn resolve(family: &str) -> Option<String> {
    ask("fc-match", &["-f", "%{family[0]}", family])
}

/// The font to draw the whole window with, or `None` to keep iced's choice.
///
/// `WAMT_FONT` wins over everything, so a font can be tried without
/// recompiling.
pub fn system_font() -> Option<Font> {
    let wanted = std::env::var("WAMT_FONT")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .or_else(desktop_font)
        .unwrap_or_else(|| "sans-serif".to_string());

    let family = match resolve(&wanted) {
        Some(family) => family,
        // No fontconfig (macOS, Windows): use the name as the desktop wrote it.
        None if wanted != "sans-serif" => wanted,
        None => return None,
    };

    // iced needs a name that lives as long as the program, and this runs once.
    Some(Font::with_name(Box::leak(family.into_boxed_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_flags_are_cut_off_the_desktop_spec() {
        assert_eq!(family_only("Roboto,10,-1,5,400,0,0"), "Roboto");
        assert_eq!(family_only("Roboto  10"), "Roboto");
        assert_eq!(family_only("Noto Sans 11"), "Noto Sans");
        assert_eq!(family_only("Cantarell"), "Cantarell");
        assert_eq!(family_only(""), "");
    }
}
