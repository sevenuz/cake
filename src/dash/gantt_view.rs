//! the gantt overlay: lanes of who worked when, and the targets view

use super::*;

/// the gantt's views, v goes to the next
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum GanttView {
    /// lanes per session: you, the agents of each store, what waited on you
    Who,
    /// one lane per store
    Stores,
    /// one lane per item worked in, a cursor row with its card
    Items,
    /// the targets view: every target with its plan and critical path
    Targets,
}

impl GanttView {
    fn next(self) -> GanttView {
        match self {
            GanttView::Who => GanttView::Stores,
            GanttView::Stores => GanttView::Items,
            GanttView::Items => GanttView::Targets,
            GanttView::Targets => GanttView::Who,
        }
    }
}

/// the gantt overlay (and the lanes beside the lists)
pub(super) struct Gantt {
    pub(super) scope: Scope,
    pub(super) view: GanttView,
    /// the cursor row (items, targets)
    pub(super) sel: usize,
    /// the targets view: one block per target with a deadline or due
    pub(super) plans: Vec<PathBlock>,
    /// lanes and their time span
    pub(super) lanes: Vec<crate::gantt::Lane>,
    pub(super) span: (i64, i64),
}

impl Gantt {
    pub(super) fn new(scope: Scope, view: GanttView, sel: usize) -> Gantt {
        Gantt { scope, view, sel, plans: vec![], lanes: vec![], span: (0, 0) }
    }

    pub(super) fn refresh(&mut self, srcs: &[Loaded], user: &str) {
        let now = util::timestamp();
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, self.scope.stats_from(now), now)).collect();
        self.refresh_with(srcs, user, &logs, now);
    }

    /// the lanes, or the targets' blocks, from `logs` reaching back to `stats_from`
    pub(super) fn refresh_with(&mut self, srcs: &[Loaded], user: &str, logs: &[Vec<LogLine>], now: i64) {
        let picked = self.scope.picked(srcs.len());
        if self.view == GanttView::Targets {
            self.plans = picked.iter().flat_map(|n| srcs[*n].blocks.iter().cloned()).collect();
            self.plans.sort_by_key(|b| (b.target.date().div_euclid(86400), !b.target.goal, b.target.date(), b.target.id.clone()));
            return;
        }
        // the tab's store or all, from the first hour with work
        let gfrom = self.scope.gantt_from(now);
        let logs = within(logs, self.scope.stats_from(now), now);
        let gsrcs: Vec<tui::Src> = picked.iter().map(|n| tui::Src { name: &srcs[*n].name, store: &srcs[*n].store, log: &logs[*n] }).collect();
        let mut lanes = match self.view {
            GanttView::Who => crate::gantt::sessions(&gsrcs, user, gfrom, now),
            GanttView::Stores => crate::gantt::stores(&gsrcs, user, gfrom, now),
            _ => crate::gantt::items(&gsrcs, user, gfrom, now),
        };
        // store indices of the lanes refer to `picked`; map back for colors
        for l in lanes.iter_mut() {
            for b in l.bars.iter_mut() {
                b.store = picked[b.store];
            }
        }
        let first = lanes.iter().flat_map(|l| &l.bars).map(|b| b.start).min().unwrap_or(gfrom).max(gfrom);
        let start = if self.scope.period == Period::Day { first - first.rem_euclid(3600) } else { gfrom };
        self.span = (start.max(gfrom), now);
        self.lanes = lanes;
    }

    /// v the next view, j a row down, <cr> the tree at the row's item, e edit it
    pub(super) fn key(&mut self, code: KeyCode, srcs: &[Loaded], user: &str) -> Then {
        match code {
            KeyCode::Char('v') => {
                self.view = self.view.next();
                self.sel = 0;
                self.refresh(srcs, user);
            }
            KeyCode::Char('j') | KeyCode::Down => {
                let n = if self.view == GanttView::Items { self.lanes.len() } else { self.plans.iter().map(|b| b.plan.len()).sum() };
                self.sel = (self.sel + 1).min(n.saturating_sub(1));
            }
            // items: open the tree on it, or edit it
            KeyCode::Enter | KeyCode::Char('e') if matches!(self.view, GanttView::Items | GanttView::Targets) => {
                let picked = if self.view == GanttView::Targets { path_selected(self) } else { self.lanes.get(self.sel).and_then(|l| l.bars.first().map(|b| (b.store, l.name.clone()))) };
                if let Some((n, id)) = picked {
                    let args = if code == KeyCode::Enter { vec!["form", "all", "--at", &id] } else { vec!["edit", &id] };
                    return Then::Run(n, args.into_iter().map(String::from).collect());
                }
            }
            _ => (),
        }
        Then::Stay
    }
}

/// the targets view: a target, its rows and the rows of its inner targets
#[derive(Clone)]
pub(super) struct PathBlock {
    pub(super) store: usize,
    pub(super) target: crate::gantt::Target,
    pub(super) plan: Vec<crate::gantt::Planned>,
    /// per `target.inner`, for their slack
    pub(super) inner: Vec<Vec<crate::gantt::Planned>>,
}

/// one block per target of `store` (its plan and its inner targets'
/// plans), all from one schedule
pub(super) fn path_blocks(n: usize, store: &Store, user: &str, now: i64, max_review: i64) -> Vec<PathBlock> {
    let targets = crate::gantt::targets(store);
    if targets.is_empty() {
        return vec![];
    }
    let ids: Vec<&str> = targets.iter().flat_map(|t| std::iter::once(t.id.as_str()).chain(t.inner.iter().map(|i| i.id.as_str()))).collect();
    let mut all = crate::gantt::plans(store, &ids, user, now, max_review).into_iter();
    targets
        .into_iter()
        .map(|t| {
            let plan = all.next().unwrap_or_default();
            let inner = t.inner.iter().map(|_| all.next().unwrap_or_default()).collect();
            PathBlock { store: n, target: t, plan, inner }
        })
        .collect()
}

/// time a target has left after its planned work: its date minus the
/// end of the last row (now without rows)
fn slack(date: i64, plan: &[crate::gantt::Planned], now: i64) -> i64 {
    date - plan.iter().filter(|p| p.step != crate::gantt::Step::Plan).map(|p| p.end).max().unwrap_or(now).max(now)
}

/// green with more than 3 days to spare, yellow up to the date, red late
fn slack_color(s: i64) -> ratatui::style::Color {
    let t = theme::t();
    if s > 3 * 86400 { t.ok } else if s >= 0 { t.doing } else { t.error }
}

fn span_text(s: i64) -> String {
    if s.abs() >= 86400 { format!("{} d", s.abs() / 86400) } else { hm(s.abs()) }
}

/// the targets view: every target of the scope in one view, a block each on
/// one time axis, the critical path in the `mine` color; pure, so the
/// view can be dumped in tests
/// Each line with the item it selects (store, id); `sel` counts those rows.
pub(super) fn path_lines(srcs: &[Loaded], blocks: &[PathBlock], width: usize, now: i64, sel: Option<usize>) -> Vec<(Line<'static>, Option<(usize, String)>)> {
    use crate::gantt::Step;
    let t = theme::t();
    if blocks.is_empty() {
        return vec![(Line::from(Span::styled("no item with a deadline or due", dim())), None)];
    }
    let far = now + 28 * 86400;
    let dates = |tg: &crate::gantt::Target| [tg.deadline, tg.due].into_iter().flatten().filter(|d| *d <= far).collect::<Vec<_>>();
    let end = blocks
        .iter()
        .flat_map(|b| b.plan.iter().map(|p| p.end).chain(dates(&b.target)).chain(b.target.inner.iter().flat_map(dates)))
        .max()
        .unwrap_or(now)
        .max(now + 3600);
    let name_w = blocks.iter().flat_map(|b| b.plan.iter().map(|p| p.id.chars().count())).max().unwrap_or(4).clamp(4, 22) + 7;
    let w = width.saturating_sub(name_w + 2).max(10);
    let col = |x: i64| (((x - now) as f64 / (end - now) as f64) * w as f64) as usize;
    let short = |d: i64| util::format_timestamp(d)[5..10].to_string();
    let mut lines = vec![(Line::from(Span::styled(format!("{:nw$}  {}", "", crate::gantt::axis(now, end, w), nw = name_w), dim())), None)];
    let mut row = 0;
    for b in blocks {
        let tg = &b.target;
        let title = srcs[b.store].store.get_item(&tg.id).map_or(tg.id.clone(), |i| i.title());
        let sl = slack(tg.date(), &b.plan, now);
        let mut head = vec![Span::styled(format!("{} ", title), Style::default().add_modifier(Modifier::BOLD))];
        let mut meta = vec![];
        if let Some(d) = tg.deadline {
            meta.push(format!("deadline {}", short(d)));
        }
        if let Some(d) = tg.due {
            meta.push(format!("due {}", short(d)));
        }
        meta.push(format!("{} left", span_text((tg.date() - now).max(0))));
        head.push(Span::styled(format!("· {} · ", meta.join(" · ")), dim()));
        head.push(Span::styled(if sl >= 0 { format!("{} spare", span_text(sl)) } else { format!("{} late", span_text(sl)) }, Style::default().fg(slack_color(sl))));
        let later: Vec<String> = tg.inner.iter().filter(|i| dates(i).is_empty()).map(|i| format!("{} → {}", i.id, &util::format_timestamp(i.date())[..10])).collect();
        if !later.is_empty() {
            head.push(Span::styled(format!(" · later: {}", later.join(", ")), dim()));
        }
        lines.push((Line::from(head), None));
        // vertical lines: (column, solid, color); the target's and its inner targets'
        let mut marks: Vec<(usize, bool, ratatui::style::Color)> = vec![];
        let mut mark = |tg: &crate::gantt::Target, plan: &[crate::gantt::Planned]| {
            let c = slack_color(slack(tg.date(), plan, now));
            for (d, solid) in [(tg.deadline, true), (tg.due, false)] {
                if let Some(d) = d.filter(|d| *d <= far) {
                    marks.push((col(d).min(w - 1), solid, c));
                }
            }
        };
        mark(tg, &b.plan);
        for (i, p) in tg.inner.iter().zip(&b.inner) {
            mark(i, p);
        }
        let inner_ids: Vec<&str> = tg.inner.iter().map(|i| i.id.as_str()).collect();
        for p in &b.plan {
            let len = match p.step {
                Step::Question => "◆".to_string(),
                Step::Review => format!("✓{}", hm(p.end - p.start)),
                _ => format!("{}{}", if p.guess { "~" } else { "" }, hm(p.end - p.start)),
            };
            let len_w = len.chars().count();
            let here = sel == Some(row);
            row += 1;
            let name_style = if here {
                Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else if inner_ids.contains(&p.id.as_str()) {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                dim()
            };
            // the id left, its length right-aligned, together name_w wide
            let id = cut(&p.id, name_w.saturating_sub(len_w + 1));
            let pad = name_w - id.chars().count();
            let mut cells: Vec<Span> = vec![Span::styled(id, name_style), Span::styled(format!("{:>pad$}  ", len, pad = pad), dim())];
            let (a, z) = (col(p.start).min(w - 1), col(p.end).max(col(p.start) + 1).min(w));
            let color = match p.step {
                Step::Question => t.question,
                Step::Plan => t.dim,
                _ if p.on_path => t.mine,
                _ => t.hint,
            };
            for c in 0..w {
                let bar = match p.step {
                    Step::Question if c == a => Some("◆"),
                    Step::Question => None,
                    _ if c >= a && c < z => Some(match p.step {
                        Step::Plan => "▔",
                        Step::Review => "▒",
                        _ => "█",
                    }),
                    _ => None,
                };
                cells.push(match (bar, marks.iter().find(|m| m.0 == c)) {
                    (Some(ch), _) => Span::styled(ch, Style::default().fg(color)),
                    (None, Some((_, solid, mc))) => Span::styled(if *solid { "│" } else { "╎" }, Style::default().fg(*mc)),
                    (None, None) => Span::raw(" "),
                });
            }
            lines.push((Line::from(cells), Some((b.store, p.id.clone()))));
        }
        lines.push((Line::default(), None));
    }
    lines.push((Line::from(Span::styled("~ guessed · ◆ question to you · ▒ your review · │ deadline · ╎ due · path in color", dim())), None));
    lines
}

/// the item of the selected row of the targets view
pub(super) fn path_selected(o: &Gantt) -> Option<(usize, String)> {
    o.plans.iter().flat_map(|b| b.plan.iter().map(move |p| (b.store, p.id.clone()))).nth(o.sel)
}

fn paint_path(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Gantt) {
    let scope = o.scope.only.map_or("all stores".to_string(), |n| srcs[n].name.clone());
    let block = boxed(format!(" gantt · deadlines and dues · {} ", scope));
    // the selected row's card below, as in the items view
    let selected = path_selected(o);
    let (area, card_area) = if selected.is_some() {
        let [a, c] = Layout::vertical([Constraint::Fill(1), Constraint::Percentage(35)]).areas(area);
        (a, Some(c))
    } else {
        (area, None)
    };
    let inner = block.inner(area);
    f.render_widget(block, area);
    let lines = path_lines(srcs, &o.plans, inner.width as usize, util::timestamp(), Some(o.sel));
    // the axis stays on top; scroll so the selected row is in view
    let room = (inner.height as usize).saturating_sub(1).max(1);
    let at = lines.iter().position(|(l, _)| l.spans.first().is_some_and(|s| s.style.add_modifier.contains(Modifier::REVERSED))).unwrap_or(1);
    let top = (at + 2).saturating_sub(room).max(1);
    let mut shown = vec![lines[0].0.clone()];
    shown.extend(lines.into_iter().skip(top).map(|(l, _)| l));
    f.render_widget(Paragraph::new(shown), inner);
    if let (Some(c), Some((n, id))) = (card_area, selected) {
        let row = Row { store: Some(n), id: Some(id), module: None, line: Line::default() };
        let (title, body) = card(srcs, &row, c.width);
        f.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }).block(boxed(format!(" {} ", title))), c);
    }
}

pub(super) fn paint_gantt(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Gantt) {
    use crate::gantt;
    if o.view == GanttView::Targets {
        return paint_path(f, area, srcs, o);
    }
    let items = o.view == GanttView::Items;
    let (from, to) = o.span;
    let scope = o.scope.only.map_or("all stores".to_string(), |n| srcs[n].name.clone());
    let name = match o.view {
        GanttView::Who => "who",
        GanttView::Stores => "stores",
        _ => "items",
    };
    let block = boxed(format!(" gantt · {} · {} · {} ", if o.scope.period == Period::Day { "24 h" } else { "7 days" }, name, scope));
    // items: a cursor row and its card below
    let (area, card_area) = if items && !o.lanes.is_empty() {
        let [a, c] = Layout::vertical([Constraint::Fill(1), Constraint::Percentage(35)]).areas(area);
        (a, Some(c))
    } else {
        (area, None)
    };
    let inner = block.inner(area);
    f.render_widget(block, area);
    let name_w = o.lanes.iter().map(|l| l.name.chars().count()).max().unwrap_or(4).clamp(4, 22);
    let width = (inner.width as usize).saturating_sub(name_w + 2).max(10);
    let colors = palette();
    let mut lines = vec![Line::from(Span::styled(format!("{:w$}  {}", "", gantt::axis(from, to, width), w = name_w), dim()))];
    let visible: Vec<&gantt::Lane> = o.lanes.iter().filter(|l| !l.bars.is_empty()).collect();
    if visible.is_empty() {
        lines.push(Line::from(Span::styled("nothing ran in this period (d: week)", dim())));
    }
    // rows in view: the cursor row stays visible (items scroll)
    let room = (inner.height as usize).saturating_sub(5).max(1);
    let top = if items { (o.sel + 1).saturating_sub(room) } else { 0 };
    for (k, l) in visible.iter().enumerate().skip(top).take(room) {
        let here = items && k == o.sel;
        let name_style = if here { Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { dim() };
        let mut spans = vec![Span::styled(pad(&l.name, name_w), name_style), Span::raw("  ")];
        spans.extend(gantt::render(l, from, to, width, &colors, o.view == GanttView::Stores, style::ascii()).spans);
        lines.push(Line::from(spans));
    }
    if visible.len() > top + room {
        lines.push(Line::from(Span::styled(format!("{:w$}  … {} more (j/k)", "", visible.len() - top - room, w = name_w), dim())));
    }
    lines.push(Line::default());
    // the stores' colors, then what the marks mean
    let mut legend: Vec<Span> = vec![];
    for n in o.scope.picked(srcs.len()) {
        legend.push(Span::styled("■ ", Style::default().fg(colors[n % colors.len()])));
        legend.push(Span::styled(format!("{}  ", srcs[n].name), dim()));
    }
    let marks = match o.view {
        GanttView::Items => "█ timer ▒ chat",
        GanttView::Who => "█ chat  ▒ in cake  agents ░▒▓█ 1-4+ at once  · waits on you",
        _ => "░▒▓█ 1-4+ at once  ⁚ waits on you",
    };
    legend.push(Span::styled(marks, dim()));
    lines.push(Line::from(legend));
    let (max, avg, waited) = gantt::summary(&o.lanes, from, to);
    lines.push(Line::from(Span::styled(format!("at once: max {} · avg {:.1} · agents waited {} on you", max, avg, hm(waited)), dim())));
    f.render_widget(Paragraph::new(lines), inner);
    if let (Some(c), Some(l)) = (card_area, o.lanes.get(o.sel)) {
        let row = Row { store: l.bars.first().map(|b| b.store), id: Some(l.name.clone()), module: None, line: Line::default() };
        let (title, body) = card(srcs, &row, c.width);
        f.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }).block(boxed(format!(" {} ", title))), c);
    }
}

/// the store lanes of the last 24 h, compact: axis and one line per store
pub(super) fn paint_strip(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Gantt) {
    let (from, to) = o.span;
    let block = boxed(" last 24 h ".into());
    let inner = block.inner(area);
    f.render_widget(block, area);
    let name_w = o.lanes.iter().map(|l| l.name.chars().count()).max().unwrap_or(4).clamp(4, 16);
    let width = (inner.width as usize).saturating_sub(name_w + 2).max(10);
    let mut lines = vec![Line::from(Span::styled(format!("{:w$}  {}", "", crate::gantt::axis(from, to, width), w = name_w), dim()))];
    let colors = palette();
    let mut any = false;
    for l in o.lanes.iter().filter(|l| !l.bars.is_empty()) {
        any = true;
        let mut spans = vec![Span::styled(format!("{}  ", pad(&l.name, name_w)), dim())];
        spans.extend(crate::gantt::render(l, from, to, width, &colors, true, style::ascii()).spans);
        lines.push(Line::from(spans));
    }
    if !any {
        lines.push(Line::from(Span::styled("nothing ran in the last 24 h", dim())));
    }
    let _ = srcs;
    f.render_widget(Paragraph::new(lines), inner);
}
