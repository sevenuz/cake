//! Output mode: human text or one JSON document on stdout (`--json`).

use std::sync::atomic::{AtomicBool, Ordering};

static JSON: AtomicBool = AtomicBool::new(false);

pub fn set_json(json: bool) {
    JSON.store(json, Ordering::Relaxed);
}

pub fn json() -> bool {
    JSON.load(Ordering::Relaxed)
}

/// println! that stays silent in `--json` mode
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {
        if !$crate::out::json() {
            println!($($arg)*);
        }
    };
}

static DEBUG: AtomicBool = AtomicBool::new(false);

/// `-d`: debug lines go to stderr
pub fn set_debug(on: bool) {
    DEBUG.store(on, Ordering::Relaxed);
}

pub fn debug_on() -> bool {
    DEBUG.load(Ordering::Relaxed)
}

/// one debug line on stderr, only with `-d`
pub fn debug(line: &str) {
    if debug_on() {
        use ratatui::crossterm::style::Stylize;
        use std::io::IsTerminal;
        if std::io::stderr().is_terminal() {
            eprintln!("{}", line.yellow());
        } else {
            eprintln!("{}", line);
        }
    }
}
