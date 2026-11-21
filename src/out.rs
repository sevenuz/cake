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

static FIELDS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// `--fields a,b`: only these keys per item in the JSON (id always)
pub fn set_fields(keys: &str) {
    let _ = FIELDS.set(keys.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect());
}

/// drops the keys `--fields` does not name from every item of `doc`
pub fn trim_items(doc: &mut serde_json::Value) {
    let Some(keys) = FIELDS.get() else { return };
    if let Some(items) = doc.get_mut("items").and_then(|i| i.as_array_mut()) {
        for item in items.iter_mut().filter_map(|i| i.as_object_mut()) {
            item.retain(|k, _| k == "id" || keys.iter().any(|f| f == k));
        }
    }
}
