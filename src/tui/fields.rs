//! the set values of an item after its title, as the form's tree and the
//! dashboard show them

use crate::item::Item;
use crate::store::Store;
use crate::tui::dim;
use crate::{style, theme};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// the status name, "" for a note
pub fn status_of(i: &Item) -> &'static str {
    i.status().map_or("", |s| s.as_str())
}

/// news: new, started or finished by an agent since the last run
pub fn news_what(i: &Item, user: &str, since: i64) -> Option<&'static str> {
    let agent = i.by().is_some_and(|b| b != user);
    if since == 0 || !agent {
        return None;
    }
    let started = i.intervals().iter().any(|(start, _)| *start >= since);
    if i.timestamp() >= since {
        Some("new")
    } else if status_of(i) == "review" && started {
        Some("finished")
    } else if started {
        Some("started")
    } else {
        None
    }
}

pub fn short_date(d: &str) -> String {
    chrono::NaiveDate::parse_from_str(&d[..d.len().min(10)], "%Y-%m-%d").map_or(d.to_string(), |d| d.format("%d.%m.").to_string())
}

pub fn who_of(i: &Item, user: &str) -> Option<String> {
    i.assignee().map(|w| if w == user { "me".to_string() } else { w.to_string() })
}

/// the set values of an item after its title, ` · ` between them, in the
/// colors of the `:` hint: what (news), status when the mark does not say
/// enough, who, prio, due, deadline; late dates red, near ones yellow;
/// values from a parent dim; context rows all dim
pub fn fields(i: &Item, store: &Store, user: &str, since: i64, news: bool, context: bool) -> Vec<Span<'static>> {
    let t = theme::t();
    let today = chrono::Local::now().date_naive();
    let date = |name: &str, d: &str| -> (String, Style) {
        let style = match chrono::NaiveDate::parse_from_str(&d[..d.len().min(10)], "%Y-%m-%d") {
            Ok(x) if x < today => Style::default().fg(t.error),
            Ok(x) if (x - today).num_days() <= 2 => Style::default().fg(t.doing),
            _ => Style::default(),
        };
        (format!("{}{}", name, short_date(d)), style)
    };
    let inherited = |v: Option<(String, bool)>| v.filter(|(_, from_parent)| *from_parent).map(|(v, _)| v);
    let mut parts: Vec<(String, Style)> = vec![];
    if news {
        if let Some(w) = news_what(i, user, since) {
            parts.push((w.to_string(), Style::default().fg(t.hint)));
        }
    }
    // the inbox is shared: who put it there, when not you
    if let Some(by) = i.by().filter(|b| status_of(i) == "inbox" && *b != user) {
        parts.push((format!("from {}", by), Style::default().fg(t.hint)));
    }
    let status = match (status_of(i), i.is_started()) {
        (_, true) => Some(("running", t.doing)),
        _ if i.is_paused() => Some(("paused", t.doing)),
        ("review", _) => Some(("review", t.code)),
        ("done", _) => Some(("done", t.ok)),
        ("dropped", _) => Some(("dropped", t.dim)),
        _ => None,
    };
    if let Some((s, c)) = status {
        parts.push((s.to_string(), Style::default().fg(c)));
    }
    match who_of(i, user) {
        Some(w) if w == "me" => parts.push((w, Style::default())),
        Some(w) => parts.push((w, Style::default().fg(t.hint))),
        None => (),
    }
    match i.priority() {
        Some(p @ 3..) => parts.push((format!("p{}", p), Style::default().fg(t.error))),
        Some(2) => parts.push(("p2".into(), Style::default().fg(t.doing))),
        Some(p) => parts.push((format!("p{}", p), Style::default())),
        // from a parent: dim, so own values stand out
        None => {
            if let Some(p) = inherited(store.effective_priority(i.id()).map(|(p, from)| (p.to_string(), from))) {
                parts.push((format!("p{}", p), dim().add_modifier(Modifier::ITALIC)));
            }
        }
    }
    // expected work of open items: own estimate, ~ from history (dim)
    let hours = |s: i64| if s >= 3600 { format!("{}h{}", s / 3600, if s % 3600 >= 60 { format!("{:02}", s % 3600 / 60) } else { String::new() }) } else { format!("{}m", (s / 60).max(1)) };
    if matches!(status_of(i), "inbox" | "task") {
        if let Some(e) = i.estimate() {
            parts.push((hours(e), Style::default()));
        } else if let Some((e, true)) = store.expected(i.id()) {
            parts.push((format!("~{}", hours(e)), dim().add_modifier(Modifier::ITALIC)));
        }
    }
    if let Some(d) = i.due() {
        parts.push(date("due ", d));
    }
    if let Some(d) = i.deadline() {
        parts.push(date("deadline ", d));
    } else if let Some(d) = inherited(store.effective_deadline(i.id())) {
        parts.push((format!("deadline {}", short_date(&d)), dim().add_modifier(Modifier::ITALIC)));
    }
    let mut out = vec![];
    for (n, (text, style)) in parts.into_iter().enumerate() {
        if n > 0 {
            out.push(Span::styled(style::g().sep, dim()));
        }
        // muted: never bold; context rows all dim
        out.push(Span::styled(text, if context { dim() } else { style.add_modifier(Modifier::DIM) }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Status;
    use ratatui::text::Line;

    #[test]
    fn tree_fields_show_only_set_values() {
        style::init("unicode");
        let mut store = Store::new(std::path::Path::new("/definitely/does/not/exist/cake-fields-test")).unwrap();
        let item = |id: &str, status: Status, who: Option<&str>| {
            let mut i = Item::new(id.into(), vec![], None, vec![]);
            i.set_content(format!("# {}\n", id));
            i.set_status(status);
            i.set_assignee(who.map(String::from));
            i
        };
        let mut a = item("a", Status::Task, Some("jul"));
        a.set_priority(Some(1)).unwrap();
        a.set_due(Some("2026-11-20".into())).unwrap();
        store.add(a);
        store.add(item("b", Status::Inbox, None));
        store.add(item("c", Status::Review, Some("claude-code")));
        let mut parent = item("p", Status::Task, None);
        parent.set_priority(Some(1)).unwrap();
        parent.set_deadline(Some("2026-12-01".into())).unwrap();
        store.add(parent);
        let mut kid = item("k", Status::Task, None);
        kid.set_parent(Some("p".into()));
        store.add(kid);
        let text = |id: &str| Line::from(fields(store.get_item(id).unwrap(), &store, "jul", 0, false, false)).to_string();
        assert_eq!(text("a"), "me · p1 · due 20.11.");
        for (by, shown) in [("jul", ""), ("anna", "from anna")] {
            let mut i = item("new", Status::Inbox, None);
            i.set_by(by.into());
            let line = Line::from(fields(&i, &store, "jul", 0, false, false)).to_string();
            assert_eq!(line, shown);
        }
        assert_eq!(text("b"), "");
        assert_eq!(text("c"), "review · claude-code");
        assert_eq!(text("k"), "p1 · deadline 01.12.", "from the parent");
    }
}
