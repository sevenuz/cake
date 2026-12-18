//! the stats table and, in the overlay, the sections below it

use super::*;

/// the stats overlay: the table and the sections, scrolled
pub(super) struct Stats {
    pub(super) scope: Scope,
    /// lines scrolled
    pub(super) scroll: usize,
    /// per store, for the period
    pub(super) stats: Vec<stats::StoreStats>,
    /// session log lines per store, for the sections
    pub(super) logs: Vec<Vec<LogLine>>,
    /// whose time is "you"
    pub(super) user: String,
}

impl Stats {
    /// the sections look back further (the heatmap: 4 weeks)
    fn since(&self, now: i64) -> i64 {
        self.scope.stats_from(now).min(now - 29 * 86400)
    }

    pub(super) fn refresh(&mut self, srcs: &[Loaded], user: &str) {
        let now = util::timestamp();
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, self.since(now), now)).collect();
        self.stats = self.scope.stats(srcs, user, &logs, now);
        self.logs = logs;
    }
}

/// the stats sections (rhythm, flow, agents, fun) of the tab's store or
/// all, each as (title, lines)
fn section_lines(srcs: &[Loaded], o: &Stats) -> Vec<Vec<Line<'static>>> {
    use crate::insights;
    let t = theme::t();
    let picked = o.scope.picked(srcs.len());
    let isrcs: Vec<tui::Src> = picked
        .iter()
        .map(|n| tui::Src { name: &srcs[*n].name, store: &srcs[*n].store, log: o.logs.get(*n).map_or(&[][..], |l| &l[..]) })
        .collect();
    let look = insights::Look { dim: dim(), you: t.mine, agents: t.hint };
    let (from, to) = (o.stats.first().map_or(0, |s| s.from), util::timestamp());
    let user = o.user.as_str();
    vec![
        insights::rhythm(&isrcs, user, from, to, &look),
        insights::flow(&isrcs, user, from, to, &look),
        insights::agents(&isrcs, user, from, to, &look),
        insights::fun(&isrcs, user, from, to, &look),
    ]
}

/// the stats table of `table`; with `full` (the overlay) the sections
/// follow on one page, in two columns when there is room, j/k scroll
pub(super) fn paint_stats(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], scope: &Scope, table: &[stats::StoreStats], full: Option<&Stats>) {
    let t = theme::t();
    let block = boxed(format!(" stats · {} ", scope.period.name()));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = srcs.iter().map(|s| s.name.chars().count()).max().unwrap_or(5).clamp(5, 16);
    // narrow (the dashboard's side column): no sparkline
    let compact = inner.width < 80;
    let cols = stats::shown();
    let sums_head: String = cols.iter().map(|c| format!("  {:>7}", cut(c, 7))).collect();
    // the other people's column only where others work
    let any = table.iter().any(|s| s.numbers.others > 0);
    let other = |v: &str| if any { format!("  {:>6}", v) } else { String::new() };
    let head = if compact {
        format!("{:w$}  {:>6}  {:>6}{}{}  {:>4}", "", "you", "agents", other("others"), sums_head, "done", w = w)
    } else {
        format!("{:w$}  {:>6}  {:>6}{}{}  {:>4}  {}", "", "you", "agents", other("others"), sums_head, "done", scope.period.bucket(), w = w)
    };
    let row = |name: &str, n: &stats::Numbers, buckets: String| {
        let sums: String = cols.iter().map(|c| format!("  {:>7}", stats::human(n.sum(c)))).collect();
        if compact {
            return format!("{:w$}  {:>6}  {:>6}{}{}  {:>4}", cut(name, w), hm(n.you), hm(n.agents), other(&hm(n.others)), sums, n.done, w = w);
        }
        format!("{:w$}  {:>6}  {:>6}{}{}  {:>4}  {}", cut(name, w), hm(n.you), hm(n.agents), other(&hm(n.others)), sums, n.done, buckets, w = w)
    };
    let mut lines = vec![Line::from(Span::styled(head, dim()))];
    let shown = scope.picked(srcs.len());
    for &n in &shown {
        let st = &table[n];
        lines.push(Line::from(row(&srcs[n].name, &st.numbers, crate::commands::spark(&st.buckets.iter().map(|(_, v)| *v).collect::<Vec<_>>()))));
    }
    if shown.len() > 1 {
        lines.push(Line::from(Span::styled(row("all", &stats::sum(table), String::new()), Style::default().add_modifier(Modifier::BOLD))));
    }
    // a store's tab: its goals below
    if let Some(n) = scope.only {
        for g in &table[n].goals {
            let name = format!("  {}", if g.id.is_empty() { "other" } else { &g.id });
            lines.push(Line::from(Span::styled(row(&name, &g.numbers, String::new()), dim())));
        }
    }
    lines.push(Line::default());
    let picked: Vec<&stats::StoreStats> = shown.iter().map(|n| &table[*n]).collect();
    let (overdue, review, questions) = picked.iter().fold((0, 0, 0), |a, s| (a.0 + s.overdue, a.1 + s.review, a.2 + s.questions));
    let streak = picked.iter().map(|s| s.streak).max().unwrap_or(0);
    let late = Style::default().fg(if overdue > 0 { t.error } else { t.dim });
    lines.push(Line::from(vec![
        Span::styled(format!("overdue {}", overdue), late),
        Span::styled(format!(" · review {} · questions {} · streak {} d", review, questions, streak), dim()),
    ]));
    let Some(o) = full else {
        f.render_widget(Paragraph::new(lines), inner);
        return;
    };
    lines.push(Line::default());
    let sections = section_lines(srcs, o);
    let gap = |mut v: Vec<Line<'static>>| {
        v.push(Line::default());
        v
    };
    if inner.width >= 120 {
        // two columns under the table: rhythm and agents left, flow and fun right
        let mut it = sections.into_iter();
        let (r, fl, ag, fu) = (it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default());
        let (a, b) = ([gap(r), ag].concat(), [gap(fl), fu].concat());
        let top = lines.len() as u16;
        let scroll = o.scroll as u16;
        f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
        let below = Rect { y: inner.y + top.saturating_sub(scroll).min(inner.height), height: inner.height.saturating_sub(top.saturating_sub(scroll)), ..inner };
        let [l, r] = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(below);
        let inside = scroll.saturating_sub(top);
        f.render_widget(Paragraph::new(a).scroll((inside, 0)), l);
        f.render_widget(Paragraph::new(b).scroll((inside, 0)), r);
    } else {
        for sec in sections {
            lines.extend(gap(sec));
        }
        f.render_widget(Paragraph::new(lines).scroll((o.scroll as u16, 0)), inner);
    }
}
