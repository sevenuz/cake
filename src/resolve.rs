//! `cake sync` asks about what it cannot merge: text both sides changed,
//! one place at a time, and two items that share an id. Every answer is
//! written at once, so after a quit the next `cake sync` asks for the rest.

use crate::config::Config;
use crate::item::Item;
use crate::{git, history, style, theme, util};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal;
use ratatui::style::{Modifier, Style};
use std::error::Error;
use std::io::Write;
use std::path::Path;

pub enum Outcome {
    /// no markers left: the merge can be committed
    Solved,
    /// your item has a new id, the merge was undone: sync again
    Renamed,
    Later,
}

/// one place both sides changed
#[derive(Debug, PartialEq)]
struct Place {
    before: String,
    yours: String,
    theirs: String,
    after: String,
}

/// the first conflict of a file with git's markers
fn first_place(text: &str) -> Option<Place> {
    let (mut p, mut part) = (Place { before: String::new(), yours: String::new(), theirs: String::new(), after: String::new() }, 0);
    for l in text.split_inclusive('\n') {
        let line = l.trim_end_matches(['\n', '\r']);
        match part {
            0 if line.starts_with("<<<<<<< ") => part = 1,
            // the common base, with merge.conflictStyle diff3
            1 if line.starts_with("||||||| ") => part = 2,
            1 | 2 if line == "=======" => part = 3,
            3 if line.starts_with(">>>>>>> ") => part = 4,
            0 => p.before += l,
            1 => p.yours += l,
            2 => (),
            3 => p.theirs += l,
            _ => p.after += l,
        }
    }
    (part == 4).then_some(p)
}

fn places(text: &str) -> usize {
    let (mut n, mut rest) = (0, text.to_string());
    while let Some(p) = first_place(&rest) {
        n += 1;
        rest = p.after;
    }
    n
}

/// asks for everything that is open in the stopped merge of `root`
pub fn ask(config: &Config, root: &Path) -> Result<Outcome, Box<dyn Error>> {
    let files = git::conflicted_files(root)?;
    let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap_or_default();
    // first: a new id undoes the merge
    for f in &files {
        if places(&read(f)) > 0 {
            if let Some((yours, theirs)) = same_id(root, f)? {
                return new_id(root, f, &yours, &theirs);
            }
        }
    }
    let total: usize = files.iter().map(|f| places(&read(f))).sum();
    let mut n = 0;
    for f in &files {
        while let Some(p) = first_place(&read(f)) {
            n += 1;
            show(root, f, &p, &format!("{} of {}", n, total))?;
            let Some(text) = answer(config, &p)? else {
                return Ok(Outcome::Later);
            };
            std::fs::write(root.join(f), p.before + &text + &p.after)?;
        }
    }
    Ok(Outcome::Solved)
}

/// the two items of one id, created on both sides
fn same_id(root: &Path, file: &str) -> Result<Option<(Item, Item)>, Box<dyn Error>> {
    let id = id_of(file);
    let side = |stage: &str| git::blob(root, stage, file).and_then(|s| Item::from_markdown(&s, id, 0).ok());
    Ok(match (git::blob(root, "1", file), side("2"), side("3")) {
        (None, Some(a), Some(b)) if a.timestamp() != b.timestamp() => Some((a, b)),
        _ => None,
    })
}

fn new_id(root: &Path, file: &str, yours: &Item, theirs: &Item) -> Result<Outcome, Box<dyn Error>> {
    let id = id_of(file);
    println!("\n{}\n", bold(&format!("Two new items have the id {}", id)));
    for (side, item, range) in [("yours ", yours, YOURS), ("theirs", theirs, THEIRS)] {
        println!("{}  {}  {}", bold(side), item.title(), dim(&changed(root, file, range)));
    }
    print!("\nNew id for yours (empty: decide later): ");
    std::io::stdout().flush()?;
    let mut new = String::new();
    std::io::stdin().read_line(&mut new)?;
    let new = new.trim();
    if new.is_empty() {
        return Ok(Outcome::Later);
    }
    // renamed before the merge, children, links and blockers follow
    git::sync_abort(root)?;
    let done = std::process::Command::new(crate::tui::exe()).arg("--store").arg(root).args(["rename", id, new]).status()?;
    if !done.success() {
        println!("{} keeps its id.", id);
    }
    Ok(Outcome::Renamed)
}

const YOURS: &str = "MERGE_HEAD..HEAD";
const THEIRS: &str = "HEAD..MERGE_HEAD";

fn id_of(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".md").unwrap_or(name)
}

/// `anna, 2026-12-18 17:12`: who changed the file last in `range`
fn changed(root: &Path, file: &str, range: &str) -> String {
    // the item may lie elsewhere on that side
    let name = file.rsplit('/').next().unwrap_or(file);
    let path = if file.starts_with("items/") { format!(":(glob)items/**/{}", name) } else { file.to_string() };
    let out = git::git(root, &["log", "-1", "--no-merges", "--format=%an%x1f%ct%x1f%s", range, "--", &path]).unwrap_or_default();
    let mut parts = out.splitn(3, '\x1f');
    let (Some(who), Some(time), Some(subject)) = (parts.next(), parts.next().and_then(|t| t.parse().ok()), parts.next()) else {
        return String::new();
    };
    let agent = history::agent_tag(subject).map_or(String::new(), |a| format!("/{}", a));
    format!("{}{}, {}", who, agent, util::format_timestamp(time)[..16].replace('T', " "))
}

fn bold(s: &str) -> String {
    theme::paint(s, Style::default().add_modifier(Modifier::BOLD))
}

fn dim(s: &str) -> String {
    theme::fg(s, theme::t().dim)
}

fn show(root: &Path, file: &str, p: &Place, count: &str) -> Result<(), Box<dyn Error>> {
    let title = Item::from_markdown(&std::fs::read_to_string(root.join(file))?, id_of(file), 0)
        .map_or(file.to_string(), |i| format!("{}{}{}", i.id(), style::g().sep, clean_title(&i, p)));
    println!("\n{}  {}\n", bold(&title), dim(count));
    let (start, end) = common(&p.yours, &p.theirs);
    for (side, text, range) in [("yours", &p.yours, YOURS), ("theirs", &p.theirs, THEIRS)] {
        println!("{:<8}{}", side, dim(&changed(root, file, range)));
        if text.trim().is_empty() {
            println!("  {}", dim("(removed)"));
        } else {
            print!("{}", marked(text, start, end));
        }
    }
    Ok(())
}

/// the title, yours when it is the conflict itself
fn clean_title(item: &Item, p: &Place) -> String {
    let title = item.title();
    if title.starts_with("<<<<<<<") {
        return p.yours.lines().next().unwrap_or_default().trim_start_matches('#').trim().to_string();
    }
    title.to_string()
}

/// bytes both texts start and end with, whole words only
fn common(a: &str, b: &str) -> (usize, usize) {
    fn words(s: &str) -> Vec<&str> {
        s.split_inclusive(char::is_whitespace).collect()
    }
    let (a, b) = (words(a), words(b));
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let len = |w: &[&str]| w.iter().map(|s| s.len()).sum();
    (len(&a[..start]), len(&a[a.len() - end..]))
}

/// the text indented, what differs from the other side in color
fn marked(text: &str, start: usize, end: usize) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for l in text.split_inclusive('\n') {
        let line = l.trim_end_matches(['\n', '\r']);
        let cut = |pos: usize| pos.saturating_sub(at).min(line.len());
        let (from, to) = (cut(start), cut(text.len() - end).max(cut(start)));
        let mid = &line[from..to];
        let mid = if mid.is_empty() { String::new() } else { theme::fg(mid, theme::t().question) };
        out += &format!("  {}{}{}\n", &line[..from], mid, &line[to..]);
        at += l.len();
    }
    out
}

/// the text for the place, None: decide later
fn answer(config: &Config, p: &Place) -> Result<Option<String>, Box<dyn Error>> {
    let both = format!("{}{}{}", p.yours, if p.yours.is_empty() || p.yours.ends_with('\n') { "" } else { "\n" }, p.theirs);
    loop {
        print!("\n[y]ours  [t]heirs  [b]oth  [e]dit  [q]uit, decide later ");
        std::io::stdout().flush()?;
        let key = key()?;
        println!("{}", key.unwrap_or('q'));
        return Ok(match key {
            Some('y') => Some(p.yours.clone()),
            Some('t') => Some(p.theirs.clone()),
            Some('b') => Some(both),
            Some('e') => {
                let mut text = util::input_from_external_editor(&config.editor, "editable.md", Some(&both))?;
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                Some(text)
            }
            Some('q') | None => None,
            _ => continue,
        });
    }
}

/// one key without enter; esc and ctrl-c: None
fn key() -> Result<Option<char>, Box<dyn Error>> {
    terminal::enable_raw_mode()?;
    let key = loop {
        match event::read() {
            Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break Ok(None),
                KeyCode::Esc => break Ok(None),
                KeyCode::Char(c) => break Ok(Some(c)),
                _ => (),
            },
            Ok(_) => (),
            Err(e) => break Err(e),
        }
    };
    terminal::disable_raw_mode()?;
    Ok(key?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_one_after_the_other() {
        let text = "# t\n<<<<<<< yours\na\n=======\nb\n>>>>>>> theirs\nmid\n<<<<<<< HEAD\n||||||| base\nold\n=======\nc\nd\n>>>>>>> x\nend\n";
        assert_eq!(places(text), 2);
        let p = first_place(text).unwrap();
        assert_eq!((p.before.as_str(), p.yours.as_str(), p.theirs.as_str()), ("# t\n", "a\n", "b\n"));
        let p = first_place(&p.after).unwrap();
        assert_eq!((p.before.as_str(), p.yours.as_str(), p.theirs.as_str(), p.after.as_str()), ("mid\n", "", "c\nd\n", "end\n"));
        assert_eq!(first_place("Title\n=======\n<<<<<<< yours\nno end\n"), None);
    }

    #[test]
    fn only_the_differing_words_are_marked() {
        let (a, b) = ("Done when: all tests pass.\n", "Done when: some tests pass.\n");
        let (start, end) = common(a, b);
        assert_eq!((&a[start..a.len() - end], &b[start..b.len() - end]), ("all ", "some "));
        assert_eq!(common("a b\n", "a b c\n"), (2, 0));
        assert_eq!(common("", "x\n"), (0, 0));
        // without a terminal: the plain text, also over several lines
        assert_eq!(marked("eins zwei\ndrei ä\n", 5, 3), "  eins zwei\n  drei ä\n");
    }
}
