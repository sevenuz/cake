//! the dashboard on bare `cake`: one tab per store (and `all`), what runs,
//! where to put your focus next (what unblocks agents first) and what the
//! agents do next; a card for the selected line; <cr> opens the form on
//! that module and store, back here afterwards. Re-reads every 2 s.

use crate::commands::reviews_full;
use crate::config::{Config, StoreConfig};
use crate::form::Module;
use crate::item::{Item, Status};
use crate::stats::{self, Period};
use crate::store::Store;
use crate::log::Line as LogLine;
use crate::tui::{self, boxed, cut, dim, disk_stamp, hm, pad, Stamp};
use crate::{markdown, style, theme, util};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// ai queue lines per store
const QUEUE: usize = 5;
/// own tasks in the focus list per store
const OWN: usize = 3;

/// a known store as the dashboard read it
struct Loaded {
    name: String,
    root: PathBuf,
    store: Store,
    config: StoreConfig,
    /// items and session log on disk when it was read
    stamp: (Stamp, Stamp),
    /// the targets view's blocks, from one schedule of the store
    blocks: Vec<PathBlock>,
}

impl Loaded {
    /// store number `n` of the list
    fn new(n: usize, name: String, root: PathBuf, store: Store, config: StoreConfig, user: &str) -> Loaded {
        let blocks = path_blocks(n, &store, user, util::timestamp(), config.max_review);
        Loaded { stamp: stamp(&root), name, root, store, config, blocks }
    }
}

fn stamp(root: &Path) -> (Stamp, Stamp) {
    (disk_stamp(&root.join("items")), disk_stamp(&root.join("log")))
}

/// all known stores, `here` first (also when it is not registered)
fn load(here: &Path, user: &str) -> Result<Vec<Loaded>, Box<dyn Error>> {
    crate::stores::here_first(here, true)
        .into_iter()
        .enumerate()
        .map(|(n, (name, root))| {
            // stamped before reading: a change meanwhile shows at the next look
            let at = stamp(&root);
            let (store, config) = (Store::new_except(&root, &[])?, Config::store(&root).unwrap_or_default());
            Ok(Loaded { stamp: at, ..Loaded::new(n, name, root, store, config, user) })
        })
        .collect()
}

/// the stores changed on disk since they were read
fn changed(srcs: &[Loaded]) -> bool {
    srcs.iter().any(|s| stamp(&s.root) != s.stamp)
}

/// one block per target of `store` (its plan and its inner targets'
/// plans), all from one schedule
fn path_blocks(n: usize, store: &Store, user: &str, now: i64, max_review: i64) -> Vec<PathBlock> {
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

/// the lines of each store's log in [from, to]
fn within(logs: &[Vec<LogLine>], from: i64, to: i64) -> Vec<Vec<LogLine>> {
    logs.iter().map(|l| l.iter().filter(|l| l.start <= to && l.end >= from).cloned().collect()).collect()
}

/// a line of the main list
#[derive(Clone)]
struct Row {
    /// section heading (not selectable) when None
    store: Option<usize>,
    id: Option<String>,
    /// form module <cr> opens
    module: Option<Module>,
    line: Line<'static>,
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

/// the store prefix in the `all` tab
fn prefix(srcs: &[Loaded], n: usize, all: bool) -> Vec<Span<'static>> {
    if all {
        vec![Span::styled(format!("{} ", pad(&srcs[n].name, 10)), dim())]
    } else {
        vec![]
    }
}

fn item_row(user: &str, srcs: &[Loaded], n: usize, all: bool, mark: &str, i: &Item, after: String, module: Option<Module>) -> Row {
    let mut spans = vec![Span::raw("  ")];
    spans.extend(prefix(srcs, n, all));
    spans.push(Span::raw(format!("{} {}", mark, i.title())));
    if !after.is_empty() {
        spans.push(Span::styled(format!("  {}", after), dim()));
    }
    // who, prio, estimate, dates: as in the form's tree
    if let Some(v) = srcs[n].store.item_json(i.id()) {
        let f = crate::tui::fields::fields(&v, user, 0, false, false);
        if !f.is_empty() {
            spans.push(Span::raw("  "));
            spans.extend(f);
        }
    }
    Row { store: Some(n), id: Some(i.id().clone()), module, line: Line::from(spans) }
}

fn info_row(srcs: &[Loaded], n: usize, all: bool, text: String, module: Option<Module>) -> Row {
    let mut spans = vec![Span::raw("  ")];
    spans.extend(prefix(srcs, n, all));
    spans.push(Span::raw(text));
    Row { store: Some(n), id: None, module, line: Line::from(spans) }
}

/// the rows of tab `tab` (None: all stores)
fn rows(srcs: &[Loaded], tab: Option<usize>, user: &str) -> Vec<Row> {
    let g = style::g();
    let now = util::timestamp();
    let all = tab.is_none();
    let which: Vec<usize> = tab.map_or((0..srcs.len()).collect(), |t| vec![t]);
    let today = util::format_timestamp(now)[..10].to_string();
    let soon = util::format_timestamp(now + 7 * 86400)[..10].to_string();
    let mine = |i: &Item| i.assignee().is_some_and(|a| a == user);

    let mut running = vec![];
    let mut focus = vec![];
    let mut queue = vec![];
    let mut queue_more = 0;
    let mut stops = vec![];
    for &n in &which {
        let s = &srcs[n].store;
        let items: Vec<&Item> = s.get().values().collect();
        // running: timers
        let mut run: Vec<&Item> = items.iter().copied().filter(|i| i.is_started()).collect();
        run.sort_by_key(|i| (std::cmp::Reverse(i.running_seconds().unwrap_or(0)), i.id().clone()));
        for i in run {
            running.push(item_row(user, srcs, n, all, g.doing, i, hm(i.running_seconds().unwrap_or(0)), Some(Module::Mine)));
        }
        // focus: what unblocks agents first
        let blocking: Vec<&Item> =
            items.iter().copied().filter(|i| i.is_open() && mine(i) && items.iter().any(|o| o.is_open() && o.blocked_by().contains(i.id()))).collect();
        if !blocking.is_empty() {
            focus.push(info_row(srcs, n, all, format!("? {} answer(s) block agents", blocking.len()), Some(Module::Answer)));
        }
        let review: Vec<&Item> = items.iter().copied().filter(|i| i.status() == Some(Status::Review)).collect();
        if !review.is_empty() {
            let full = reviews_full(s, &srcs[n].config).is_some();
            let text = format!("{} {} review(s){}", g.review, review.len(), if full { ", limit hit: agents stopped" } else { "" });
            focus.push(info_row(srcs, n, all, text, Some(Module::Review)));
        }
        let talk = items.iter().filter(|i| i.is_open() && mine(i) && i.tags().iter().any(|t| t == "discuss")).count();
        if talk > 0 {
            focus.push(info_row(srcs, n, all, format!("# {} to discuss", talk), Some(Module::Mine)));
        }
        let inbox = items.iter().filter(|i| i.status() == Some(Status::Inbox)).count();
        if inbox > 0 {
            focus.push(info_row(srcs, n, all, format!("{} {} in the inbox", g.inbox, inbox), Some(Module::Inbox)));
        }
        let mut dated: Vec<(&Item, String)> = items
            .iter()
            .copied()
            .filter(|i| i.is_open())
            .filter_map(|i| i.deadline().or(i.due()).map(|d| (i, d[..10.min(d.len())].to_string())))
            .filter(|(_, d)| *d <= soon)
            .collect();
        dated.sort_by(|a, b| a.1.cmp(&b.1));
        for (i, d) in dated {
            let what = if i.deadline().is_some() { "deadline" } else { "due" };
            let late = if d < today { " (late)" } else { "" };
            focus.push(item_row(user, srcs, n, all, "!", i, format!("{} {}{}", what, d, late), Some(Module::Mine)));
        }
        // targets whose critical path misses their date
        for b in &srcs[n].blocks {
            let t = &b.target;
            let finish = b.plan.iter().filter(|p| p.on_path).map(|p| p.end).max().unwrap_or(now);
            if finish > t.date() {
                if let Some(i) = s.get_item(&t.id) {
                    let what = if t.deadline == Some(t.date()) { "deadline" } else { "due" };
                    focus.push(item_row(user, srcs, n, all, "!", i, format!("{} over the {}", hm(finish - t.date()), what), None));
                }
            }
        }
        let mut own: Vec<&Item> = items.iter().copied().filter(|i| mine(i) && s.is_ready(i.id())).collect();
        own.sort_by_cached_key(|i| (std::cmp::Reverse(s.score(i.id(), now)), i.id().clone()));
        for i in own.into_iter().take(OWN) {
            focus.push(item_row(user, srcs, n, all, g.todo, i, String::new(), Some(Module::Mine)));
        }
        // ai queue: ready tasks of others by score
        let mut ai: Vec<&Item> = items.iter().copied().filter(|i| !mine(i) && i.assignee().is_some() && s.is_ready(i.id()) && !i.is_started()).collect();
        ai.sort_by_cached_key(|i| (std::cmp::Reverse(s.score(i.id(), now)), i.id().clone()));
        queue_more += ai.len().saturating_sub(QUEUE);
        for i in ai.into_iter().take(QUEUE) {
            queue.push(item_row(user, srcs, n, all, g.todo, i, String::new(), None));
        }
        if let Some(msg) = reviews_full(s, &srcs[n].config) {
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

/// today across all stores: "5h20 · 1.2M tok · 0.4 kg CO2e"
/// this work day across all stores (from the first activity after a
/// pause of 5 h): "since 08:10 · 5:20 you · 1:10 agents · 1.2M tok · 40 g"
fn totals(srcs: &[Loaded], user: &str) -> String {
    let now = util::timestamp();
    let logs: Vec<Vec<crate::log::Line>> = srcs.iter().map(|s| crate::log::read(&s.root, now - 3 * 86400, now)).collect();
    let spans: Vec<(i64, i64)> = srcs.iter().zip(&logs).flat_map(|(s, l)| stats::activity(&s.store, l)).collect();
    let from = stats::workday_start(spans, now);
    if from >= now {
        return "a new day: nothing yet".into();
    }
    let mut n = stats::Numbers::default();
    for (s, l) in srcs.iter().zip(&logs) {
        n.add(&stats::window(&s.store, l, user, from, now));
    }
    let since = chrono::TimeZone::timestamp_opt(&chrono::Local, from, 0).single().map_or(String::new(), |t| t.format("%H:%M").to_string());
    let sums: String = stats::shown().iter().map(|c| format!(" · {} {}", stats::human(n.sum(c)), c)).collect();
    format!("since {} · {} you · {} agents{}", since, hm(n.you), hm(n.agents), sums)
}

/// the card of the selected row: title, a meta line, the body
fn card(srcs: &[Loaded], row: &Row, width: u16) -> (String, Vec<Line<'static>>) {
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

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Pie,
    Stats,
    Gantt,
}

#[derive(Clone, Copy, PartialEq)]
enum Measure {
    Time,
    /// the n-th shown sum (config stats.show)
    Sum(usize),
    Done,
}

impl Measure {
    fn next(self) -> Measure {
        let n = stats::shown().len();
        match self {
            Measure::Time if n > 0 => Measure::Sum(0),
            Measure::Time => Measure::Done,
            Measure::Sum(i) if i + 1 < n => Measure::Sum(i + 1),
            Measure::Sum(_) => Measure::Done,
            Measure::Done => Measure::Time,
        }
    }

    fn name(self) -> String {
        match self {
            Measure::Time => "time".into(),
            Measure::Sum(i) => stats::shown().get(i).cloned().unwrap_or_default(),
            Measure::Done => "done".into(),
        }
    }

    fn of(self, n: &stats::Numbers) -> f64 {
        match self {
            Measure::Time => (n.you + n.agents) as f64,
            Measure::Sum(_) => n.sum(&self.name()),
            Measure::Done => n.done as f64,
        }
    }

    fn show(self, v: f64) -> String {
        match self {
            Measure::Time => hm(v as i64),
            Measure::Sum(_) => stats::human(v),
            Measure::Done => format!("{}", v as u64),
        }
    }
}

/// gantt view 3: a target, its rows and the rows of its inner targets
#[derive(Clone)]
struct PathBlock {
    store: usize,
    target: crate::gantt::Target,
    plan: Vec<crate::gantt::Planned>,
    /// per `target.inner`, for their slack
    inner: Vec<Vec<crate::gantt::Planned>>,
}

/// a full-screen overlay over the list and the card (the tabs stay)
struct Overlay {
    kind: Kind,
    period: Period,
    measure: Measure,
    /// pie: the store whose goals are shown, None: stores
    zoom: Option<usize>,
    /// pie: the selected slice
    sel: usize,
    /// the store of the tab the overlay opened on (None: the all tab)
    only: Option<usize>,
    /// per store, for `period`
    stats: Vec<stats::StoreStats>,
    /// gantt: 0 lanes per session, 1 per store, 2 per item, 3 critical paths
    view: u8,
    /// gantt view 3: one block per target with a deadline or due
    plans: Vec<PathBlock>,
    /// whose time is "you"
    user: String,
    /// session log lines per store, for the stats sections
    logs: Vec<Vec<crate::log::Line>>,
    /// gantt: lanes and their time span
    lanes: Vec<crate::gantt::Lane>,
    span: (i64, i64),
}

impl Overlay {
    /// on a store's tab the overlay shows that store (its goals), on the all
    /// tab every store
    fn new(kind: Kind, srcs: &[Loaded], user: &str, only: Option<usize>) -> Overlay {
        let mut o = Overlay::blank(kind, user, only);
        o.refresh(srcs, user);
        o
    }

    /// nothing computed yet
    fn blank(kind: Kind, user: &str, only: Option<usize>) -> Overlay {
        Overlay { kind, period: Period::Day, measure: Measure::Time, zoom: only, sel: 0, only, stats: vec![], view: 0, plans: vec![], user: user.to_string(), logs: vec![], lanes: vec![], span: (0, 0) }
    }

    /// the gantt looks back: the last 24 h or 7 days (today alone is
    /// empty right after midnight)
    fn gantt_from(&self, now: i64) -> i64 {
        match self.period {
            Period::Day => now - 86400,
            Period::Week => now - 7 * 86400,
            p => p.range(now).0,
        }
    }

    /// how far back this view reads the session logs
    fn since(&self, now: i64) -> i64 {
        let from = self.period.range(now).0.min(self.gantt_from(now));
        // the stats sections look back further (the heatmap: 4 weeks)
        if self.kind == Kind::Stats { from.min(now - 29 * 86400) } else { from }
    }

    fn refresh(&mut self, srcs: &[Loaded], user: &str) {
        let now = util::timestamp();
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, self.since(now), now)).collect();
        self.refresh_with(srcs, user, &logs, now);
    }

    /// what the view shows, from `logs` reaching back at least to `since`
    fn refresh_with(&mut self, srcs: &[Loaded], user: &str, logs: &[Vec<LogLine>], now: i64) {
        let (from, gfrom) = (self.period.range(now).0, self.gantt_from(now));
        let picked: Vec<usize> = self.only.map_or((0..srcs.len()).collect(), |n| vec![n]);
        if self.kind != Kind::Gantt {
            let logs = within(logs, from.min(gfrom), now);
            self.stats = srcs.iter().zip(&logs).map(|(s, l)| stats::of_store(&s.store, l, user, self.period, now)).collect();
        }
        if self.kind == Kind::Stats {
            self.logs = within(logs, from.min(now - 29 * 86400), now);
        }
        if self.kind != Kind::Gantt {
            return;
        }
        if self.view == 3 {
            self.plans = picked.iter().flat_map(|n| srcs[*n].blocks.iter().cloned()).collect();
            self.plans.sort_by_key(|b| (b.target.date().div_euclid(86400), !b.target.goal, b.target.date(), b.target.id.clone()));
            return;
        }
        // the gantt: the tab's store or all, from the first hour with work
        let logs = within(logs, from.min(gfrom), now);
        let gsrcs: Vec<tui::Src> = picked.iter().map(|n| tui::Src { name: &srcs[*n].name, store: &srcs[*n].store, log: &logs[*n] }).collect();
        let mut lanes = match self.view {
            0 => crate::gantt::sessions(&gsrcs, user, gfrom, now),
            1 => crate::gantt::stores(&gsrcs, user, gfrom, now),
            _ => crate::gantt::items(&gsrcs, user, gfrom, now),
        };
        // store indices of the lanes refer to `picked`; map back for colors
        for l in lanes.iter_mut() {
            for b in l.bars.iter_mut() {
                b.store = picked[b.store];
            }
        }
        let first = lanes.iter().flat_map(|l| &l.bars).map(|b| b.start).min().unwrap_or(gfrom).max(gfrom);
        let start = if self.period == Period::Day { first - first.rem_euclid(3600) } else { gfrom };
        self.span = (start.max(gfrom), now);
        self.lanes = lanes;
    }

    /// (name, value) of the pie's slices, largest first
    fn slices(&self, srcs: &[Loaded]) -> Vec<(String, f64)> {
        let mut v: Vec<(String, f64)> = match self.zoom {
            None => srcs.iter().zip(&self.stats).map(|(s, st)| (s.name.clone(), self.measure.of(&st.numbers))).collect(),
            Some(n) => self.stats[n].goals.iter().map(|g| (if g.id.is_empty() { "other".into() } else { g.id.clone() }, self.measure.of(&g.numbers))).collect(),
        };
        v.retain(|(_, x)| *x > 0.0);
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v
    }
}

/// what the main screen shows beside the lists on wider terminals,
/// for the open tab
struct Side {
    /// the pie of this week
    pie: Overlay,
    /// who-gantt of the last 24 h
    who: Overlay,
    /// one gantt line per store, last 24 h
    stores: Overlay,
    /// the stats line: the last 7 days per day, their numbers, and the
    /// store numbers (review, overdue, streak)
    days: Vec<i64>,
    last7: stats::Numbers,
    now: Vec<stats::StoreStats>,
    only: Option<usize>,
}

impl Side {
    fn new(only: Option<usize>, srcs: &[Loaded], user: &str) -> Side {
        let mut pie = Overlay::blank(Kind::Pie, user, only);
        pie.period = Period::Days7;
        let mut stores = Overlay::blank(Kind::Gantt, user, only);
        stores.view = 1;
        let mut side = Side { pie, who: Overlay::blank(Kind::Gantt, user, only), stores, days: vec![], last7: Default::default(), now: vec![], only };
        side.refresh(srcs, user);
        side
    }

    fn retab(&mut self, only: Option<usize>, srcs: &[Loaded], user: &str) {
        *self = Side::new(only, srcs, user);
    }

    /// the session logs read once for all three views and the stats line
    fn refresh(&mut self, srcs: &[Loaded], user: &str) {
        let now = util::timestamp();
        let since = [&self.pie, &self.who, &self.stores].iter().map(|o| o.since(now)).min().unwrap_or(now).min(now - 8 * 86400);
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, since, now)).collect();
        for o in [&mut self.pie, &mut self.who, &mut self.stores] {
            o.refresh_with(srcs, user, &logs, now);
        }
        let picked: Vec<usize> = self.only.map_or((0..srcs.len()).collect(), |n| vec![n]);
        self.days = vec![0; 7];
        self.last7 = Default::default();
        let week = within(&logs, now - 8 * 86400, now);
        for n in &picked {
            let log = &week[*n];
            for (k, d) in stats::days(&srcs[*n].store, log, user, 7, now).into_iter().enumerate() {
                self.days[k] += d;
            }
            self.last7.add(&stats::window(&srcs[*n].store, log, user, now - 7 * 86400, now));
        }
        self.now = picked.iter().map(|n| self.pie.stats[*n].clone()).collect();
    }

    /// "7 days ▂▅█▃▁▆█ 14:20 · done 86 · streak 3 d · review 6 · overdue 0"
    fn line(&self) -> Line<'static> {
        let t = theme::t();
        let review: usize = self.now.iter().map(|s| s.review).sum();
        let overdue: usize = self.now.iter().map(|s| s.overdue).sum();
        let streak = self.now.iter().map(|s| s.streak).max().unwrap_or(0);
        let n = &self.last7;
        Line::from(vec![
            Span::styled(" 7 days ", dim()),
            Span::styled(crate::commands::spark(&self.days), Style::default().fg(t.hint)),
            Span::styled(
                format!("  you {} · agents {} · done {} · streak {} d · review {} · ", hm(n.you), hm(n.agents), n.done, streak, review),
                dim(),
            ),
            Span::styled(format!("overdue {}", overdue), if overdue > 0 { Style::default().fg(t.error) } else { dim() }),
        ])
    }
}

struct View {
    tab: usize,
    sel: usize,
    note: Option<String>,
    overlay: Option<Overlay>,
}

/// slice colors, from the theme
fn palette() -> Vec<ratatui::style::Color> {
    let t = theme::t();
    vec![t.hint, t.mine, t.ok, t.code, t.bold, t.tag, t.error, t.heading]
}

fn paint_pie(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Overlay) {
    use ratatui::widgets::canvas::{Canvas, Points};
    let slices = o.slices(srcs);
    let total: f64 = slices.iter().map(|(_, v)| v).sum();
    let what = match o.zoom {
        None => "stores".to_string(),
        Some(n) => format!("goals in {}", srcs[n].name),
    };
    let block = boxed(format!(" {} · {} · {} ", o.period.name(), o.measure.name(), what));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if slices.is_empty() {
        f.render_widget(Paragraph::new(Span::styled("nothing yet (d period, v measure)", dim())), inner);
        return;
    }
    // half blocks: two square pixels per cell, each its own color; a
    // circle when the pie is twice as wide as high
    let h = inner.height.min(inner.width / 4).clamp(4, 10);
    let top = inner.y + 1.min(inner.height.saturating_sub(h));
    let pie = Rect { x: inner.x + 2, y: top, width: h * 2, height: h };
    let legend = Rect { x: inner.x + h * 2 + 6, y: top, width: inner.width.saturating_sub(h * 2 + 6), height: inner.height.saturating_sub(top - inner.y) };
    let colors = palette();
    // each slice from its start angle, clockwise from 12 o'clock
    let mut bounds = vec![];
    let mut acc = 0.0;
    for (_, v) in &slices {
        bounds.push(acc);
        acc += v / total;
    }
    let (w, ht) = (pie.width as usize, pie.height as usize * 2);
    let mut points: Vec<Vec<(f64, f64)>> = vec![vec![]; slices.len()];
    for px in 0..w {
        for py in 0..ht {
            let x = (px as f64 + 0.5) / w as f64 * 2.0 - 1.0;
            let y = (py as f64 + 0.5) / ht as f64 * 2.0 - 1.0;
            if x * x + y * y > 1.0 {
                continue;
            }
            let turn = (x.atan2(y) / std::f64::consts::TAU).rem_euclid(1.0);
            let n = bounds.iter().rposition(|b| *b <= turn).unwrap_or(0);
            points[n].push((x, y));
        }
    }
    let canvas = Canvas::default().marker(ratatui::symbols::Marker::HalfBlock).x_bounds([-1.0, 1.0]).y_bounds([-1.0, 1.0]).paint(|ctx| {
        for (n, p) in points.iter().enumerate() {
            ctx.draw(&Points { coords: p, color: colors[n % colors.len()] });
        }
    });
    f.render_widget(canvas, pie);
    // names as wide as the legend allows
    let nw = (legend.width as usize).saturating_sub(4 + 7 + 5).clamp(6, 16);
    let mut lines: Vec<Line> = slices
        .iter()
        .enumerate()
        .map(|(n, (name, v))| {
            let here = n == o.sel;
            let style = if here { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
            Line::from(vec![
                Span::raw(if here { "› " } else { "  " }),
                Span::styled("■ ", Style::default().fg(colors[n % colors.len()])),
                Span::styled(format!("{:<nw$} {:>6} {:>3.0}%", cut(name, nw), o.measure.show(*v), v / total * 100.0, nw = nw), style),
            ])
        })
        .collect();
    let n = o.zoom.map_or_else(|| stats::sum(&o.stats), |z| o.stats[z].numbers.clone());
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(format!("you {} · agents {}", hm(n.you), hm(n.agents)), dim())));
    for s in &stats::conf().sums {
        lines.push(Line::from(Span::styled(format!("{} {}", stats::human(n.sum(&s.name)), s.name), dim())));
    }
    f.render_widget(Paragraph::new(lines), legend);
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

/// gantt view 3: every target of the scope in one view, a block each on
/// one time axis, the critical path in the `mine` color; pure, so the
/// view can be dumped in tests
/// Each line with the item it selects (store, id); `sel` counts those rows.
fn path_lines(srcs: &[Loaded], blocks: &[PathBlock], width: usize, now: i64, sel: Option<usize>) -> Vec<(Line<'static>, Option<(usize, String)>)> {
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

/// the item of the selected row of gantt view 3
fn path_selected(o: &Overlay) -> Option<(usize, String)> {
    o.plans.iter().flat_map(|b| b.plan.iter().map(move |p| (b.store, p.id.clone()))).nth(o.sel)
}

fn paint_path(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Overlay) {
    let scope = o.only.map_or("all stores".to_string(), |n| srcs[n].name.clone());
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

fn paint_gantt(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Overlay) {
    use crate::gantt;
    if o.view == 3 {
        return paint_path(f, area, srcs, o);
    }
    let (from, to) = o.span;
    let scope = o.only.map_or("all stores".to_string(), |n| srcs[n].name.clone());
    let block = boxed(format!(" gantt · {} · {} · {} ", if o.period == Period::Day { "24 h" } else { "7 days" }, ["who", "stores", "items"][o.view.min(2) as usize], scope));
    // items: a cursor row and its card below
    let (area, card_area) = if o.view == 2 && !o.lanes.is_empty() {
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
    let top = if o.view == 2 { (o.sel + 1).saturating_sub(room) } else { 0 };
    for (k, l) in visible.iter().enumerate().skip(top).take(room) {
        let here = o.view == 2 && k == o.sel;
        let name_style = if here { Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { dim() };
        let mut spans = vec![Span::styled(pad(&l.name, name_w), name_style), Span::raw("  ")];
        spans.extend(gantt::render(l, from, to, width, &colors, o.view == 1, style::ascii()).spans);
        lines.push(Line::from(spans));
    }
    if visible.len() > top + room {
        lines.push(Line::from(Span::styled(format!("{:w$}  … {} more (j/k)", "", visible.len() - top - room, w = name_w), dim())));
    }
    lines.push(Line::default());
    // the stores' colors, then what the marks mean
    let mut legend: Vec<Span> = vec![];
    let shown: Vec<usize> = o.only.map_or((0..srcs.len()).collect(), |n| vec![n]);
    for n in shown {
        legend.push(Span::styled("■ ", Style::default().fg(colors[n % colors.len()])));
        legend.push(Span::styled(format!("{}  ", srcs[n].name), dim()));
    }
    let marks = match o.view {
        2 => "█ timer ▒ chat",
        0 => "█ chat  ▒ in cake  agents ░▒▓█ 1-4+ at once  · waits on you",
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

/// the stats sections (rhythm, flow, agents, fun) of the tab's store or
/// all, each as (title, lines)
fn section_lines(srcs: &[Loaded], o: &Overlay) -> Vec<Vec<Line<'static>>> {
    use crate::insights;
    let t = theme::t();
    let picked: Vec<usize> = o.only.map_or((0..srcs.len()).collect(), |n| vec![n]);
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

/// the store lanes of the last 24 h, compact: axis and one line per store
fn paint_strip(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Overlay) {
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

/// the stats table; with `full` (the overlay) the sections follow on one
/// page, in two columns when there is room, j/k scroll
fn paint_stats(f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded], o: &Overlay, full: bool) {
    let t = theme::t();
    let block = boxed(format!(" stats · {} ", o.period.name()));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = srcs.iter().map(|s| s.name.chars().count()).max().unwrap_or(5).clamp(5, 16);
    // narrow (the dashboard's side column): no sparkline
    let compact = inner.width < 80;
    let cols = stats::shown();
    let sums_head: String = cols.iter().map(|c| format!("  {:>7}", cut(c, 7))).collect();
    let head = if compact {
        format!("{:w$}  {:>6}  {:>6}{}  {:>4}", "", "you", "agents", sums_head, "done", w = w)
    } else {
        format!("{:w$}  {:>6}  {:>6}{}  {:>4}  {}", "", "you", "agents", sums_head, "done", o.period.bucket(), w = w)
    };
    let row = |name: &str, n: &stats::Numbers, buckets: String| {
        let sums: String = cols.iter().map(|c| format!("  {:>7}", stats::human(n.sum(c)))).collect();
        if compact {
            return format!("{:w$}  {:>6}  {:>6}{}  {:>4}", cut(name, w), hm(n.you), hm(n.agents), sums, n.done, w = w);
        }
        format!("{:w$}  {:>6}  {:>6}{}  {:>4}  {}", cut(name, w), hm(n.you), hm(n.agents), sums, n.done, buckets, w = w)
    };
    let mut lines = vec![Line::from(Span::styled(head, dim()))];
    let shown: Vec<usize> = o.only.map_or((0..srcs.len()).collect(), |n| vec![n]);
    for &n in &shown {
        let st = &o.stats[n];
        lines.push(Line::from(row(&srcs[n].name, &st.numbers, crate::commands::spark(&st.buckets.iter().map(|(_, v)| *v).collect::<Vec<_>>()))));
    }
    if shown.len() > 1 {
        lines.push(Line::from(Span::styled(row("all", &stats::sum(&o.stats), String::new()), Style::default().add_modifier(Modifier::BOLD))));
    }
    // a store's tab: its goals below
    if let Some(n) = o.only {
        for g in &o.stats[n].goals {
            let name = format!("  {}", if g.id.is_empty() { "other" } else { &g.id });
            lines.push(Line::from(Span::styled(row(&name, &g.numbers, String::new()), dim())));
        }
    }
    lines.push(Line::default());
    let picked: Vec<&stats::StoreStats> = shown.iter().map(|n| &o.stats[*n]).collect();
    let (overdue, review, questions) = picked.iter().fold((0, 0, 0), |a, s| (a.0 + s.overdue, a.1 + s.review, a.2 + s.questions));
    let streak = picked.iter().map(|s| s.streak).max().unwrap_or(0);
    let late = Style::default().fg(if overdue > 0 { t.error } else { t.dim });
    lines.push(Line::from(vec![
        Span::styled(format!("overdue {}", overdue), late),
        Span::styled(format!(" · review {} · questions {} · streak {} d", review, questions, streak), dim()),
    ]));
    if !full {
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }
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
        let scroll = o.sel as u16;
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
        f.render_widget(Paragraph::new(lines).scroll((o.sel as u16, 0)), inner);
    }
}

/// terminal widths where the main screen shows more
const MEDIUM: u16 = 100;
const WIDE: u16 = 120;

fn paint(f: &mut ratatui::Frame, srcs: &[Loaded], v: &View, rows: &[Row], total: &str, side: &Side, user: &str) {
    let t = theme::t();
    let area = f.area();
    let col = Rect { x: area.x + 1, width: area.width.saturating_sub(2), ..area };
    let wide = col.width >= WIDE && v.overlay.is_none();
    let medium = col.width >= MEDIUM && v.overlay.is_none();
    // medium: a stats line and today's store lanes above the card
    let strip_h = if medium && !wide { side.stores.lanes.iter().filter(|l| !l.bars.is_empty()).count().max(1) as u16 + 3 } else { 0 };
    let [head, statline, list, strip, card_area, keys] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(u16::from(medium)),
        Constraint::Fill(1),
        Constraint::Length(strip_h),
        Constraint::Percentage(if wide { 30 } else { 40 }),
        Constraint::Length(1),
    ])
    .areas(col);
    if medium {
        f.render_widget(Paragraph::new(side.line()), statline);
    }
    if strip_h > 0 {
        paint_strip(f, strip, srcs, &side.stores);
    }
    // wide: pie and who-gantt to the right of the lists
    let list = if wide {
        let [l, r] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(col.width * 45 / 100)]).areas(list);
        // pie, the who-gantt as tall as its lanes, the stats per goal below
        let lanes = side.who.lanes.iter().filter(|l| !l.bars.is_empty()).count() as u16;
        let [pie, gantt, table] = Layout::vertical([Constraint::Length(12), Constraint::Length(lanes.max(1) + 7), Constraint::Fill(1)]).areas(r);
        paint_pie(f, pie, srcs, &side.pie);
        paint_gantt(f, gantt, srcs, &side.who);
        if table.height >= 5 {
            paint_stats(f, table, srcs, &side.pie, false);
        }
        l
    } else {
        list
    };
    // tabs, totals on the right
    let mut tabs: Vec<Span> = vec![];
    for (n, name) in std::iter::once("all").chain(srcs.iter().map(|s| s.name.as_str())).enumerate() {
        if n > 0 {
            tabs.push(Span::styled(" · ", dim()));
        }
        tabs.push(if n == v.tab { Span::styled(name.to_uppercase(), Style::default().fg(t.bold).add_modifier(Modifier::BOLD)) } else { Span::raw(name.to_string()) });
    }
    let used: usize = tabs.iter().map(|s| s.width()).sum();
    let room = (head.width as usize).saturating_sub(5 + used);
    tabs.push(Span::styled(format!("{:>w$}", cut(total, room), w = room), dim()));
    // who and when, in the top border
    let clock = chrono::Local::now().format("%a %H:%M").to_string();
    let block = boxed(String::new()).title(Line::from(Span::styled(format!(" {} · {} ", user, clock), dim())).right_aligned());
    f.render_widget(Paragraph::new(Line::from(tabs)).block(block), head);
    if let Some(o) = &v.overlay {
        let body = Rect { height: list.height + card_area.height, ..list };
        match o.kind {
            Kind::Pie => paint_pie(f, body, srcs, o),
            Kind::Stats => paint_stats(f, body, srcs, o, true),
            Kind::Gantt => paint_gantt(f, body, srcs, o),
        }
        let k = match o.kind {
            Kind::Pie => "v measure  d period  j/k slice  <cr> zoom  <bs> back  s stats  g gantt  q back",
            Kind::Stats => "d period  j/k scroll  p pie  g gantt  q back",
            Kind::Gantt => "v view  d period  j/k row  <cr> tree  e edit  p pie  s stats  q back",
        };
        f.render_widget(Paragraph::new(Line::from(Span::styled(k, dim()))), keys);
        return;
    }
    // the list, the cursor row kept in view
    let h = list.height as usize;
    let top = (v.sel + 2).saturating_sub(h);
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .skip(top)
        .take(h)
        .map(|(n, r)| {
            let mut l = r.line.clone();
            if n == v.sel {
                l.spans.insert(0, Span::styled("›", Style::default().fg(t.bold).add_modifier(Modifier::BOLD)));
                for s in l.spans.iter_mut().skip(1) {
                    s.style = s.style.add_modifier(Modifier::BOLD);
                }
            } else {
                l.spans.insert(0, Span::raw(" "));
            }
            l
        })
        .collect();
    f.render_widget(Paragraph::new(lines), list);
    // the card
    let (title, body) = rows.get(v.sel).map_or((String::new(), vec![]), |r| card(srcs, r, card_area.width));
    let block = boxed(if title.is_empty() { String::new() } else { format!(" {} ", title) });
    f.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }).block(block), card_area);
    let keys_line = match &v.note {
        Some(n) => Line::from(Span::styled(n.clone(), Style::default().fg(t.error))),
        None => Line::from(Span::styled("h/l store  j/k  <cr> open  a add  e edit  F form  T tree  D dump  p pie  s stats  g gantt  q quit", dim())),
    };
    f.render_widget(Paragraph::new(keys_line), keys);
}

/// runs `cake --store <root> <args>` on the real terminal, then back; a
/// note when it could not start
fn suspend(term: &mut ratatui::DefaultTerminal, root: &Path, args: &[&str], note: &mut Option<String>) {
    if let Err(e) = tui::suspend(term, root, args) {
        *note = Some(format!("cake {}: {}", args.first().unwrap_or(&""), e));
    }
}

fn selectable(rows: &[Row], from: usize, down: bool) -> usize {
    let ok = |n: usize| rows.get(n).is_some_and(|r| r.store.is_some());
    let mut n = from;
    loop {
        if down {
            if n + 1 >= rows.len() {
                return if ok(from) { from } else { first(rows) };
            }
            n += 1;
        } else {
            if n == 0 {
                return if ok(from) { from } else { first(rows) };
            }
            n -= 1;
        }
        if ok(n) {
            return n;
        }
    }
}

fn first(rows: &[Row]) -> usize {
    rows.iter().position(|r| r.store.is_some()).unwrap_or(0)
}

pub fn run(root: &Path, user: &str) -> Result<(), Box<dyn Error>> {
    let mut srcs = load(root, user)?;
    // tab 0 is all, the nearest store is tab 1
    let mut v = View { tab: 1.min(srcs.len()), sel: 0, note: None, overlay: None };
    let mut term = ratatui::init();
    let result = (|| -> Result<(), Box<dyn Error>> {
        let mut total = totals(&srcs, user);
        let mut side = Side::new((v.tab > 0).then(|| v.tab - 1), &srcs, user);
        // the rows of the tab in `shown`, made again after a load and
        // every look at the disk (timers run)
        let mut list: Vec<Row> = vec![];
        let mut shown: Option<Option<usize>> = None;
        let mut last = std::time::Instant::now();
        let mut views = std::time::Instant::now();
        loop {
            let tab = (v.tab > 0).then(|| v.tab - 1);
            if shown != Some(tab) {
                list = rows(&srcs, tab, user);
                shown = Some(tab);
            }
            let rows = &list;
            if rows.get(v.sel).is_none_or(|r| r.store.is_none()) {
                v.sel = selectable(rows, v.sel, true);
            }
            term.draw(|f| paint(f, &srcs, &v, rows, &total, &side, user))?;
            if !event::poll(Duration::from_millis(500))? {
                // every 2 s a look at the disk: read again what changed,
                // and everything once a minute (time moves on)
                if last.elapsed() >= Duration::from_secs(2) {
                    if changed(&srcs) || views.elapsed() >= Duration::from_secs(60) {
                        srcs = load(root, user)?;
                        total = totals(&srcs, user);
                        if let Some(o) = v.overlay.as_mut() {
                            o.refresh(&srcs, user);
                        }
                        side.refresh(&srcs, user);
                        views = std::time::Instant::now();
                    }
                    shown = None;
                    last = std::time::Instant::now();
                }
                continue;
            }
            let Event::Key(k) = event::read()? else { continue };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            v.note = None;
            let tabs = srcs.len() + 1;
            // h/l change the tab also under an overlay, which follows it
            let step = match k.code {
                KeyCode::Char('l') | KeyCode::Right | KeyCode::Tab => Some(1),
                KeyCode::Char('h') | KeyCode::Left | KeyCode::BackTab => Some(tabs - 1),
                _ => None,
            };
            if let (Some(step), true) = (step, v.overlay.is_some()) {
                v.tab = (v.tab + step) % tabs;
                let only = (v.tab > 0).then(|| v.tab - 1);
                let o = v.overlay.as_mut().unwrap();
                (o.only, o.zoom, o.sel) = (only, only, 0);
                o.refresh(&srcs, user);
                side.retab(only, &srcs, user);
                continue;
            }
            if let Some(o) = v.overlay.as_mut() {
                let count = if o.kind == Kind::Pie { o.slices(&srcs).len() } else { 0 };
                match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => {
                        // the pie on the main screen keeps what was chosen here
                        if o.kind == Kind::Pie {
                            (side.pie.measure, side.pie.period) = (o.measure, o.period);
                            side.pie.refresh(&srcs, user);
                        }
                        v.overlay = None;
                    }
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                    KeyCode::Char('d') => {
                        // the gantt has a day and a week
                        o.period = match (o.kind, o.period) {
                            (Kind::Gantt, Period::Day) => Period::Week,
                            (Kind::Gantt, _) => Period::Day,
                            (_, p) => p.next(),
                        };
                        o.refresh(&srcs, user);
                    }
                    KeyCode::Char('v') if o.kind == Kind::Gantt => {
                        o.view = (o.view + 1) % 4;
                        o.sel = 0;
                        o.refresh(&srcs, user);
                    }
                    KeyCode::Char('g') => {
                        o.kind = Kind::Gantt;
                        if !matches!(o.period, Period::Day | Period::Week) {
                            o.period = Period::Day;
                        }
                        o.refresh(&srcs, user);
                    }
                    // v: the next view, in every overlay
                    KeyCode::Char('v') if o.kind == Kind::Pie => o.measure = o.measure.next(),
                    KeyCode::Char('j') | KeyCode::Down if o.kind == Kind::Stats => o.sel = (o.sel + 1).min(80),
                    KeyCode::Char('j') | KeyCode::Down if o.kind == Kind::Gantt => {
                        let n = if o.view == 2 { o.lanes.len() } else { o.plans.iter().map(|b| b.plan.len()).sum() };
                        o.sel = (o.sel + 1).min(n.saturating_sub(1));
                    }
                    // items: open the tree on it, or edit it
                    KeyCode::Enter | KeyCode::Char('e') if o.kind == Kind::Gantt && (o.view == 2 || o.view == 3) => {
                        let picked = if o.view == 3 { path_selected(o) } else { o.lanes.get(o.sel).and_then(|l| l.bars.first().map(|b| (b.store, l.name.clone()))) };
                        if let Some((n, id)) = picked {
                            let args: Vec<&str> = if k.code == KeyCode::Enter { vec!["form", "all", "--at", &id] } else { vec!["edit", &id] };
                            suspend(&mut term, &srcs[n].root.clone(), &args, &mut v.note);
                            srcs = load(root, user)?;
                            shown = None;
                            if let Some(o) = v.overlay.as_mut() {
                                o.refresh(&srcs, user);
                            }
                        }
                        continue;
                    }
                    KeyCode::Char('j') | KeyCode::Down => o.sel = (o.sel + 1).min(count.saturating_sub(1)),
                    KeyCode::Char('k') | KeyCode::Up => o.sel = o.sel.saturating_sub(1),
                    KeyCode::Enter if o.kind == Kind::Pie && o.zoom.is_none() => {
                        let name = o.slices(&srcs).get(o.sel).map(|(n, _)| n.clone());
                        o.zoom = name.and_then(|n| srcs.iter().position(|s| s.name == n));
                        o.sel = 0;
                    }
                    KeyCode::Backspace if o.only.is_none() => (o.zoom, o.sel) = (None, 0),
                    // each view computes only what it shows
                    KeyCode::Char('p') => {
                        o.kind = Kind::Pie;
                        o.refresh(&srcs, user);
                    }
                    KeyCode::Char('s') => {
                        o.kind = Kind::Stats;
                        o.refresh(&srcs, user);
                    }
                    _ => (),
                }
                continue;
            }
            let tabs = srcs.len() + 1;
            match k.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                KeyCode::Char('l') | KeyCode::Right | KeyCode::Tab | KeyCode::Char('h') | KeyCode::Left | KeyCode::BackTab => {
                    let step = if matches!(k.code, KeyCode::Char('l') | KeyCode::Right | KeyCode::Tab) { 1 } else { tabs - 1 };
                    (v.tab, v.sel) = ((v.tab + step) % tabs, 0);
                    side.retab((v.tab > 0).then(|| v.tab - 1), &srcs, user);
                }
                KeyCode::Char('j') | KeyCode::Down => v.sel = selectable(rows, v.sel, true),
                KeyCode::Char('k') | KeyCode::Up => v.sel = selectable(rows, v.sel, false),
                KeyCode::Enter => match rows.get(v.sel).and_then(|r| r.store.zip(r.module)) {
                    Some((n, m)) => {
                        suspend(&mut term, &srcs[n].root.clone(), &["form", m.name()], &mut v.note);
                        srcs = load(root, user)?;
                            shown = None;
                        total = totals(&srcs, user);
                    }
                    None => v.note = Some("<cr>: focus lines only".into()),
                },
                KeyCode::Char('e') => match rows.get(v.sel).and_then(|r| r.store.zip(r.id.clone())) {
                    Some((n, id)) => {
                        suspend(&mut term, &srcs[n].root.clone(), &["edit", &id], &mut v.note);
                        srcs = load(root, user)?;
                            shown = None;
                    }
                    None => v.note = Some("no item on this line".into()),
                },
                KeyCode::Char('a') => {
                    // into the inbox of this tab's store (all: the nearest)
                    let n = tab.unwrap_or(0);
                    suspend(&mut term, &srcs[n].root.clone(), &["add"], &mut v.note);
                    srcs = load(root, user)?;
                            shown = None;
                }
                KeyCode::Char('p') => v.overlay = Some(Overlay::new(Kind::Pie, &srcs, user, tab)),
                KeyCode::Char('s') => v.overlay = Some(Overlay::new(Kind::Stats, &srcs, user, tab)),
                KeyCode::Char('g') => v.overlay = Some(Overlay::new(Kind::Gantt, &srcs, user, tab)),
                // the form: what waits (F), the whole tree (T), a dump (D)
                KeyCode::Char(c @ ('F' | 'T' | 'D')) => {
                    let n = tab.unwrap_or(0);
                    let args: &[&str] = match c {
                        'F' => &["form", "news", "inbox", "answer", "review"],
                        'T' => &["form", "all"],
                        // the new ideas right after, to sort and change
                        _ => &["form", "dump", "inbox"],
                    };
                    suspend(&mut term, &srcs[n].root.clone(), args, &mut v.note);
                    srcs = load(root, user)?;
                            shown = None;
                    total = totals(&srcs, user);
                    side.refresh(&srcs, user);
                }
                _ => (),
            }
        }
    })();
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(name: &str, items: Vec<Item>) -> Loaded {
        let mut store = Store::new(Path::new("/definitely/does/not/exist/cake-dash-test")).unwrap();
        for i in items {
            store.add(i);
        }
        Loaded::new(0, name.into(), PathBuf::from("/nonexistent"), store, StoreConfig::default(), "jul")
    }

    fn task(id: &str, who: &str) -> Item {
        let mut i = Item::new(id.into(), vec![], None, vec![]);
        i.set_content(format!("# {}\n", id));
        i.set_status(Status::Task);
        i.set_assignee(Some(who.into()));
        i
    }

    fn text(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| r.line.to_string()).collect()
    }

    #[test]
    fn focus_puts_blocking_answers_first_and_the_queue_lists_agent_work() {
        style::init("unicode");
        let mut work = task("work", "claude-code");
        work.set_blocked_by(vec!["ask".into()]);
        let mut review = task("done-ish", "claude-code");
        review.set_status(Status::Review);
        let s = src("cake", vec![work, task("ask", "jul"), review, task("next", "ai"), task("mine", "jul")]);
        let rows = rows(&[s], Some(0), "jul");
        let t = text(&rows);
        let at = |needle: &str| t.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{} not in {:#?}", needle, t));
        assert!(at("answer(s) block") < at("1 review(s)"));
        assert!(at("1 review(s)") < at("ai queue"));
        assert!(at("ai queue") < at("○ next"), "ready agent task in the queue");
        assert!(!t.iter().any(|l| l.contains("○ work")), "blocked work waits");
        assert!(at("○ mine") < at("ai queue"), "own ready task in the focus");
        assert_eq!(rows[at("answer(s) block")].module, Some(Module::Answer));
    }

    #[test]
    fn the_all_tab_prefixes_lines_with_the_store() {
        style::init("unicode");
        let a = src("cake", vec![task("one", "ai")]);
        let b = src("habitats", vec![task("two", "ai")]);
        let t = text(&rows(&[a, b], None, "jul"));
        assert!(t.iter().any(|l| l.contains("cake") && l.contains("one")));
        assert!(t.iter().any(|l| l.contains("habitats") && l.contains("two")));
    }

    #[test]
    fn a_store_is_read_again_only_after_a_change_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("items")).unwrap();
        let mut s = src("cake", vec![]);
        s.root = dir.path().to_path_buf();
        s.stamp = stamp(&s.root);
        let srcs = vec![s];
        assert!(!changed(&srcs));
        std::fs::write(dir.path().join("items/new.md"), "# new\n").unwrap();
        assert!(changed(&srcs), "a new item");
    }

    #[test]
    fn selection_skips_headings() {
        style::init("unicode");
        let rows = rows(&[src("cake", vec![task("a", "ai"), task("b", "ai")])], Some(0), "jul");
        let a = first(&rows);
        let b = selectable(&rows, a, true);
        assert!(rows[a].store.is_some() && rows[b].store.is_some() && b > a);
        assert_eq!(selectable(&rows, b, true), b, "stays on the last");
    }

    #[test]
    fn the_path_view_shows_every_target_as_a_block_with_its_markers() {
        style::init("unicode");
        let now = util::timestamp();
        let day = |d: i64| util::format_timestamp(now + d * 86400)[..10].to_string();
        let mut goal = Item::new("g".into(), vec![], None, vec!["goal".into()]);
        goal.set_content("# Paper\n".into());
        goal.set_deadline(Some(day(10))).unwrap();
        goal.set_due(Some(day(5))).unwrap();
        let mut work = task("write", "jul");
        work.set_parent(Some("g".into()));
        work.set_estimate(Some("2h".into())).unwrap();
        let mut reg = task("register", "jul");
        reg.set_parent(Some("g".into()));
        reg.set_estimate(Some("1h".into())).unwrap();
        reg.set_deadline(Some(day(3))).unwrap();
        let mut lone = task("lone", "ai");
        lone.set_estimate(Some("1h".into())).unwrap();
        lone.set_due(Some(day(2))).unwrap();
        let srcs = vec![src("phd", vec![goal, work, reg, lone])];
        let mut o = Overlay::new(Kind::Gantt, &srcs, "jul", Some(0));
        o.view = 3;
        o.refresh(&srcs, "jul");
        let lines = path_lines(&srcs, &o.plans, 100, now, None);
        let t: Vec<String> = lines.iter().map(|(l, _)| l.to_string()).collect();
        let at = |needle: &str| t.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{} not in {:#?}", needle, t));
        assert!(at("lone ·") < at("Paper ·"), "by date: the lone due first");
        assert!(t[at("Paper ·")].contains("deadline") && t[at("Paper ·")].contains("due") && t[at("Paper ·")].contains("spare"), "{:#?}", t);
        let rows: Vec<&String> = t.iter().skip(at("Paper ·") + 1).take(2).collect();
        assert!(rows.iter().any(|r| r.starts_with("register")) && rows.iter().any(|r| r.starts_with("write")), "{:#?}", t);
        assert!(rows.iter().all(|r| r.contains('│') && r.contains('╎')), "the goal's deadline and due cross its rows: {:#?}", t);
        assert!(t.iter().any(|l| l.starts_with("lone") && l.contains('✓')), "the agent task's review step: {:#?}", t);
        assert_eq!(t.iter().filter(|l| l.contains("Paper ·")).count(), 1, "register is a marker inside, no block");
        // j past the lone block's two rows (work, review) lands in the goal's block
        o.sel = 2;
        let (n, id) = path_selected(&o).unwrap();
        assert!(id == "register" || id == "write", "{}", id);
        let lines = path_lines(&srcs, &o.plans, 100, now, Some(o.sel));
        let marked: Vec<&Option<(usize, String)>> = lines.iter().filter(|(l, _)| l.spans.first().is_some_and(|s| s.style.add_modifier.contains(Modifier::REVERSED))).map(|(_, i)| i).collect();
        assert_eq!(marked, [&Some((n, id.clone()))], "one marked row, the selected item");
        let (title, _) = card(&srcs, &Row { store: Some(n), id: Some(id.clone()), module: None, line: Line::default() }, 60);
        assert!(title.contains(&id), "the card is the selected item: {}", title);
    }

    #[test]
    fn pie_slices_are_stores_or_a_stores_goals_largest_first() {
        let mut goal = Item::new("g".into(), vec![], None, vec!["goal".into()]);
        goal.set_content("# g\n".into());
        let mut a = task("a", "ai");
        a.set_status(Status::Done);
        let mut b = task("b", "ai");
        b.set_status(Status::Done);
        b.set_parent(Some("g".into()));
        let srcs = vec![src("small", vec![task("x", "ai")]), src("big", vec![goal, a, b])];
        let mut o = Overlay::new(Kind::Pie, &srcs, "jul", None);
        o.measure = Measure::Done;
        assert_eq!(o.slices(&srcs), vec![("big".to_string(), 2.0)], "empty stores have no slice");
        o.zoom = Some(1);
        let mut names: Vec<String> = o.slices(&srcs).into_iter().map(|(n, _)| n).collect();
        names.sort();
        assert_eq!(names, ["g", "other"]);
    }
}
