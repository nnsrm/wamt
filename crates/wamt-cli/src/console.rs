//! Terminal colours for the CLI. Your original debug.rs, kept.
//! (The GUI does not use this: colours in iced are not escape codes.)

const RED: &str = "\x1b[1;31m";
const GREEN: &str = "\x1b[1;32m";
const YELLOW: &str = "\x1b[1;33m";
const RESET: &str = "\x1b[0m";

pub fn ok(message: &str) {
    println!("{GREEN} OK {RESET} {message}");
}

pub fn note(message: &str) {
    println!("{YELLOW}note {RESET} {message}");
}

pub fn err(message: &str) {
    eprintln!("{RED} ERR {RESET} {message}");
}
