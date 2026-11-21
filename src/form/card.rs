//! the card under the tree: an item's text, a question's options, the
//! choices of a review

use super::*;
use super::list::matches;

/// body without its `# title` line
pub(super) fn body_of(item: &Value) -> String {
    let body = str_of(item, "body");
    let title = format!("# {}", str_of(item, "title"));
    body.lines().filter(|l| l.trim() != title).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// options `- a) …` of a question and the rest; an option goes on in
/// the indented lines right below it
fn split_options(body: &str) -> (String, Vec<(char, String)>) {
    let mut context = vec![];
    let mut options: Vec<(char, String)> = vec![];
    // the last line was an option or its continuation
    let mut in_option = false;
    for l in body.lines() {
        let t = l.trim();
        let mut c = t.chars();
        match (c.next(), c.next(), c.next(), c.next()) {
            (Some('-'), Some(' '), Some(k), Some(')')) if k.is_ascii_lowercase() => {
                options.push((k, t[4..].trim().to_string()));
                in_option = true;
            }
            _ if in_option && l.starts_with(' ') && !t.is_empty() && !t.starts_with("- ") => {
                let last = options.last_mut().unwrap();
                last.1 = format!("{} {}", last.1, t);
            }
            _ => {
                in_option = false;
                context.push(l);
            }
        }
    }
    (context.join("\n").trim().to_string(), options)
}

/// an option of the card: its letter in the question (None: ok, drop,
/// own words) and its text
pub(super) type Choice = (Option<char>, String);

/// what choosing it saves as the answer: "a) text"
pub(super) fn answer_of((letter, text): &Choice) -> String {
    match letter {
        Some(k) => format!("{}) {}", k, text),
        None => text.clone(),
    }
}

/// the card of an answer or review item: text and options (the last one
/// takes own words)
pub(super) fn card_of(kind: Module, item: &Value, all: &[Value]) -> (String, Vec<Choice>) {
    let g = style::g();
    let body = body_of(item);
    let (context, mut options): (String, Vec<Choice>) = match kind {
        Module::Answer => {
            let (c, o) = split_options(&body);
            (c, o.into_iter().map(|(k, t)| (Some(k), t)).collect())
        }
        _ => {
            // a parent: its parts with their result
            let parts: Vec<String> = all
                .iter()
                .filter(|c| str_of(c, "parent") == str_of(item, "id") && !c["status"].is_null())
                .map(|c| format!("- {} {}", if str_of(c, "status") == "done" { g.check } else { g.dropped }, str_of(c, "title")))
                .collect();
            let text = if parts.is_empty() { body } else { format!("{}\n\nparts:\n{}", body, parts.join("\n")) };
            (text, vec![(None, "ok, done".into()), (None, "drop".into())])
        }
    };
    options.push((None, format!("{} {}", g.ellipsis, if kind == Module::Answer { "own words" } else { "not ok yet #discuss" })));
    (context, options)
}

/// what the module shows for one state; pure, so screens can be dumped
pub(super) struct View<'a> {
    pub(super) kind: Module,
    pub(super) user: &'a str,
    pub(super) since: i64,
    /// results of this run per id (an answer, "sent back")
    pub(super) results: &'a std::collections::HashMap<String, String>,
    /// the hovered item was decided in this run and may be decided again
    pub(super) reopen: bool,
}

impl View<'_> {
    /// the detail box of the hovered row: title, the fields, the whole
    /// text; for an open answer or review item its options (`sel` marked)
    pub(super) fn detail(&self, item: &Value, all: &[Value], actions: bool, sel: Option<usize>, width: u16) -> (String, Vec<Line<'static>>, Vec<Line<'static>>) {
        let (t, g) = (theme::t(), style::g());
        let with_options = actions && self.kind.cards() && (self.reopen || matches(self.kind, item, all, self.user, self.since));
        let (text, options) = if with_options { card_of(self.kind, item, all) } else { (body_of(item), vec![]) };
        // the fields are in the tree row, not repeated here; tags may be
        // hidden there (#) or cut
        let mut lines: Vec<Line<'static>> = vec![];
        let tags: Vec<String> = item["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(|t| format!("#{}", t)).collect();
        if !tags.is_empty() {
            lines.push(Line::from(Span::styled(tags.join(" "), Style::default().fg(t.tag))));
        }
        let commits: Vec<&str> = item["commits"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).collect();
        if !commits.is_empty() {
            lines.push(Line::from(Span::styled(format!("commits {}", commits.join(" ")), dim())));
        }
        if let Some(what) = news_what(item, self.user, self.since).filter(|_| self.kind == Module::News) {
            lines.push(Line::from(vec![Span::styled("what ", dim()), Span::raw(what)]));
        }
        if let Some(r) = self.results.get(str_of(item, "id")) {
            lines.push(Line::from(vec![Span::styled("this run ", dim()), Span::styled(r.clone(), Style::default().fg(t.ok))]));
        }
        if !text.trim().is_empty() {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.extend(markdown::render(&text, width.saturating_sub(4)));
        }
        let choices = options
            .iter()
            .enumerate()
            .flat_map(|(n, (_, text))| {
                let chosen = sel == Some(n);
                let lead = Span::styled(format!("{} {}) ", if chosen { g.select } else { " " }, n + 1), Style::default().fg(t.hint));
                hanging(lead, text, if chosen { bold().fg(t.hint) } else { Style::default() }, width.saturating_sub(4) as usize)
            })
            .collect();
        let title = if actions { str_of(item, "title").to_string() } else { format!("{} · context, no actions here", str_of(item, "title")) };
        (title, lines, choices)
    }
}

/// `lead` then `text` word-wrapped at `width`; wrapped lines start under
/// the text's first word, not under the lead
pub(super) fn hanging(lead: Span<'static>, text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    let indent = lead.width();
    let room = width.saturating_sub(indent).max(8);
    let mut rows: Vec<String> = vec![String::new()];
    for word in text.split_whitespace() {
        let row = rows.last_mut().unwrap();
        let len = row.chars().count();
        if len > 0 && len + 1 + word.chars().count() > room {
            rows.push(word.to_string());
        } else {
            if len > 0 {
                row.push(' ');
            }
            row.push_str(word);
        }
    }
    rows.into_iter()
        .enumerate()
        .map(|(n, r)| {
            let head = if n == 0 { lead.clone() } else { Span::raw(" ".repeat(indent)) };
            Line::from(vec![head, Span::styled(r, style)])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn card_options_end_with_own_words() {
        style::init("unicode");
        let q = json!({"id": "q", "title": "Raw?", "body": "# Raw?\n\nWhy.\n\n- a) always\n- b) with -d (recommended)"});
        let (ctx, opts) = card_of(Module::Answer, &q, &[]);
        assert_eq!(ctx, "Why.");
        let texts: Vec<&str> = opts.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["always", "with -d (recommended)", "… own words"]);
        assert_eq!(answer_of(&opts[1]), "b) with -d (recommended)", "saved with its letter");
        let (_, opts) = card_of(Module::Review, &q, &[]);
        let texts: Vec<&str> = opts.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["ok, done", "drop", "… not ok yet #discuss"]);
    }

    #[test]
    fn options_keep_their_letter_and_wrapped_lines() {
        let (ctx, opts) = split_options("Context.\n\n- a) by hand (recommended:\n  no code)\n- c) flag\n\n  after a gap");
        assert_eq!(opts, [('a', "by hand (recommended: no code)".to_string()), ('c', "flag".to_string())]);
        assert!(ctx.starts_with("Context.") && ctx.ends_with("after a gap"), "{}", ctx);
    }

    #[test]
    fn wrapped_options_hang_under_their_first_word() {
        let lines = hanging(Span::raw("› 1) "), "one two three four five", Style::default(), 18);
        let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        assert_eq!(text, ["› 1) one two three", "     four five"]);
    }
}
