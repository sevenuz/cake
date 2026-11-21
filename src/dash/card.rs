//! the card of the selected line: title, a meta line, the body

use super::*;

/// the card of the selected row: title, a meta line, the body
pub(super) fn card(srcs: &[Loaded], row: &Row, width: u16) -> (String, Vec<Line<'static>>) {
    let t = theme::t();
    let (Some(n), Some(id)) = (row.store, row.id.as_ref()) else {
        let hint = match row.module {
            Some(m) => format!("<cr> opens the form at {} in {}", m.name(), row.store.map_or("", |n| srcs[n].name.as_str())),
            None => String::new(),
        };
        return (String::new(), vec![Line::from(Span::styled(hint, dim()))]);
    };
    let Some(i) = srcs[n].store.get_item(id) else { return (String::new(), vec![]) };
    let mut meta = vec![srcs[n].name.clone(), i.status().map_or("note".to_string(), |s| format!("{:?}", s).to_lowercase())];
    if let Some(a) = i.assignee() {
        meta.push(a.clone());
    }
    if let Some(r) = i.running_seconds() {
        meta.push(format!("running {}", hm(r)));
    } else if i.tracked_seconds() > 0 {
        meta.push(format!("tracked {}", hm(i.tracked_seconds())));
    }
    if let Some((e, guess)) = srcs[n].store.expected(id) {
        meta.push(format!("est {}{}", if guess { "~" } else { "" }, hm(e)));
    }
    if !i.commits().is_empty() {
        meta.push(format!("commits {}", i.commits().join(" ")));
    }
    let mut lines = vec![Line::from(Span::styled(meta.join(" · "), dim()))];
    if !i.tags().is_empty() {
        lines.push(Line::from(Span::styled(i.tags().iter().map(|t| format!("#{}", t)).collect::<Vec<_>>().join(" "), Style::default().fg(t.tag))));
    }
    let body: String = i.content().lines().skip_while(|l| l.trim().is_empty()).skip(1).collect::<Vec<_>>().join("\n");
    lines.extend(markdown::render(&body, width.saturating_sub(4)));
    (i.title(), lines)
}
