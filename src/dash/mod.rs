//! the dashboard on bare `cake`: one tab per store (and `all`), what runs,
//! where to put your focus next (what unblocks agents first) and what the
//! agents do next; a card for the selected line; <cr> opens the form on
//! that module and store, back here afterwards. Looks for changes on disk every 2 s.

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

mod card;
mod gantt_view;
mod pie;
mod rows;
mod stats_view;

use card::card;
use gantt_view::{paint_gantt, paint_strip, path_blocks, Gantt, GanttView, PathBlock};
use pie::{paint_pie, palette, Pie};
#[cfg(test)]
use pie::Measure;
use rows::{find_rows, rows, Row};
use stats_view::{paint_stats, Stats};

/// ai queue lines per store
const QUEUE: usize = 5;
/// own tasks in the focus list per store
const OWN: usize = 3;

/// a known store as the dashboard read it
struct Loaded {
    name: String,
    /// you in this store
    user: String,
    root: PathBuf,
    store: Store,
    config: StoreConfig,
    /// the store's `max_review`, else yours
    max_review: i64,
    /// items and session log on disk when it was read
    stamp: (Stamp, Stamp),
    /// the targets view's blocks, from one schedule of the store
    blocks: Vec<PathBlock>,
}

impl Loaded {
    /// store number `n` of the list
    fn new(n: usize, name: String, root: PathBuf, store: Store, config: StoreConfig, max_review: i64, user: &str) -> Loaded {
        let blocks = path_blocks(n, &store, user, util::timestamp(), max_review);
        Loaded { stamp: stamp(&root), user: user.to_string(), name, root, store, config, max_review, blocks }
    }
}

fn stamp(root: &Path) -> (Stamp, Stamp) {
    (disk_stamp(&root.join("items")), disk_stamp(&root.join("log")))
}

/// all known stores, `here` first (also when it is not registered)
fn load(here: &Path, config: &Config) -> Result<Vec<Loaded>, Box<dyn Error>> {
    crate::stores::here_first(here, true)
        .into_iter()
        .enumerate()
        .map(|(n, (name, root))| {
            // stamped before reading: a change meanwhile shows at the next look
            let at = stamp(&root);
            let (mut store, user, sc) = (Store::new_except(&root, &[])?, config.user(&root), Config::store(&root).unwrap_or_default());
            let max_review = sc.max_review.unwrap_or(config.max_review);
            store.include_archive();
            Ok(Loaded { stamp: at, ..Loaded::new(n, name, root, store, sc, max_review, &user) })
        })
        .collect()
}

/// the stores changed on disk since they were read
fn changed(srcs: &[Loaded]) -> bool {
    srcs.iter().any(|s| stamp(&s.root) != s.stamp)
}

/// the lines of each store's log in [from, to]
fn within(logs: &[Vec<LogLine>], from: i64, to: i64) -> Vec<Vec<LogLine>> {
    logs.iter().map(|l| l.iter().filter(|l| l.start <= to && l.end >= from).cloned().collect()).collect()
}

/// this work day across all stores (from the first activity after a
/// pause of 5 h): "since 08:10 · 5:20 you · 1:10 agents · 1.2M tok · 40 g"
fn totals(srcs: &[Loaded]) -> String {
    let now = util::timestamp();
    let logs: Vec<Vec<crate::log::Line>> = srcs.iter().map(|s| crate::log::read(&s.root, now - 3 * 86400, now)).collect();
    let spans: Vec<(i64, i64)> = srcs.iter().zip(&logs).flat_map(|(s, l)| stats::activity(&s.store, l)).collect();
    let from = stats::workday_start(spans, now);
    if from >= now {
        return "a new day: nothing yet".into();
    }
    let mut n = stats::Numbers::default();
    for (s, l) in srcs.iter().zip(&logs) {
        n.add(&stats::window(&s.store, l, &s.user, from, now));
    }
    let since = chrono::TimeZone::timestamp_opt(&chrono::Local, from, 0).single().map_or(String::new(), |t| t.format("%H:%M").to_string());
    let sums: String = stats::shown().iter().map(|c| format!(" · {} {}", stats::human(n.sum(c)), c)).collect();
    format!("since {} · {} you · {} agents{}{}", since, hm(n.you), hm(n.agents), others(&n), sums)
}

/// " · others 1h20" where other people work
fn others(n: &stats::Numbers) -> String {
    if n.others > 0 { format!(" · {} others", hm(n.others)) } else { String::new() }
}

/// what every overlay view shares
#[derive(Clone, Copy)]
struct Scope {
    /// the store of the tab the overlay opened on (None: the all tab)
    only: Option<usize>,
    period: Period,
}

impl Scope {
    /// the stores shown: the tab's or all
    fn picked(&self, stores: usize) -> Vec<usize> {
        self.only.map_or((0..stores).collect(), |n| vec![n])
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

    /// where the log lines for the period's numbers start
    fn stats_from(&self, now: i64) -> i64 {
        self.period.range(now).0.min(self.gantt_from(now))
    }

    /// the numbers of every store for the period
    fn stats(&self, srcs: &[Loaded], logs: &[Vec<LogLine>], now: i64) -> Vec<stats::StoreStats> {
        let logs = within(logs, self.stats_from(now), now);
        srcs.iter().zip(&logs).map(|(s, l)| stats::of_store(&s.store, l, &s.user, self.period, now, None)).collect()
    }
}

/// a full-screen overlay over the list and the card (the tabs stay)
enum Overlay {
    Pie(Pie),
    Stats(Stats),
    Gantt(Gantt),
}

/// what a key in an overlay asks of the dashboard
enum Then {
    Stay,
    /// back to the main screen
    Close,
    Quit,
    /// `cake --store <store n> <args>` on the terminal, then read again
    Run(usize, Vec<String>),
}

impl Overlay {
    /// on a store's tab the overlay shows that store (its items), on the all
    /// tab every store; `kind` is the key that opens it: p, s or g
    fn new(kind: char, srcs: &[Loaded], only: Option<usize>) -> Overlay {
        let scope = Scope { only, period: Period::Day };
        let mut o = Overlay::of(kind, scope, 0);
        o.refresh(srcs);
        o
    }

    /// the view of key `kind` with `scope` and the cursor at `sel`, nothing computed yet
    fn of(kind: char, scope: Scope, sel: usize) -> Overlay {
        match kind {
            'p' => Overlay::Pie(Pie::new(scope, sel)),
            's' => Overlay::Stats(Stats { scope, scroll: sel, stats: vec![], logs: vec![] }),
            _ => Overlay::Gantt(Gantt::new(scope, GanttView::Who, sel)),
        }
    }

    fn scope(&self) -> &Scope {
        match self {
            Overlay::Pie(p) => &p.scope,
            Overlay::Stats(s) => &s.scope,
            Overlay::Gantt(g) => &g.scope,
        }
    }

    fn sel(&mut self) -> &mut usize {
        match self {
            Overlay::Pie(p) => &mut p.sel,
            Overlay::Stats(s) => &mut s.scroll,
            Overlay::Gantt(g) => &mut g.sel,
        }
    }

    fn refresh(&mut self, srcs: &[Loaded]) {
        match self {
            Overlay::Pie(p) => p.refresh(srcs),
            Overlay::Stats(s) => s.refresh(srcs),
            Overlay::Gantt(g) => g.refresh(srcs),
        }
    }

    /// to another tab: its store, the cursor on top
    fn retab(&mut self, only: Option<usize>, srcs: &[Loaded]) {
        if let Overlay::Pie(p) = self {
            p.zoom = only;
            p.open.clear();
        }
        match self {
            Overlay::Pie(Pie { scope, .. }) | Overlay::Stats(Stats { scope, .. }) | Overlay::Gantt(Gantt { scope, .. }) => scope.only = only,
        }
        *self.sel() = 0;
        self.refresh(srcs);
    }

    fn paint(&self, f: &mut ratatui::Frame, area: Rect, srcs: &[Loaded]) {
        match self {
            Overlay::Pie(p) => paint_pie(f, area, srcs, p),
            Overlay::Stats(s) => paint_stats(f, area, srcs, &s.scope, &s.stats, Some(s)),
            Overlay::Gantt(g) => paint_gantt(f, area, srcs, g),
        }
    }

    /// the key line
    fn keys(&self) -> &'static str {
        match self {
            Overlay::Pie(_) => "v measure  d period  j/k slice  <cr> open  <bs> back  s stats  g gantt  q back",
            Overlay::Stats(_) => "d period  j/k scroll  p pie  g gantt  q back",
            Overlay::Gantt(_) => "v view  d period  j/k row  <cr> tree  e edit  p pie  s stats  q back",
        }
    }

    fn key(&mut self, k: ratatui::crossterm::event::KeyEvent, srcs: &[Loaded]) -> Then {
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => return Then::Close,
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Then::Quit,
            KeyCode::Char('d') => {
                match self {
                    // the gantt has a day and a week
                    Overlay::Gantt(g) => g.scope.period = if g.scope.period == Period::Day { Period::Week } else { Period::Day },
                    Overlay::Pie(Pie { scope, .. }) | Overlay::Stats(Stats { scope, .. }) => scope.period = scope.period.next(),
                }
                self.refresh(srcs);
            }
            // p, s, g: another view of the same scope, the cursor kept
            KeyCode::Char(c @ ('p' | 's' | 'g')) => {
                let mut scope = *self.scope();
                let same = matches!((&*self, c), (Overlay::Pie(_), 'p') | (Overlay::Stats(_), 's') | (Overlay::Gantt(_), 'g'));
                if c == 'g' && !matches!(scope.period, Period::Day | Period::Week) {
                    scope.period = Period::Day;
                }
                if !same {
                    let sel = *self.sel();
                    *self = Overlay::of(c, scope, sel);
                } else if let Overlay::Gantt(g) = self {
                    g.scope = scope;
                }
                self.refresh(srcs);
            }
            KeyCode::Char('k') | KeyCode::Up => *self.sel() = self.sel().saturating_sub(1),
            KeyCode::Backspace => {
                let moved = match self {
                    Overlay::Pie(p) => p.back(srcs),
                    _ => self.scope().only.is_none(),
                };
                if moved {
                    *self.sel() = 0;
                }
            }
            _ => {
                return match self {
                    Overlay::Pie(p) => {
                        p.key(k.code, srcs);
                        Then::Stay
                    }
                    Overlay::Stats(s) => {
                        if matches!(k.code, KeyCode::Char('j') | KeyCode::Down) {
                            s.scroll = (s.scroll + 1).min(80);
                        }
                        Then::Stay
                    }
                    Overlay::Gantt(g) => g.key(k.code, srcs),
                }
            }
        }
        Then::Stay
    }
}

/// what the main screen shows beside the lists on wider terminals,
/// for the open tab
struct Side {
    /// the pie of this week
    pie: Pie,
    /// who-gantt of the last 24 h
    who: Gantt,
    /// one gantt line per store, last 24 h
    stores: Gantt,
    /// the stats line: the last 7 days per day, their numbers, and the
    /// store numbers (review, overdue, streak)
    days: Vec<i64>,
    last7: stats::Numbers,
    now: Vec<stats::StoreStats>,
}

impl Side {
    fn new(only: Option<usize>, srcs: &[Loaded]) -> Side {
        let scope = Scope { only, period: Period::Day };
        let pie = Pie::new(Scope { period: Period::Days7, ..scope }, 0);
        let (who, stores) = (Gantt::new(scope, GanttView::Who, 0), Gantt::new(scope, GanttView::Stores, 0));
        let mut side = Side { pie, who, stores, days: vec![], last7: Default::default(), now: vec![] };
        side.refresh(srcs);
        side
    }

    fn retab(&mut self, only: Option<usize>, srcs: &[Loaded]) {
        *self = Side::new(only, srcs);
    }

    /// the session logs read once for all three views and the stats line
    fn refresh(&mut self, srcs: &[Loaded]) {
        let now = util::timestamp();
        let since = [self.pie.scope.stats_from(now), self.who.scope.stats_from(now), self.stores.scope.stats_from(now), now - 8 * 86400].into_iter().min().unwrap_or(now);
        let logs: Vec<Vec<LogLine>> = srcs.iter().map(|s| crate::log::read(&s.root, since, now)).collect();
        self.pie.refresh_with(srcs, &logs, now);
        self.who.refresh_with(srcs, &logs, now);
        self.stores.refresh_with(srcs, &logs, now);
        let picked = self.pie.scope.picked(srcs.len());
        self.days = vec![0; 7];
        self.last7 = Default::default();
        let week = within(&logs, now - 8 * 86400, now);
        for n in &picked {
            let log = &week[*n];
            for (k, d) in stats::days(&srcs[*n].store, log, &srcs[*n].user, 7, now).into_iter().enumerate() {
                self.days[k] += d;
            }
            self.last7.add(&stats::window(&srcs[*n].store, log, &srcs[*n].user, now - 7 * 86400, now));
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
                format!("  you {} · agents {}{} · done {} · streak {} d · review {} · ", hm(n.you), hm(n.agents), others(n), n.done, streak, review),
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
    /// `/`: the list shows what matches
    find: Option<Find>,
}

/// a find on the dashboard: typed into the prompt, then its results
#[derive(Debug, Default, PartialEq)]
struct Find {
    query: String,
    /// keys go into the query; else to the results
    typing: bool,
}

/// what a key does to a find
#[derive(Debug, PartialEq)]
enum FindKey {
    /// the query changed: rows again, the first one selected
    Query,
    /// move the selection
    Down,
    Up,
    /// <cr> on the results: the selected item in the form's tree
    Open,
    /// <esc>: the dashboard as before
    Close,
    Quit,
    /// nothing for the find: as on the dashboard
    Pass,
    /// handled, nothing else to do
    Done,
}

impl Find {
    /// `k` while typing or on the results
    fn key(&mut self, k: ratatui::crossterm::event::KeyEvent) -> FindKey {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if !self.typing {
            return match k.code {
                KeyCode::Esc => FindKey::Close,
                KeyCode::Enter => FindKey::Open,
                KeyCode::Char('/') => {
                    self.typing = true;
                    FindKey::Done
                }
                _ => FindKey::Pass,
            };
        }
        match k.code {
            KeyCode::Esc => FindKey::Close,
            KeyCode::Enter => {
                self.typing = false;
                FindKey::Done
            }
            KeyCode::Down => FindKey::Down,
            KeyCode::Up => FindKey::Up,
            KeyCode::Char('c') if ctrl => FindKey::Quit,
            KeyCode::Char('u') if ctrl => {
                self.query.clear();
                FindKey::Query
            }
            KeyCode::Char('w') if ctrl => {
                let kept = self.query.trim_end().len();
                let cut = self.query[..kept].rfind(' ').map_or(0, |i| i + 1);
                self.query.truncate(cut);
                FindKey::Query
            }
            KeyCode::Backspace => {
                self.query.pop();
                FindKey::Query
            }
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                FindKey::Query
            }
            _ => FindKey::Done,
        }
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
        // pie, the who-gantt as tall as its lanes, the stats per item below
        let lanes = side.who.lanes.iter().filter(|l| !l.bars.is_empty()).count() as u16;
        let [pie, gantt, table] = Layout::vertical([Constraint::Length(12), Constraint::Length(lanes.max(1) + 7), Constraint::Fill(1)]).areas(r);
        paint_pie(f, pie, srcs, &side.pie);
        paint_gantt(f, gantt, srcs, &side.who);
        if table.height >= 5 {
            paint_stats(f, table, srcs, &side.pie.scope, &side.pie.stats, None);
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
        o.paint(f, body, srcs);
        f.render_widget(Paragraph::new(Line::from(Span::styled(o.keys(), dim()))), keys);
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
    // typing a find: the prompt like vim's, its keys on the right
    if let Some(find) = v.find.as_ref().filter(|f| f.typing) {
        let help = "↓/↑ pick  <cr> keep  <esc> cancel";
        let used = 1 + find.query.chars().count();
        let room = (keys.width as usize).saturating_sub(used + 2);
        let line = Line::from(vec![
            Span::styled("/", Style::default().fg(t.hint)),
            Span::raw(find.query.clone()),
            Span::styled(format!("{:>w$}", cut(help, room), w = room + 2), dim()),
        ]);
        f.render_widget(Paragraph::new(line), keys);
        let x = ratatui::text::Span::raw(format!("/{}", find.query)).width() as u16;
        f.set_cursor_position((keys.x + x.min(keys.width.saturating_sub(1)), keys.y));
        return;
    }
    let help = if v.find.is_some() {
        "j/k  <cr> tree  e edit  / search  h/l store  <esc> close"
    } else {
        "h/l store  j/k  <cr> open  / find  a add  e edit  F form  T tree  D dump  p pie  s stats  g gantt  q quit"
    };
    let keys_line = match &v.note {
        Some(n) => Line::from(Span::styled(n.clone(), Style::default().fg(t.error))),
        None => Line::from(Span::styled(help, dim())),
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

pub fn run(root: &Path, config: &Config) -> Result<(), Box<dyn Error>> {
    let user = &config.user(root);
    let mut srcs = load(root, config)?;
    // tab 0 is all, the nearest store is tab 1
    let mut v = View { tab: 1.min(srcs.len()), sel: 0, note: None, overlay: None, find: None };
    let mut term = ratatui::init();
    let result = (|| -> Result<(), Box<dyn Error>> {
        let mut total = totals(&srcs);
        let mut side = Side::new((v.tab > 0).then(|| v.tab - 1), &srcs);
        // the rows of the tab in `shown`, made again after a load and
        // every look at the disk (timers run)
        let mut list: Vec<Row> = vec![];
        let mut shown: Option<Option<usize>> = None;
        let mut last = std::time::Instant::now();
        let mut views = std::time::Instant::now();
        loop {
            let tab = (v.tab > 0).then(|| v.tab - 1);
            if shown != Some(tab) {
                list = match &v.find {
                    Some(f) => find_rows(&srcs, tab, &f.query),
                    None => rows(&srcs, tab),
                };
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
                        srcs = load(root, config)?;
                        total = totals(&srcs);
                        if let Some(o) = v.overlay.as_mut() {
                            o.refresh(&srcs);
                        }
                        side.refresh(&srcs);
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
            if let Some(f) = v.find.as_mut().filter(|_| v.overlay.is_none()) {
                match f.key(k) {
                    FindKey::Query => {
                        (v.sel, shown) = (0, None);
                        continue;
                    }
                    FindKey::Down => {
                        v.sel = selectable(rows, v.sel, true);
                        continue;
                    }
                    FindKey::Up => {
                        v.sel = selectable(rows, v.sel, false);
                        continue;
                    }
                    FindKey::Open => {
                        match rows.get(v.sel).and_then(|r| r.store.zip(r.id.clone())) {
                            Some((n, id)) => {
                                suspend(&mut term, &srcs[n].root.clone(), &["form", "all", "--at", &id], &mut v.note);
                                srcs = load(root, config)?;
                                total = totals(&srcs);
                                side.refresh(&srcs);
                                shown = None;
                            }
                            None => v.note = Some("no item on this line".into()),
                        }
                        continue;
                    }
                    FindKey::Close => {
                        (v.find, v.sel, shown) = (None, 0, None);
                        continue;
                    }
                    FindKey::Quit => return Ok(()),
                    FindKey::Done => continue,
                    FindKey::Pass => (),
                }
            }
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
                if let Some(o) = v.overlay.as_mut() {
                    o.retab(only, &srcs);
                }
                side.retab(only, &srcs);
                continue;
            }
            if let Some(o) = v.overlay.as_mut() {
                match o.key(k, &srcs) {
                    Then::Stay => (),
                    Then::Quit => return Ok(()),
                    Then::Close => {
                        // the pie on the main screen keeps what was chosen here
                        if let Overlay::Pie(p) = o {
                            (side.pie.measure, side.pie.scope.period) = (p.measure, p.scope.period);
                            side.pie.refresh(&srcs);
                        }
                        v.overlay = None;
                    }
                    Then::Run(n, args) => {
                        let args: Vec<&str> = args.iter().map(String::as_str).collect();
                        suspend(&mut term, &srcs[n].root.clone(), &args, &mut v.note);
                        srcs = load(root, config)?;
                        shown = None;
                        if let Some(o) = v.overlay.as_mut() {
                            o.refresh(&srcs);
                        }
                    }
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
                    side.retab((v.tab > 0).then(|| v.tab - 1), &srcs);
                }
                KeyCode::Char('j') | KeyCode::Down => v.sel = selectable(rows, v.sel, true),
                KeyCode::Char('k') | KeyCode::Up => v.sel = selectable(rows, v.sel, false),
                KeyCode::Enter => match rows.get(v.sel).and_then(|r| r.store.zip(r.module)) {
                    Some((n, m)) => {
                        suspend(&mut term, &srcs[n].root.clone(), &["form", m.name()], &mut v.note);
                        srcs = load(root, config)?;
                            shown = None;
                        total = totals(&srcs);
                    }
                    None => v.note = Some("<cr>: focus lines only".into()),
                },
                KeyCode::Char('e') => match rows.get(v.sel).and_then(|r| r.store.zip(r.id.clone())) {
                    Some((n, id)) => {
                        suspend(&mut term, &srcs[n].root.clone(), &["edit", &id], &mut v.note);
                        srcs = load(root, config)?;
                            shown = None;
                    }
                    None => v.note = Some("no item on this line".into()),
                },
                KeyCode::Char('a') => {
                    // into the inbox of this tab's store (all: the nearest)
                    let n = tab.unwrap_or(0);
                    suspend(&mut term, &srcs[n].root.clone(), &["add"], &mut v.note);
                    srcs = load(root, config)?;
                            shown = None;
                }
                KeyCode::Char('/') => {
                    (v.find, v.sel, shown) = (Some(Find { query: String::new(), typing: true }), 0, None);
                }
                KeyCode::Char(c @ ('p' | 's' | 'g')) => v.overlay = Some(Overlay::new(c, &srcs, tab)),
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
                    srcs = load(root, config)?;
                            shown = None;
                    total = totals(&srcs);
                    side.refresh(&srcs);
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
    use gantt_view::{path_lines, path_selected};

    fn src(name: &str, items: Vec<Item>) -> Loaded {
        let mut store = Store::new(Path::new("/definitely/does/not/exist/cake-dash-test")).unwrap();
        for i in items {
            store.add(i);
        }
        Loaded::new(0, name.into(), PathBuf::from("/nonexistent"), store, StoreConfig::default(), -1, "jul")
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
        let rows = rows(&[s], Some(0));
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
    fn find_lists_matches_from_the_whole_store_best_first() {
        style::init("unicode");
        let mut lost = task("error-hints", "x");
        lost.set_content("# Error messages say what to do\n".into());
        lost.set_assignee(None);
        let s = src("cake", vec![task("other", "ai"), lost, task("edit-rename", "jul")]);
        let srcs = [s];
        let t = text(&find_rows(&srcs, Some(0), "errhint"));
        assert_eq!(t[0], "find  · 1 match");
        assert_eq!(t[1], "  Error messages say what to do  error-hints · task · -", "nobody assigned shows as -");
        let rows = find_rows(&srcs, Some(0), "errhint");
        assert_eq!((rows[1].store, rows[1].id.as_deref(), rows[1].module), (Some(0), Some("error-hints"), None));
        assert_eq!(text(&find_rows(&srcs, Some(0), ""))[1], "  type to find any item in cake");
        assert_eq!(text(&find_rows(&srcs, Some(0), "zzz "))[1], "  no match for \"zzz\"");
        assert!(find_rows(&srcs, Some(0), "zzz")[1].store.is_none(), "hint rows are not selectable");
        let all = text(&find_rows(&srcs, None, "other"));
        assert!(all[1].contains("cake") && all[1].contains("other"), "the all tab names the store: {:?}", all);
        assert_eq!(text(&find_rows(&srcs, None, ""))[1], "  type to find any item in all stores");
    }

    #[test]
    fn find_keys_type_then_keep_then_open() {
        use ratatui::crossterm::event::KeyEvent;
        let key = |c: KeyCode| KeyEvent::new(c, KeyModifiers::NONE);
        let ctrl = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let mut f = Find { query: String::new(), typing: true };
        for c in "err hint".chars() {
            assert_eq!(f.key(key(KeyCode::Char(c))), FindKey::Query);
        }
        assert_eq!(f.query, "err hint");
        assert_eq!(f.key(key(KeyCode::Char('j'))), FindKey::Query, "j is a letter while typing");
        assert_eq!(f.key(key(KeyCode::Backspace)), FindKey::Query);
        assert_eq!(f.key(ctrl('w')), FindKey::Query);
        assert_eq!(f.query, "err ", "<c-w> takes the last word");
        assert_eq!(f.key(key(KeyCode::Down)), FindKey::Down, "arrows pick while typing");
        assert_eq!(f.key(key(KeyCode::Enter)), FindKey::Done);
        assert!(!f.typing, "<cr> keeps the query, the results take the keys");
        assert_eq!(f.key(key(KeyCode::Char('j'))), FindKey::Pass, "j moves as on the dashboard");
        assert_eq!(f.key(key(KeyCode::Char('e'))), FindKey::Pass, "e edits as on the dashboard");
        assert_eq!(f.key(key(KeyCode::Enter)), FindKey::Open);
        assert_eq!(f.key(key(KeyCode::Char('/'))), FindKey::Done);
        assert!(f.typing && f.query == "err ", "/ edits the query again");
        assert_eq!(f.key(ctrl('u')), FindKey::Query);
        assert!(f.query.is_empty());
        assert_eq!(f.key(key(KeyCode::Esc)), FindKey::Close);
        assert_eq!(f.key(ctrl('c')), FindKey::Quit);
    }

    #[test]
    fn the_all_tab_prefixes_lines_with_the_store() {
        style::init("unicode");
        let a = src("cake", vec![task("one", "ai")]);
        let b = src("habitats", vec![task("two", "ai")]);
        let t = text(&rows(&[a, b], None));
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
    fn overlay_keys_switch_views_and_keep_the_scope() {
        use ratatui::crossterm::event::KeyEvent;
        style::init("unicode");
        let srcs = vec![src("cake", vec![task("a", "ai")])];
        let key = |o: &mut Overlay, c: char| o.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), &srcs);
        let mut o = Overlay::new('g', &srcs, Some(0));
        key(&mut o, 'd');
        assert!(matches!(&o, Overlay::Gantt(g) if g.scope.period == Period::Week), "the gantt has a day and a week");
        key(&mut o, 'p');
        assert!(matches!(&o, Overlay::Pie(p) if p.scope.period == Period::Week && p.scope.only == Some(0) && p.zoom == Some(0)));
        key(&mut o, 'd');
        key(&mut o, 'g');
        assert!(matches!(&o, Overlay::Gantt(g) if g.scope.period == Period::Day), "a month is no gantt period");
        key(&mut o, 'v');
        assert!(matches!(&o, Overlay::Gantt(g) if g.view == GanttView::Stores));
        assert!(matches!(key(&mut o, 'q'), Then::Close));
    }

    #[test]
    fn selection_skips_headings() {
        style::init("unicode");
        let rows = rows(&[src("cake", vec![task("a", "ai"), task("b", "ai")])], Some(0));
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
        let mut goal = task("g", "jul");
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
        let mut o = Gantt::new(Scope { only: Some(0), period: Period::Day }, GanttView::Targets, 0);
        o.refresh(&srcs);
        let lines = path_lines(&srcs, &o.plans, 100, now, None);
        let t: Vec<String> = lines.iter().map(|(l, _)| l.to_string()).collect();
        let at = |needle: &str| t.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{} not in {:#?}", needle, t));
        assert!(at("lone ·") < at("Paper ·"), "by date: the lone due first");
        assert!(t[at("Paper ·")].contains("deadline") && t[at("Paper ·")].contains("due") && t[at("Paper ·")].contains("spare"), "{:#?}", t);
        let rows: Vec<&String> = t.iter().skip(at("Paper ·") + 1).take(3).filter(|r| !r.starts_with("g ")).collect();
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
    fn pie_slices_are_stores_then_items_opened_level_by_level() {
        let mut top = Item::new("g".into(), vec![], None, vec![]);
        top.set_content("# g\n".into());
        let mut a = task("a", "ai");
        a.set_status(Status::Done);
        let mut b = task("b", "ai");
        b.set_status(Status::Done);
        b.set_parent(Some("plan".into()));
        let mut plan = task("plan", "ai");
        plan.set_parent(Some("g".into()));
        let srcs = vec![src("small", vec![task("x", "ai")]), src("big", vec![top, plan, a, b])];
        let mut o = Pie::new(Scope { only: None, period: Period::Day }, 0);
        o.refresh(&srcs);
        o.measure = Measure::Done;
        assert_eq!(o.slices(&srcs), vec![("big".to_string(), 2.0)], "empty stores have no slice");
        o.zoom = Some(1);
        let mut names: Vec<String> = o.slices(&srcs).into_iter().map(|(n, _)| n).collect();
        names.sort();
        assert_eq!(names, ["g", "other"]);
        let names = |o: &Pie| o.slices(&srcs).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        o.sel = names(&o).iter().position(|n| n == "g").unwrap();
        o.key(KeyCode::Enter, &srcs);
        assert_eq!((o.open.clone(), names(&o)), (vec!["g".to_string()], vec!["plan".to_string()]));
        o.key(KeyCode::Enter, &srcs);
        assert_eq!(names(&o), ["b"]);
        o.key(KeyCode::Enter, &srcs);
        assert_eq!(o.open, ["g", "plan"], "nothing in b to open");
        assert!(o.back(&srcs) && names(&o) == ["plan"] && o.back(&srcs) && o.open.is_empty());
        assert!(o.back(&srcs) && o.zoom.is_none() && !o.back(&srcs), "back to the stores");
    }
}
