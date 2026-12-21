//! what the dashboard and the form share: this binary for the `cake`
//! calls they start, the terminal handed over to one, styles, text cuts,
//! durations and one store's input for the views.

pub mod fields;

use crate::log::Line as LogLine;
use crate::store::Store;
use crate::{style, theme};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, BorderType, Padding};
use ratatui::DefaultTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;

/// this binary; after a rebuild while the dashboard or the form runs,
/// Linux names the old one `… (deleted)`, then the new file at that path
/// (or cake on PATH)
pub fn exe() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    if exe.is_file() {
        return exe;
    }
    let path = exe.to_string_lossy();
    let replaced = PathBuf::from(path.strip_suffix(" (deleted)").unwrap_or(&path));
    if replaced.is_file() {
        replaced
    } else {
        "cake".into()
    }
}

/// runs `cake --store <root> <args>` on the real terminal, then takes the
/// terminal back; when it failed, only after a key, so its error stays
/// readable (not after a discarded edit: that took a key already). An
/// error when it could not start.
pub fn suspend(term: &mut DefaultTerminal, root: &Path, args: &[&str]) -> std::io::Result<()> {
    ratatui::restore();
    let status = Command::new(exe()).arg("--store").arg(root).args(args).status();
    if status.as_ref().is_ok_and(|s| !s.success() && s.code() != Some(crate::commands::EDIT_DISCARDED)) {
        any_key();
    }
    *term = ratatui::init();
    status.map(|_| ())
}

/// "press any key to return to cake", then waits for one
fn any_key() {
    eprintln!("\npress any key to return to cake");
    key();
}

/// waits for one key press; None without a terminal that has a raw mode
pub fn key() -> Option<ratatui::crossterm::event::KeyCode> {
    use ratatui::crossterm::event::{self, Event, KeyEventKind};
    ratatui::crossterm::terminal::enable_raw_mode().ok()?;
    let mut code = None;
    while let Ok(e) = event::read() {
        if let Event::Key(k) = e {
            if k.kind == KeyEventKind::Press {
                code = Some(k.code);
                break;
            }
        }
    }
    let _ = ratatui::crossterm::terminal::disable_raw_mode();
    code
}

pub fn dim() -> Style {
    Style::default().fg(theme::t().dim)
}

pub fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

/// a rounded dim box with `title`, one column of padding
pub fn boxed(title: String) -> Block<'static> {
    Block::bordered().border_type(BorderType::Rounded).border_style(dim()).padding(Padding::horizontal(1)).title(title)
}

/// `s` in at most `w` columns, cut with an ellipsis
pub fn cut(s: &str, w: usize) -> String {
    if s.chars().count() <= w {
        return s.to_string();
    }
    let g = style::g();
    let keep = w.saturating_sub(g.ellipsis.chars().count());
    format!("{}{}", s.chars().take(keep).collect::<String>(), g.ellipsis)
}

/// `s` in exactly `w` columns: padded, or cut with an ellipsis
pub fn pad(s: &str, w: usize) -> String {
    format!("{:<w$}", cut(s, w), w = w)
}

/// seconds as hours and minutes, "5:20"
pub fn hm(s: i64) -> String {
    format!("{}:{:02}", s / 3600, s / 60 % 60)
}

/// the middle value (the upper one of an even count), None when empty
pub fn median(mut v: Vec<i64>) -> Option<i64> {
    v.sort();
    v.get(v.len() / 2).copied()
}

/// how a directory tree looks on disk: entries and the newest change
pub type Stamp = (usize, std::time::SystemTime);

/// the [`Stamp`] of `dir`: a few stats instead of reading a store, so
/// moving the cursor stays fast and an unchanged store is not read again
pub fn disk_stamp(dir: &Path) -> Stamp {
    let mut stamp = (0, std::time::UNIX_EPOCH);
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        if let Ok(m) = std::fs::metadata(&d).and_then(|m| m.modified()) {
            stamp.1 = stamp.1.max(m);
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            stamp.0 += 1;
            match e.metadata() {
                Ok(m) if m.is_dir() => dirs.push(e.path()),
                Ok(m) => stamp.1 = stamp.1.max(m.modified().unwrap_or(std::time::UNIX_EPOCH)),
                Err(_) => (),
            }
        }
    }
    stamp
}

/// one store's input to the gantt and stats views
pub struct Src<'a> {
    pub name: &'a str,
    pub store: &'a Store,
    pub log: &'a [LogLine],
    /// you in this store: the git name may differ per store
    pub user: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_fits_pad_fills() {
        style::init("unicode");
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(cut("ab", 4), "ab");
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(pad("abcdef", 4), "abc…");
        assert_eq!(hm(5 * 3600 + 20 * 60), "5:20");
        assert_eq!(median(vec![5, 1, 3]), Some(3));
        assert_eq!(median(vec![]), None);
    }
}
