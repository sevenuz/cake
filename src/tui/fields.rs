//! the set values of an item after its title, as the form's tree and the
//! dashboard show them

use crate::tui::dim;
use crate::{style, theme};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use serde_json::Value;

pub fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

pub fn ts(v: &Value) -> i64 {
    v.as_str().and_then(|t| crate::util::parse_timestamp(t).ok()).unwrap_or(0)
}

/// news: new, started or finished by an agent since the last run
pub fn news_what(i: &Value, user: &str, since: i64) -> Option<&'static str> {
    let agent = !i["by"].is_null() && str_of(i, "by") != user;
    if since == 0 || !agent {
        return None;
    }
    let started = i["time"].as_array().is_some_and(|t| t.iter().any(|t| ts(&t["start"]) >= since));
    if ts(&i["created"]) >= since {
        Some("new")
    } else if str_of(i, "status") == "review" && started {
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

pub fn who_of(i: &Value, user: &str) -> Option<String> {
    i["assignee"].as_str().map(|w| if w == user { "me".to_string() } else { w.to_string() })
}

/// the set values of an item after its title, ` · ` between them, in the
/// colors of the `:` hint: what (news), status when the mark does not say
/// enough, who, prio, due, deadline; late dates red, near ones yellow;
/// context rows all dim
pub fn fields(i: &Value, user: &str, since: i64, news: bool, context: bool) -> Vec<Span<'static>> {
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
    let mut parts: Vec<(String, Style)> = vec![];
    if news {
        if let Some(w) = news_what(i, user, since) {
            parts.push((w.to_string(), Style::default().fg(t.hint)));
        }
    }
    let status = match (str_of(i, "status"), i["running"].as_bool() == Some(true)) {
        (_, true) => Some(("running", t.doing)),
        ("doing", _) => Some(("doing", t.doing)),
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
    match i["priority"].as_u64() {
        Some(1) => parts.push(("p1".into(), Style::default().fg(t.error))),
        Some(2) => parts.push(("p2".into(), Style::default().fg(t.doing))),
        Some(p) => parts.push((format!("p{}", p), Style::default())),
        // from a parent: dim, so own values stand out
        None => {
            if let Some(p) = i["inherited"]["priority"].as_u64() {
                parts.push((format!("p{}", p), dim().add_modifier(Modifier::ITALIC)));
            }
        }
    }
    // expected work of open items: own estimate, ~ from history (dim)
    let hours = |s: i64| if s >= 3600 { format!("{}h{}", s / 3600, if s % 3600 >= 60 { format!("{:02}", s % 3600 / 60) } else { String::new() }) } else { format!("{}m", (s / 60).max(1)) };
    if matches!(str_of(i, "status"), "inbox" | "task" | "doing") {
        if let Some(e) = i["estimate"].as_i64() {
            parts.push((hours(e), Style::default()));
        } else if let Some(e) = i["inherited"]["estimate"].as_i64() {
            parts.push((format!("~{}", hours(e)), dim().add_modifier(Modifier::ITALIC)));
        }
    }
    if let Some(d) = i["due"].as_str() {
        parts.push(date("due ", d));
    }
    if let Some(d) = i["deadline"].as_str() {
        parts.push(date("deadline ", d));
    } else if let Some(d) = i["inherited"]["deadline"].as_str() {
        parts.push((format!("deadline {}", short_date(d)), dim().add_modifier(Modifier::ITALIC)));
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
    use ratatui::text::Line;
    use serde_json::json;

    #[test]
    fn tree_fields_show_only_set_values() {
        style::init("unicode");
        let text = |i: &Value| Line::from(fields(i, "jul", 0, false, false)).to_string();
        let i = json!({"id": "a", "status": "task", "assignee": "jul", "priority": 1, "due": "2026-11-20"});
        assert_eq!(text(&i), "me · p1 · due 20.11.");
        assert_eq!(text(&json!({"id": "a", "status": "inbox"})), "");
        assert_eq!(text(&json!({"id": "a", "status": "review", "assignee": "claude-code"})), "review · claude-code");
        let inh = json!({"id": "a", "status": "task", "inherited": {"priority": 1, "deadline": "2026-12-01"}});
        assert_eq!(text(&inh), "p1 · deadline 01.12.");
    }
}
