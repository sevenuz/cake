//! Three-way merge of one item for `cake sync`: the header field by field,
//! new `## Log` entries of both sides, the text above the log by lines.

use super::{Interval, Item, Status, LOG_HEADING};
use crate::error::ParseError;
use crate::util;
use serde_yaml_ng::{Mapping, Number, Value};

/// merges the lines of (base, ours, theirs); true if markers are left
pub type TextMerge<'a> = &'a dyn Fn(&str, &str, &str) -> Result<(String, bool), Box<dyn std::error::Error>>;

pub struct Merged {
    pub text: String,
    /// markers are left in the text
    pub conflict: bool,
    /// values of the other side that were not kept, for the user
    pub notes: Vec<String>,
}

/// `id`: the file name, for files without an id. Files cake cannot read as
/// items, and two items that only share their id, are merged as plain text.
pub fn merge(id: &str, base: &str, ours: &str, theirs: &str, text: TextMerge) -> Result<Merged, Box<dyn std::error::Error>> {
    let plain = || text(base, ours, theirs).map(|(text, conflict)| Merged { text, conflict, notes: vec![] });
    let (Ok(o), Ok(t)) = (parse(id, ours), parse(id, theirs)) else {
        return plain();
    };
    let b = if base.is_empty() {
        if o.timestamp != t.timestamp {
            return plain();
        }
        Item::new(o.id.clone(), vec![], None, vec![])
    } else {
        match parse(id, base) {
            Ok(b) => b,
            Err(_) => return plain(),
        }
    };
    let mut notes = vec![];
    let mut item = header(&b, &o, &t, &mut notes);
    let (content, conflict) = body(&b.content, &o.content, &t.content, text)?;
    item.content = content;
    Ok(Merged { text: item.to_markdown(), conflict, notes })
}

fn parse(id: &str, s: &str) -> Result<Item, ParseError> {
    if !s.starts_with("---\n") && !s.starts_with("---\r\n") {
        return Err(super::err("no header".into()));
    }
    Item::from_markdown(s, id, 0)
}

/// the side that changed; ours when both did, then true unless they agree
fn pick<T: PartialEq + Clone>(base: &T, ours: &T, theirs: &T) -> (T, bool) {
    if ours == base {
        (theirs.clone(), false)
    } else {
        (ours.clone(), theirs != base && theirs != ours)
    }
}

/// adds and removes of both sides, our order first
fn union<T: PartialEq + Clone>(base: &[T], ours: &[T], theirs: &[T]) -> Vec<T> {
    let mut all: Vec<T> = ours.iter().filter(|x| theirs.contains(x) || !base.contains(x)).cloned().collect();
    for x in theirs {
        if !base.contains(x) && !all.contains(x) {
            all.push(x.clone());
        }
    }
    all
}

fn header(b: &Item, o: &Item, t: &Item, notes: &mut Vec<String>) -> Item {
    let mut note = |key: &str, kept: Option<String>, lost: Option<String>| {
        let show = |v: Option<String>| v.unwrap_or_else(|| "none".into());
        notes.push(format!("{}: both changed {}, kept {}, not {}", o.id, key, show(kept), show(lost)));
    };
    macro_rules! field {
        ($f:ident, $key:expr, $show:expr) => {{
            let (v, both) = pick(&b.$f, &o.$f, &t.$f);
            if both {
                note($key, o.$f.as_ref().map($show), t.$f.as_ref().map($show));
            }
            v
        }};
    }
    let mut m = o.clone();
    m.id = pick(&b.id, &o.id, &t.id).0;
    m.by = pick(&b.by, &o.by, &t.by).0;
    m.assignee = field!(assignee, "assignee", |s| s.to_string());
    m.owner = field!(owner, "owner", |s| s.to_string());
    m.parent = field!(parent, "parent", |s| s.to_string());
    m.due = field!(due, "due", |s| s.to_string());
    m.deadline = field!(deadline, "deadline", |s| s.to_string());
    m.priority = field!(priority, "prio", |p| p.to_string());
    m.estimate = field!(estimate, "estimate", |e| util::timestamp_to_hms(*e));
    m.tags = union(&b.tags, &o.tags, &t.tags);
    m.blocked_by = union(&b.blocked_by, &o.blocked_by, &t.blocked_by);
    m.commits = union(&b.commits, &o.commits, &t.commits);
    m.sessions = union(&b.sessions, &o.sessions, &t.sessions);

    let theirs_wins = if o.status == b.status {
        t.status != b.status || o.closed == b.closed
    } else if t.status == b.status {
        false
    } else {
        // closed over open, the later close, else the one further along
        let wins = (rank(t.status), t.closed) > (rank(o.status), o.closed);
        if o.status != t.status {
            let name = |s: Option<Status>| Some(s.map_or("note", |s| s.as_str()).to_string());
            let (kept, lost) = if wins { (t, o) } else { (o, t) };
            note("status", name(kept.status), name(lost.status));
        }
        wins
    };
    if theirs_wins {
        (m.status, m.closed) = (t.status, t.closed);
    }

    let (time, dropped) = times(&b.timetrack, &o.timetrack, &t.timetrack);
    m.timetrack = time;
    for i in dropped {
        note("time", Some(format!("the first running timer of {}", i.who)), Some(format!("the one since {}", util::format_timestamp(i.start))));
    }
    if !matches!(m.status, Some(Status::Task | Status::Doing)) {
        for i in m.timetrack.iter_mut().filter(|i| i.end.is_none()) {
            i.end = Some(m.closed.unwrap_or_else(util::timestamp).max(i.start));
        }
    }

    m.extra = Mapping::new();
    for key in o.extra.keys().chain(t.extra.keys().filter(|k| !o.extra.contains_key(*k))) {
        let (bv, ov, tv) = (b.extra.get(key), o.extra.get(key), t.extra.get(key));
        let (v, both) = match (bv, ov, tv) {
            _ if ov == tv || ov == bv || tv == bv => pick(&bv, &ov, &tv),
            (Some(Value::Number(_)) | None, Some(Value::Number(x)), Some(Value::Number(y))) => {
                m.extra.insert(key.clone(), Value::Number(sum(bv, x, y)));
                continue;
            }
            (Some(Value::Sequence(_)) | None, Some(Value::Sequence(x)), Some(Value::Sequence(y))) => {
                let base = bv.and_then(|v| v.as_sequence()).map_or(&[][..], |v| v);
                m.extra.insert(key.clone(), Value::Sequence(union(base, x, y)));
                continue;
            }
            _ => pick(&bv, &ov, &tv),
        };
        if both {
            let show = |v: Option<&Value>| v.map(|v| serde_yaml_ng::to_string(v).unwrap_or_default().trim().to_string());
            note(key.as_str().unwrap_or("a field"), show(ov), show(tv));
        }
        if let Some(v) = v {
            m.extra.insert(key.clone(), v.clone());
        }
    }
    m
}

fn rank(s: Option<Status>) -> u8 {
    match s {
        None => 0,
        Some(Status::Inbox) => 1,
        Some(Status::Task) => 2,
        Some(Status::Doing) => 3,
        Some(Status::Review) => 4,
        Some(Status::Done | Status::Dropped) => 5,
    }
}

/// the increases of both sides on top of the base
fn sum(base: Option<&Value>, ours: &Number, theirs: &Number) -> Number {
    let base = match base {
        Some(Value::Number(n)) => n.clone(),
        _ => 0.into(),
    };
    if let (Some(b), Some(o), Some(t)) = (base.as_i64(), ours.as_i64(), theirs.as_i64()) {
        return o.saturating_add(t).saturating_sub(b).into();
    }
    let f = |n: &Number| n.as_f64().unwrap_or(0.0);
    (f(ours) + f(theirs) - f(&base)).into()
}

/// intervals of both sides, per participant by start, stopped ones win over
/// running ones; a running one is their last, as the parser expects. Who
/// started a timer on both sides keeps the earlier; the other ones are
/// returned.
fn times(base: &[Interval], ours: &[Interval], theirs: &[Interval]) -> (Vec<Interval>, Vec<Interval>) {
    let find = |v: &[Interval], i: &Interval| v.iter().find(|x| x.who == i.who && x.start == i.start).cloned();
    let mut all: Vec<Interval> = vec![];
    for i in ours.iter().chain(theirs) {
        if find(&all, i).is_some() {
            continue;
        }
        match (find(base, i), find(ours, i), find(theirs, i)) {
            (b, Some(o), Some(t)) => {
                let end = if o.end.is_none() || b.is_some_and(|b| b.end == o.end) { t.end } else { o.end };
                all.push(Interval { end, ..i.clone() });
            }
            (None, _, _) => all.push(i.clone()),
            // removed on one side
            (Some(_), _, _) => (),
        }
    }
    all.sort_by_key(|i| (i.end.is_none(), i.start));
    let mut running: Vec<String> = vec![];
    all.into_iter().partition(|i| {
        let second = i.end.is_none() && running.contains(&i.who);
        if i.end.is_none() {
            running.push(i.who.clone());
        }
        !second
    })
}

fn body(base: &str, ours: &str, theirs: &str, text: TextMerge) -> Result<(String, bool), Box<dyn std::error::Error>> {
    let lines = |b: &str, o: &str, t: &str| {
        if o == t || t == b {
            Ok((o.to_string(), false))
        } else if o == b {
            Ok((t.to_string(), false))
        } else {
            text(b, o, t)
        }
    };
    let (b, o, t) = (split_log(base), split_log(ours), split_log(theirs));
    let (Some(new_o), Some(new_t)) = (added(&b.1, &o.1), added(&b.1, &t.1)) else {
        return lines(base, ours, theirs);
    };
    if o.1.is_empty() && t.1.is_empty() {
        return lines(base, ours, theirs);
    }
    let mut new: Vec<&String> = new_o.iter().collect();
    new.extend(new_t.iter().filter(|e| !new_o.contains(e)));
    new.sort_by_key(|e| date(e));
    let (top, conflict) = lines(&b.0, &o.0, &t.0)?;
    let mut out = format!("{}\n\n{}\n", top.trim_end(), LOG_HEADING);
    for e in b.1.iter().chain(new) {
        out += e;
        out.push('\n');
    }
    Ok((out, conflict))
}

/// the text above the last `## Log` and its entries, each with the lines
/// that belong to it
fn split_log(s: &str) -> (String, Vec<String>) {
    let lines: Vec<&str> = s.lines().collect();
    let Some(at) = lines.iter().rposition(|l| l.trim_end() == LOG_HEADING) else {
        return (format!("{}\n", s.trim_end()), vec![]);
    };
    let mut entries: Vec<String> = vec![];
    for l in &lines[at + 1..] {
        match entries.last_mut() {
            Some(e) if !l.starts_with("- ") => {
                e.push('\n');
                e.push_str(l);
            }
            None if l.trim().is_empty() => (),
            _ => entries.push(l.to_string()),
        }
    }
    let entries = entries.iter().map(|e| e.trim_end().to_string()).collect();
    (format!("{}\n", lines[..at].join("\n").trim_end()), entries)
}

/// the entries after the ones of `base`, None if those were edited
fn added<'a>(base: &[String], side: &'a [String]) -> Option<&'a [String]> {
    side.starts_with(base).then(|| &side[base.len()..])
}

/// `2026-12-18` of `- 2026-12-18 done`; entries without a date sort first
fn date(entry: &str) -> Option<chrono::NaiveDate> {
    entry.get(2..12)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// no line merge needed: fails the test when called
    fn no_text(_: &str, _: &str, _: &str) -> Result<(String, bool), Box<dyn std::error::Error>> {
        panic!("text merge called")
    }

    fn item(header: &str, body: &str) -> String {
        format!("---\nid: x\ncreated: 2026-12-18T10:00:00+01:00\n{}---\n{}", header, body)
    }

    /// merges headers; the result parsed, and the notes
    fn headers(b: &str, o: &str, t: &str) -> (Item, Vec<String>) {
        let m = merge("x", &item(b, "# x\n"), &item(o, "# x\n"), &item(t, "# x\n"), &no_text).unwrap();
        assert!(!m.conflict);
        (Item::from_markdown(&m.text, "x", 0).unwrap(), m.notes)
    }

    fn bodies(b: &str, o: &str, t: &str) -> String {
        merge("x", &item("", b), &item("", o), &item("", t), &no_text).unwrap().text.split_once("\n---\n").unwrap().1.to_string()
    }

    #[test]
    fn lists_take_adds_and_removes_of_both() {
        let (m, notes) = headers("tags: [a, b]\n", "tags: [a, b, c]\n", "tags: [b, d]\n");
        assert_eq!(m.tags, ["b", "c", "d"]);
        assert!(notes.is_empty());
    }

    #[test]
    fn single_values_take_the_changed_side_and_ours_when_both_did() {
        let (m, notes) = headers("due: 2026-12-01\nprio: 1\n", "due: 2026-12-02\nprio: 1\n", "due: 2026-12-03\nprio: 4\nassignee: bo\n");
        assert_eq!((m.due.as_deref(), m.priority, m.assignee.as_deref()), (Some("2026-12-02"), Some(4), Some("bo")));
        assert_eq!(notes, ["x: both changed due, kept 2026-12-02, not 2026-12-03"]);
        // removed on one side
        assert_eq!(headers("due: 2026-12-01\n", "due: 2026-12-01\n", "").0.due, None);
    }

    #[test]
    fn status_closed_wins_then_the_one_further_along() {
        let done = "status: done\nclosed: 2026-12-18T12:00:00+01:00\n";
        let dropped = "status: dropped\nclosed: 2026-12-18T13:00:00+01:00\n";
        let status = |b, o, t| headers(b, o, t).0.status.unwrap();
        assert_eq!(status("status: task\n", "status: doing\n", done), Status::Done);
        assert_eq!(status("status: task\n", done, "status: doing\n"), Status::Done);
        assert_eq!(status("status: task\n", done, dropped), Status::Dropped);
        assert_eq!(status("status: inbox\n", "status: review\n", "status: task\n"), Status::Review);
        // reopened on one side
        let (m, notes) = headers(done, "status: task\n", done);
        assert_eq!((m.status, m.closed), (Some(Status::Task), None));
        assert!(notes.is_empty());
        let (m, _) = headers(done, done, "status: task\n");
        assert_eq!((m.status, m.closed), (Some(Status::Task), None));
    }

    #[test]
    fn time_keeps_both_and_one_running_timer_each() {
        let t = |v: &[&str]| format!("status: doing\ntime:\n  jul:\n{}", v.iter().map(|i| format!("    - {}\n", i)).collect::<String>());
        let (a, a_end) = ("2026-12-18T10:00:00+01:00/", "2026-12-18T10:00:00+01:00/2026-12-18T10:30:00+01:00");
        let b_end = "2026-12-18T11:00:00+01:00/2026-12-18T11:10:00+01:00";
        let b = "2026-12-18T11:00:00+01:00/";
        // stopped there, running here; another one added there
        let (m, _) = headers(&t(&[a]), &t(&[a]), &t(&[a_end, b_end]));
        assert_eq!(m.tracked_seconds(), 40 * 60);
        // a running one goes last, else the parser loses what follows
        let (m, notes) = headers("status: doing\n", &t(&[a]), &t(&[b_end]));
        assert_eq!(m.timetrack.len(), 2);
        assert!(m.is_started() && notes.is_empty());
        let (m, notes) = headers("status: doing\n", &t(&[b]), &t(&[a]));
        assert_eq!(m.timetrack.len(), 1);
        assert!(notes[0].contains("timer"), "{:?}", notes);
        // two people at once: both timers run on
        let bo = format!("status: doing\ntime:\n  bo:\n    - {}\n", b);
        let (m, notes) = headers("status: task\n", &t(&[a]), &bo);
        assert_eq!(m.running(), ["jul", "bo"]);
        assert!(notes.is_empty());
        // closed on the other side: the timer ends with it
        let (m, _) = headers("status: task\n", &t(&[a]), "status: done\nclosed: 2026-12-18T10:20:00+01:00\n");
        assert_eq!(m.tracked_seconds(), 20 * 60);
    }

    #[test]
    fn free_fields_add_numbers_and_join_lists() {
        let (m, notes) = headers("n: 10\nl: [1]\ns: a\n", "n: 15\nl: [1, 2]\ns: b\n", "n: 12\nl: [1, 3]\ns: c\nnew: 1\n");
        assert_eq!(m.field("n"), Some(&Value::Number(17.into())));
        assert_eq!(m.field("l").unwrap().as_sequence().unwrap().len(), 3);
        assert_eq!(m.field("s").unwrap().as_str(), Some("b"));
        assert_eq!(m.field("new"), Some(&Value::Number(1.into())));
        assert_eq!(notes, ["x: both changed s, kept b, not c"]);
        assert_eq!(headers("n: 1\n", "n: 1\n", "").0.field("n"), None);
    }

    #[test]
    fn log_entries_of_both_sides_by_date() {
        let base = "# x\n\n## Log\n- 2026-12-01 a\n";
        assert_eq!(
            bodies(base, &format!("{}- 2026-12-05 mine\n  more\n", base), &format!("{}- 2026-12-03 theirs\n", base)),
            format!("{}- 2026-12-03 theirs\n- 2026-12-05 mine\n  more\n", base)
        );
        // the first entries on both sides, and the text changed on one
        assert_eq!(
            bodies("# x\n", "# x\n\n## Log\n- 2026-12-05 mine\n", "# x\n\nnew text\n\n## Log\n- 2026-12-05 theirs\n"),
            "# x\n\nnew text\n\n## Log\n- 2026-12-05 mine\n- 2026-12-05 theirs\n"
        );
    }

    #[test]
    fn edited_log_entries_and_foreign_files_use_the_text_merge() {
        let text = |_: &str, _: &str, _: &str| Ok(("merged".to_string(), true));
        let body = |s: &str| item("", &format!("# x\n\n## Log\n{}", s));
        let m = merge("x", &body("- a\n"), &body("- A\n"), &body("- a\n- b\n"), &text).unwrap();
        assert!(m.conflict && m.text.ends_with("---\nmerged"), "{}", m.text);
        assert_eq!(merge("x", "a", "b", "c", &text).unwrap().text, "merged");
        // the same id for two different items
        let other = item("", "# y\n").replace("10:00:00", "11:00:00");
        assert_eq!(merge("x", "", &item("", "# x\n"), &other, &text).unwrap().text, "merged");
    }
}
