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
    let _ = FIELDS.set(crate::util::split_list(keys));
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

/// prints an error from `run`: json on stdout with `--json`, else text on stderr
pub fn print_error(e: &(dyn std::error::Error + 'static)) {
    if json() {
        let json = serde_json::json!({
            "v": 1,
            "error": { "code": crate::error::code(e), "message": e.to_string() },
        });
        println!("{}", json);
    } else {
        use ratatui::crossterm::style::Stylize;
        eprintln!("That wasn't working o.0 \n {}", e.to_string().red().italic());
    }
}

/// fields of ls/ready --json without -l
const BRIEF: &[&str] = &[
    "id", "title", "status", "tags", "parent", "children", "blocked_by", "blocks", "ready", "score", "due",
    "deadline", "priority", "estimate", "running", "by", "assignee", "owner",
];

/// prints the JSON document of `report`; items come from `store` (sync
/// reports none and loads no store)
pub fn report(report: crate::commands::Report, store: Option<&crate::store::Store>) {
    use crate::commands::Report;
    let item = |id: &String| store.and_then(|s| s.item_json(id));
    let mut json = match report {
        Report::None => serde_json::json!({ "v": 1 }),
        Report::Items(ids) => serde_json::json!({ "v": 1, "items": ids.iter().filter_map(item).collect::<Vec<_>>() }),
        Report::ItemWith(id, extra) => {
            let mut i = item(&id).unwrap_or_default();
            if let Some(m) = i.as_object_mut() {
                m.extend(extra);
            }
            serde_json::json!({ "v": 1, "items": [i] })
        }
        // ls and ready: what an agent needs to choose, -l or show for the rest
        Report::Brief(ids) => serde_json::json!({
            "v": 1,
            "items": ids
                .iter()
                .filter_map(item)
                .map(|mut i| {
                    i.as_object_mut().unwrap().retain(|k, _| BRIEF.contains(&k.as_str()));
                    i
                })
                .collect::<Vec<_>>(),
        }),
        Report::Removed(ids) => serde_json::json!({ "v": 1, "removed": ids }),
        Report::Value(serde_json::Value::Object(mut m)) => {
            m.insert("v".into(), 1.into());
            serde_json::Value::Object(m)
        }
        Report::Value(v) => serde_json::json!({ "v": 1, "value": v }),
    };
    trim_items(&mut json);
    println!("{}", json);
}
