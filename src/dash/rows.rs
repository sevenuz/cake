//! the main list: what runs, your focus, the ai queue

use super::*;

/// a line of the main list
#[derive(Clone)]
pub(super) struct Row {
    /// section heading (not selectable) when None
    pub(super) store: Option<usize>,
    pub(super) id: Option<String>,
    /// form module <cr> opens
    pub(super) module: Option<Module>,
    pub(super) line: Line<'static>,
}

impl Row {
    fn section(text: &str, note: String) -> Row {
        let t = theme::t();
        Row {
            store: None,
            id: None,
            module: None,
            line: Line::from(vec![
                Span::styled(text.to_string(), Style::default().fg(t.heading).add_modifier(Modifier::BOLD)),
                Span::styled(if note.is_empty() { note } else { format!("  {}", note) }, dim()),
            ]),
        }
    }
}

/// what the lines of a tab are made from
struct Cx<'a> {
    srcs: &'a [Loaded],
    /// the all tab: lines start with their store
    all: bool,
}

impl Cx<'_> {
    /// the store prefix in the `all` tab
    fn prefix(&self, n: usize) -> Vec<Span<'static>> {
        if self.all {
            vec![Span::styled(format!("{} ", pad(&self.srcs[n].name, 10)), dim())]
        } else {
            vec![]
        }
    }

    /// an item of store `n`: its mark and title, `after` dim, its fields
    fn item(&self, n: usize, mark: &str, i: &Item, after: String, module: Option<Module>) -> Row {
        let mut spans = vec![Span::raw("  ")];
        spans.extend(self.prefix(n));
        spans.push(Span::raw(format!("{} {}", mark, i.title())));
        if !after.is_empty() {
            spans.push(Span::styled(format!("  {}", after), dim()));
        }
        // who, prio, estimate, dates: as in the form's tree
        let f = crate::tui::fields::fields(i, &self.srcs[n].store, &self.srcs[n].user, 0, false, false);
        if !f.is_empty() {
            spans.push(Span::raw("  "));
            spans.extend(f);
        }
        Row { store: Some(n), id: Some(i.id().clone()), module, line: Line::from(spans) }
    }

    fn info(&self, n: usize, text: String, module: Option<Module>) -> Row {
        let mut spans = vec![Span::raw("  ")];
        spans.extend(self.prefix(n));
        spans.push(Span::raw(text));
        Row { store: Some(n), id: None, module, line: Line::from(spans) }
    }
}

/// the rows of tab `tab` (None: all stores)
pub(super) fn rows(srcs: &[Loaded], tab: Option<usize>) -> Vec<Row> {
    let g = style::g();
    let now = util::timestamp();
    let cx = Cx { srcs, all: tab.is_none() };
    let which: Vec<usize> = tab.map_or((0..srcs.len()).collect(), |t| vec![t]);
    let today = util::format_timestamp(now)[..10].to_string();
    let soon = util::format_timestamp(now + 7 * 86400)[..10].to_string();

    let mut running = vec![];
    let mut focus = vec![];
    let mut queue = vec![];
    let mut queue_more = 0;
    let mut stops = vec![];
    for &n in &which {
        let s = &srcs[n].store;
        let mine = |i: &Item| i.assignee().is_some_and(|a| *a == srcs[n].user);
        let items: Vec<&Item> = s.get().values().collect();
        // running: timers
        let mut run: Vec<&Item> = items.iter().copied().filter(|i| i.is_started()).collect();
        run.sort_by_key(|i| (std::cmp::Reverse(i.running_seconds().unwrap_or(0)), i.id().clone()));
        for i in run {
            running.push(cx.item(n, g.doing, i, hm(i.running_seconds().unwrap_or(0)), Some(Module::Mine)));
        }
        // focus: what unblocks agents first
        let blocking: Vec<&Item> =
            items.iter().copied().filter(|i| i.is_open() && mine(i) && items.iter().any(|o| o.is_open() && o.blocked_by().contains(i.id()))).collect();
        if !blocking.is_empty() {
            focus.push(cx.info(n, format!("? {} answer(s) block agents", blocking.len()), Some(Module::Answer)));
        }
        let review: Vec<&Item> = items.iter().copied().filter(|i| i.status() == Some(Status::Review) && i.is_open_to(&srcs[n].user)).collect();
        if !review.is_empty() {
            let full = reviews_full(s, srcs[n].max_review, &srcs[n].user).is_some();
            let text = format!("{} {} review(s){}", g.review, review.len(), if full { ", limit hit: agents stopped" } else { "" });
            focus.push(cx.info(n, text, Some(Module::Review)));
        }
        let talk = items.iter().filter(|i| i.is_open() && mine(i) && i.tags().iter().any(|t| t == "discuss")).count();
        if talk > 0 {
            focus.push(cx.info(n, format!("# {} to discuss", talk), Some(Module::Mine)));
        }
        let inbox = items.iter().filter(|i| i.status() == Some(Status::Inbox)).count();
        if inbox > 0 {
            focus.push(cx.info(n, format!("{} {} in the inbox", g.inbox, inbox), Some(Module::Inbox)));
        }
        let mut dated: Vec<(&Item, String)> = items
            .iter()
            .copied()
            .filter(|i| i.is_open() && !i.is_back())
            .filter_map(|i| i.deadline().or(i.due()).map(|d| (i, d[..10.min(d.len())].to_string())))
            .filter(|(_, d)| *d <= soon)
            .collect();
        dated.sort_by(|a, b| a.1.cmp(&b.1));
        for (i, d) in dated {
            let what = if i.deadline().is_some() { "deadline" } else { "due" };
            let late = if d < today { " (late)" } else { "" };
            focus.push(cx.item(n, "!", i, format!("{} {}{}", what, d, late), Some(Module::Mine)));
        }
        // targets whose critical path misses their date
        for b in &srcs[n].blocks {
            let t = &b.target;
            let finish = b.plan.iter().filter(|p| p.on_path).map(|p| p.end).max().unwrap_or(now);
            if finish > t.date() {
                if let Some(i) = s.get_item(&t.id) {
                    let what = if t.deadline == Some(t.date()) { "deadline" } else { "due" };
                    focus.push(cx.item(n, "!", i, format!("{} over the {}", hm(finish - t.date()), what), None));
                }
            }
        }
        let mut own: Vec<&Item> = items.iter().copied().filter(|i| mine(i) && s.is_ready(i.id())).collect();
        own.sort_by_cached_key(|i| (std::cmp::Reverse(s.score(i.id(), now)), i.id().clone()));
        for i in own.into_iter().take(OWN) {
            focus.push(cx.item(n, g.todo, i, String::new(), Some(Module::Mine)));
        }
        // ai queue: ready tasks your agents can take, by score
        let mut ai: Vec<&Item> = items.iter().copied().filter(|i| !mine(i) && i.assignee().is_some() && s.is_ready_for(i.id(), &srcs[n].user, &srcs[n].user, &srcs[n].config) && !i.is_started()).collect();
        ai.sort_by_cached_key(|i| (std::cmp::Reverse(s.score(i.id(), now)), i.id().clone()));
        queue_more += ai.len().saturating_sub(QUEUE);
        for i in ai.into_iter().take(QUEUE) {
            queue.push(cx.item(n, g.todo, i, String::new(), None));
        }
        if let Some(msg) = reviews_full(s, srcs[n].max_review, &srcs[n].user) {
            stops.push(format!("{}: {}", srcs[n].name, msg.split(';').next().unwrap_or("")));
        }
    }
    let mut out = vec![Row::section("running", String::new())];
    if running.is_empty() {
        out.push(Row { store: None, id: None, module: None, line: Line::from(Span::styled("  nothing runs", dim())) });
    }
    out.extend(running);
    out.push(Row::section("your focus", String::new()));
    if focus.is_empty() {
        out.push(Row { store: None, id: None, module: None, line: Line::from(Span::styled("  nothing", dim())) });
    }
    out.extend(focus);
    let note = if queue_more > 0 { format!("+{} more", queue_more) } else { String::new() };
    out.push(Row::section("ai queue", note));
    for s in stops {
        out.push(Row { store: None, id: None, module: None, line: Line::from(Span::styled(format!("  stopped · {}", s), Style::default().fg(theme::t().error))) });
    }
    if queue.is_empty() {
        out.push(Row { store: None, id: None, module: None, line: Line::from(Span::styled("  nothing", dim())) });
    }
    out.extend(queue);
    out
}

/// the rows of a find in tab `tab` (None: all stores): a heading, then the
/// items matching `query`, best first; a hint row when nothing is typed or
/// nothing matches
pub(super) fn find_rows(srcs: &[Loaded], tab: Option<usize>, query: &str) -> Vec<Row> {
    let cx = Cx { srcs, all: tab.is_none() };
    let which: Vec<usize> = tab.map_or((0..srcs.len()).collect(), |t| vec![t]);
    let mut hits: Vec<(usize, crate::find::Hit)> = which.iter().flat_map(|&n| crate::find::find(&srcs[n].store, query).into_iter().map(move |h| (n, h))).collect();
    // stores merged on the all tab: the same order as within one
    hits.sort_by(|(_, a), (_, b)| a.body_only.cmp(&b.body_only).then(b.score.cmp(&a.score)));
    let hint = |text: String| Row { store: None, id: None, module: None, line: Line::from(Span::styled(format!("  {}", text), dim())) };
    if query.trim().is_empty() {
        let in_what = match tab {
            Some(n) => srcs[n].name.clone(),
            None => "all stores".into(),
        };
        return vec![Row::section("find", String::new()), hint(format!("type to find any item in {}", in_what))];
    }
    if hits.is_empty() {
        return vec![Row::section("find", String::new()), hint(format!("no match for \"{}\"", query.trim()))];
    }
    let count = format!("· {} {}", hits.len(), if hits.len() == 1 { "match" } else { "matches" });
    let mut out = vec![Row::section("find", count)];
    out.extend(hits.iter().filter_map(|(n, h)| srcs[*n].store.get_item(&h.id).map(|i| cx.found(*n, i, &h.title_chars))));
    out
}

impl Cx<'_> {
    /// a found item: its title with the matched chars in the bold color,
    /// then `id · status · assignee`
    fn found(&self, n: usize, i: &Item, chars: &[usize]) -> Row {
        let t = theme::t();
        let mut spans = vec![Span::raw("  ")];
        spans.extend(self.prefix(n));
        let hit = Style::default().fg(t.bold).add_modifier(Modifier::BOLD);
        for (k, c) in i.title().chars().enumerate() {
            let style = if chars.binary_search(&k).is_ok() { hit } else { Style::default() };
            match spans.last_mut() {
                Some(s) if s.style == style && k > 0 => s.content.to_mut().push(c),
                _ => spans.push(Span::styled(c.to_string(), style)),
            }
        }
        let status = i.status().map_or("note", |s| s.as_str());
        let who = i.assignee().map_or("-", |a| a.as_str());
        spans.push(Span::styled(format!("  {} · {} · {}", i.id(), status, who), dim()));
        Row { store: Some(n), id: Some(i.id().clone()), module: None, line: Line::from(spans) }
    }
}
