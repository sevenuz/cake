//! who worked when: lanes of time bars for the dashboard's `g` overlay.
//! G1 lanes per session (you, each agent per store, packed so parallel
//! work gets its own lane, and what waited on you), G2 lanes per store
//! shaded by how many worked at once. Pure: stores and log lines come in,
//! styled lines go out.

use crate::item::{Item, Status};
use crate::log::Line as LogLine;
use crate::store::Store;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// working: chat, an agent's timer
    Solid,
    /// the user in the cake form or dashboard
    Light,
    /// an agent waits on the user (an open question)
    Wait,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub start: i64,
    pub end: i64,
    /// the store, for its color
    pub store: usize,
    pub fill: Fill,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub name: String,
    pub bars: Vec<Bar>,
    /// shaded by how many bars overlap (░▒▓█) instead of one block
    pub stacked: bool,
}

/// one store's input
pub struct Src<'a> {
    pub name: &'a str,
    pub store: &'a Store,
    pub log: &'a [LogLine],
}

fn overlaps(s: i64, e: i64, from: i64, to: i64) -> bool {
    s < to && e > from
}

/// spans of questions to the user that blocked other work: created until
/// answered (or now)
fn waits(store: &Store, user: &str, now: i64) -> Vec<(i64, i64)> {
    let items: Vec<&Item> = store.get().values().collect();
    items
        .iter()
        .filter(|q| q.assignee().is_some_and(|a| a == user))
        .filter(|q| items.iter().any(|o| o.blocked_by().contains(q.id())))
        .map(|q| (q.timestamp(), q.closed().unwrap_or(now)))
        .collect()
}

/// G1: you, the agents of each store (one lane, shaded by how many
/// sessions worked at once), and what waited on you
pub fn sessions(srcs: &[Src], user: &str, from: i64, to: i64) -> Vec<Lane> {
    let mut you = vec![];
    let mut out = vec![];
    let mut waited = vec![];
    for (n, s) in srcs.iter().enumerate() {
        for l in s.log.iter().filter(|l| l.who == user) {
            if let Some((a, b)) = l.span().filter(|(a, b)| overlaps(*a, *b, from, to)) {
                you.push(Bar { start: a, end: b, store: n, fill: if l.kind == "cake" { Fill::Light } else { Fill::Solid } });
            }
        }
        for i in s.store.get().values().filter(|i| i.assignee().is_some_and(|a| a == user)) {
            you.extend(i.intervals().into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)).map(|(a, b)| Bar { start: a, end: b, store: n, fill: Fill::Solid }));
        }
        // per session: several timers of one agent count once
        let ids: Vec<&str> = s.store.get().keys().map(String::as_str).collect();
        let agents: Vec<Bar> = crate::stats::agent_spans(s.store, &ids, s.log, user)
            .into_iter()
            .filter(|(_, a, b)| overlaps(*a, *b, from, to))
            .map(|(_, a, b)| Bar { start: a, end: b, store: n, fill: Fill::Solid })
            .collect();
        if !agents.is_empty() {
            out.push(Lane { name: format!("agents · {}", s.name), bars: agents, stacked: true });
        }
        waited.extend(waits(s.store, user, to).into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)).map(|(a, b)| Bar { start: a, end: b, store: n, fill: Fill::Wait }));
    }
    let mut lanes = vec![Lane { name: "you".into(), bars: you, stacked: false }];
    lanes.extend(out);
    if !waited.is_empty() {
        lanes.push(Lane { name: "waits on you".into(), bars: waited, stacked: false });
    }
    lanes
}

/// G3: one lane per item worked in [from, to]: its timers, and the
/// user's chat time on it (light), first started first
pub fn items(srcs: &[Src], user: &str, from: i64, to: i64) -> Vec<Lane> {
    let mut out: Vec<Lane> = vec![];
    for (n, s) in srcs.iter().enumerate() {
        let mut by_item: std::collections::BTreeMap<String, Vec<Bar>> = Default::default();
        for i in s.store.get().values() {
            for (a, b) in i.intervals().into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)) {
                by_item.entry(i.id().clone()).or_default().push(Bar { start: a, end: b, store: n, fill: Fill::Solid });
            }
        }
        for l in s.log.iter().filter(|l| l.who == user) {
            if let (Some(id), Some((a, b))) = (&l.item, l.span().filter(|(a, b)| overlaps(*a, *b, from, to))) {
                by_item.entry(id.clone()).or_default().push(Bar { start: a, end: b, store: n, fill: Fill::Light });
            }
        }
        out.extend(by_item.into_iter().map(|(name, bars)| Lane { name, bars, stacked: false }));
    }
    out.sort_by_key(|l| (l.bars.iter().map(|b| b.start).min().unwrap_or(0), l.name.clone()));
    out
}

/// G2: one lane per store with everything that ran there; render shades
/// it by how many bars overlap
pub fn stores(srcs: &[Src], user: &str, from: i64, to: i64) -> Vec<Lane> {
    let g1 = sessions(srcs, user, from, to);
    (0..srcs.len())
        .map(|n| Lane { name: srcs[n].name.to_string(), bars: g1.iter().flat_map(|l| l.bars.iter().filter(|b| b.store == n).cloned()).collect(), stacked: true })
        .collect()
}

/// (most at once, average at once while anyone worked, seconds agents
/// waited on the user)
pub fn summary(lanes: &[Lane], from: i64, to: i64) -> (usize, f64, i64) {
    let work: Vec<&Bar> = lanes.iter().flat_map(|l| &l.bars).filter(|b| b.fill != Fill::Wait).collect();
    let mut edges: Vec<(i64, i32)> = work.iter().flat_map(|b| [(b.start.max(from), 1), (b.end.min(to), -1)]).collect();
    edges.sort();
    let (mut cur, mut max, mut busy, mut weighted, mut last) = (0i32, 0i32, 0i64, 0i64, from);
    for (t, d) in edges {
        if cur > 0 {
            busy += t - last;
            weighted += (t - last) * cur as i64;
        }
        cur += d;
        max = max.max(cur);
        last = t;
    }
    let waited = lanes.iter().flat_map(|l| &l.bars).filter(|b| b.fill == Fill::Wait).map(|b| b.end.min(to) - b.start.max(from)).sum();
    (max as usize, if busy > 0 { weighted as f64 / busy as f64 } else { 0.0 }, waited)
}

/// the bars touching each of `width` columns of [from, to] (a short bar
/// still shows)
fn columns(bars: &[&Bar], from: i64, to: i64, width: usize) -> Vec<Vec<usize>> {
    let span = (to - from).max(1) as f64;
    let at = |c: usize| from + (c as f64 / width as f64 * span) as i64;
    (0..width)
        .map(|c| {
            let (s, e) = (at(c), at(c + 1));
            bars.iter().enumerate().filter(|(_, b)| b.start < e && b.end > s).map(|(n, _)| n).collect()
        })
        .collect()
}

/// the time axis: labels at round hours (or days) above the columns
pub fn axis(from: i64, to: i64, width: usize) -> String {
    let span = (to - from).max(1);
    let hour = 3600;
    let step = [hour, 2 * hour, 3 * hour, 6 * hour, 12 * hour, 24 * hour, 48 * hour]
        .into_iter()
        .find(|s| (span / s) as usize * 6 <= width)
        .unwrap_or(7 * 24 * hour);
    let mut out = vec![' '; width];
    let local = |t: i64| chrono::TimeZone::timestamp_opt(&chrono::Local, t, 0).single();
    let offset = local(from).map_or(0, |t| chrono::Offset::fix(t.offset()).local_minus_utc() as i64);
    let mut t = ((from + offset) / step + 1) * step - offset;
    while t < to {
        let c = ((t - from) as f64 / span as f64 * width as f64) as usize;
        // midnight gets the day when the axis spans days
        let label = local(t).map_or(String::new(), |d| {
            if step >= 24 * hour || (span > 24 * hour && chrono::Timelike::hour(&d) == 0) { d.format("%a %d").to_string() } else { d.format("%H").to_string() }
        });
        if c + label.len() <= width && out[c.saturating_sub(1)..c + label.len()].iter().all(|x| *x == ' ') {
            for (k, ch) in label.chars().enumerate() {
                out[c + k] = ch;
            }
        }
        t += step;
    }
    out.into_iter().collect()
}

/// a lane as `width` cells: G1 bars in their store's color, G2 (`shade`)
/// by how many at once
pub fn render(lane: &Lane, from: i64, to: i64, width: usize, colors: &[Color], shade: bool, ascii: bool) -> Line<'static> {
    let shade = shade || lane.stacked;
    let bars: Vec<&Bar> = lane.bars.iter().collect();
    let cols = columns(&bars, from, to, width);
    let (solid, light, wait) = if ascii { ('#', '+', '.') } else { ('█', '▒', '·') };
    let shades: Vec<char> = if ascii { vec!['.', ':', '+', '#'] } else { vec!['░', '▒', '▓', '█'] };
    let mut spans: Vec<Span<'static>> = vec![];
    for c in cols {
        let work: Vec<&&Bar> = c.iter().map(|n| &bars[*n]).filter(|b| b.fill != Fill::Wait).collect();
        let waits = c.iter().any(|n| bars[*n].fill == Fill::Wait);
        let (ch, color) = match work.first() {
            None if waits => (if shade { '⁚' } else { wait }, None),
            None => (' ', None),
            Some(b) if shade => (shades[(work.len() - 1).min(3)], Some(colors[b.store % colors.len()])),
            Some(b) => (if work.iter().all(|b| b.fill == Fill::Light) { light } else { solid }, Some(colors[b.store % colors.len()])),
        };
        let ch = if ascii && ch == '⁚' { ':' } else { ch };
        spans.push(match color {
            Some(c) => Span::styled(ch.to_string(), Style::default().fg(c)),
            None => Span::raw(ch.to_string()),
        });
    }
    Line::from(spans)
}

/// what a row of the critical path view is
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// a task's own work
    Work,
    /// the owner checks an agent's task (in the user's lane)
    Review,
    /// a question to the user: waiting for the answer, no lane
    Question,
    /// a task with work children: from its first child to its last
    Plan,
}

/// a scheduled row: an open task (or its review step) from now on
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub step: Step,
    /// "you", or the agent or person doing it
    pub lane: String,
    pub on_path: bool,
    /// the duration is a guess (no estimate)
    pub guess: bool,
}

/// one job of the store-wide schedule; a review step has the key `<id>#review`
#[derive(Clone, Debug)]
struct Job {
    id: String,
    step: Step,
    lane: String,
    guess: bool,
    start: i64,
    end: i64,
    /// the job whose end decided the start (blocker, lane, review slot)
    before: Option<String>,
}

fn median(mut v: Vec<i64>) -> Option<i64> {
    v.sort();
    v.get(v.len() / 2).copied()
}

/// the store-wide plan from `now`: the user (and unassigned tasks) one
/// task at a time, other assignees (agents) in parallel, at most
/// `max_review` of them (-1: no limit) running or waiting for review; an
/// agent task of the user's ends with a review step in the user's lane.
/// Order in a lane: the nearest target date first, then score.
fn schedule(store: &Store, user: &str, now: i64, max_review: i64) -> std::collections::HashMap<String, Job> {
    use std::collections::{HashMap, HashSet};
    let items = store.get();
    let mine = |who: Option<&String>| who.is_none_or(|w| w == user);
    // a question: the user's task that blocks someone else's (an agent's) task
    let question = |i: &Item| i.assignee().is_some_and(|a| a == user) && items.values().any(|o| !mine(o.assignee()) && o.blocked_by().iter().any(|b| b == i.id()));
    // history: how long the user takes to answer and to review
    let answer = median(items.values().filter(|i| i.status() == Some(Status::Done) && question(i)).filter_map(|i| i.closed().map(|c| c - i.timestamp())).filter(|d| *d >= 60).collect()).unwrap_or(86400);
    let review = median(
        items
            .values()
            .filter(|i| i.status() == Some(Status::Done) && !mine(i.assignee()) && mine(i.owner()))
            .filter_map(|i| Some(i.closed()? - i.intervals().last()?.1))
            .filter(|d| *d >= 60)
            .collect(),
    )
    .unwrap_or(900);
    // open work: tasks with a status (not inbox), plans apart
    let work = |i: &Item| matches!(i.status(), Some(Status::Task | Status::Doing | Status::Review));
    let kids = |id: &str| -> Vec<String> { items.get(id).map_or(vec![], |i| i.children().iter().filter(|c| !i.blocked_by().contains(c)).filter(|c| items.get(*c).is_some_and(|c| work(c))).cloned().collect()) };
    let plans: HashSet<String> = items.values().filter(|i| work(i) && !kids(i.id()).is_empty()).map(|i| i.id().clone()).collect();
    // the jobs that wait for an id: its leaves (a plan), else its last step
    fn leaves(id: &str, plans: &HashSet<String>, kids: &dyn Fn(&str) -> Vec<String>, out: &mut Vec<String>, depth: usize) {
        if plans.contains(id) && depth < 64 {
            for c in kids(id) {
                leaves(&c, plans, kids, out, depth + 1);
            }
        } else {
            out.push(id.to_string());
        }
    }
    let target_date = |i: &Item| -> i64 {
        let mut cur = Some(i);
        let mut depth = 0;
        while let Some(c) = cur.filter(|_| depth < 64) {
            let d = [c.deadline(), c.due()].into_iter().flatten().filter_map(|d| crate::util::date_timestamp(d)).min();
            if let Some(d) = d {
                return d;
            }
            cur = c.parents().first().and_then(|p| items.get(p));
            depth += 1;
        }
        i64::MAX
    };
    let mut jobs: HashMap<String, Job> = HashMap::new();
    let mut todo: Vec<&Item> = items.values().filter(|i| work(i) && !plans.contains(i.id())).collect();
    todo.sort_by_key(|i| (target_date(i), std::cmp::Reverse(store.score(i.id(), now)), i.id().clone()));
    let last_key = |id: &str| -> String {
        let i = &items[id];
        if !mine(i.assignee()) && mine(i.owner()) { format!("{}#review", id) } else { id.to_string() }
    };
    // when everything an item waits for is done: (time, the job that ended last)
    let ready = |i: &Item, jobs: &HashMap<String, Job>| -> Option<(i64, Option<String>)> {
        let mut at = (now, None);
        for b in i.blocked_by() {
            let mut ls = vec![];
            leaves(b, &plans, &kids, &mut ls, 0);
            for l in ls.iter().filter(|l| items.get(*l).is_some_and(|l| work(l))) {
                let j = jobs.get(&last_key(l))?;
                if j.end > at.0 {
                    at = (j.end, Some(last_key(l)));
                }
            }
        }
        Some(at)
    };
    let length = |i: &Item| store.expected(i.id()).unwrap_or((3600, true));
    let mut you_free = (now, None::<String>);
    // review jobs waiting for the user's lane: (ready at, agent task)
    let mut reviews: Vec<(i64, String)> = items.values().filter(|i| i.status() == Some(Status::Review) && !mine(i.assignee()) && mine(i.owner())).map(|i| (now, i.id().clone())).collect();
    reviews.sort();
    // agent slots in use: ends of their review steps (None: not yet planned)
    let mut slots: Vec<Option<i64>> = reviews.iter().map(|_| None).collect();
    let mut t = now;
    for _ in 0..100_000 {
        let pending: Vec<&Item> = todo.iter().copied().filter(|i| !jobs.contains_key(i.id())).collect();
        if pending.is_empty() && reviews.is_empty() {
            break;
        }
        let mut progressed = false;
        // agents and questions start as soon as they can
        for i in pending.iter().filter(|i| !mine(i.assignee()) || question(i)) {
            let Some((at, before)) = ready(i, &jobs) else { continue };
            if at > t {
                continue;
            }
            if question(i) {
                jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Question, lane: "you".into(), guess: false, start: at, end: at + answer, before });
                progressed = true;
                continue;
            }
            let busy = slots.iter().filter(|s| s.is_none_or(|e| e > t)).count() as i64;
            if max_review >= 0 && busy >= max_review {
                continue;
            }
            let (len, guess) = length(i);
            let lane = i.assignee().cloned().unwrap_or_default();
            jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane, guess, start: t, end: t + len, before });
            if mine(i.owner()) {
                reviews.push((t + len, i.id().clone()));
                slots.push(None);
            } else {
                slots.push(Some(t + len));
            }
            progressed = true;
        }
        // the user's lane: the first ready job in order, reviews first
        if you_free.0 <= t {
            let next_review = reviews.iter().position(|(at, _)| *at <= t);
            if let Some(n) = next_review {
                let (_, id) = reviews.remove(n);
                let key = format!("{}#review", id);
                let before = if jobs.contains_key(&id) && jobs[&id].end >= you_free.0 { Some(id.clone()) } else { you_free.1.clone() };
                jobs.insert(key.clone(), Job { id: id.clone(), step: Step::Review, lane: "you".into(), guess: true, start: t, end: t + review, before });
                // the slot this review held
                if let Some(s) = slots.iter_mut().find(|s| s.is_none()) {
                    *s = Some(t + review);
                }
                you_free = (t + review, Some(key));
                progressed = true;
            } else if let Some(i) = pending.iter().find(|i| mine(i.assignee()) && !question(i) && ready(i, &jobs).is_some_and(|(at, _)| at <= t)) {
                let (_, b) = ready(i, &jobs).unwrap();
                let before = if b.as_ref().is_some_and(|b| jobs[b].end >= you_free.0) { b } else { you_free.1.clone() };
                let (len, guess) = length(i);
                jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane: "you".into(), guess, start: t, end: t + len, before });
                you_free = (t + len, Some(i.id().clone()));
                progressed = true;
            }
        }
        if progressed {
            continue;
        }
        // the next moment something ends
        let next = jobs.values().map(|j| j.end).chain(reviews.iter().map(|r| r.0)).chain([you_free.0]).chain(slots.iter().flatten().copied()).filter(|e| *e > t).min();
        match next {
            Some(n) => t = n,
            // waiting on something that never comes (a cycle): stop
            None => break,
        }
    }
    // the rest (cycles) from now, without order
    let rest: Vec<&Item> = todo.iter().copied().filter(|i| !jobs.contains_key(i.id())).collect();
    for i in rest {
        let (len, guess) = length(i);
        jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane: i.assignee().filter(|a| *a != user).cloned().unwrap_or("you".into()), guess, start: now, end: now + len, before: None });
    }
    // plans span their leaves
    for p in &plans {
        let mut ls = vec![];
        leaves(p, &plans, &kids, &mut ls, 0);
        let spans: Vec<&Job> = ls.iter().flat_map(|l| [jobs.get(l), jobs.get(&format!("{}#review", l))]).flatten().collect();
        let (s, e) = (spans.iter().map(|j| j.start).min().unwrap_or(now), spans.iter().map(|j| j.end).max().unwrap_or(now));
        jobs.insert(p.clone(), Job { id: p.clone(), step: Step::Plan, lane: String::new(), guess: false, start: s, end: e, before: None });
    }
    jobs
}

/// the rows of `target`'s subtree (the target itself when it is a task
/// without work children) from the store-wide schedule; the critical path
/// is the chain of jobs that decided the start of the one ending last
pub fn plan(store: &Store, target: &str, user: &str, now: i64, max_review: i64) -> Vec<Planned> {
    plans(store, &[target], user, now, max_review).remove(0)
}

/// [`plan`] for several targets from one schedule
pub fn plans(store: &Store, targets: &[&str], user: &str, now: i64, max_review: i64) -> Vec<Vec<Planned>> {
    let jobs = schedule(store, user, now, max_review);
    targets.iter().map(|t| plan_of(store, &jobs, t)).collect()
}

fn plan_of(store: &Store, jobs: &std::collections::HashMap<String, Job>, target: &str) -> Vec<Planned> {
    let mut ids = vec![];
    let mut stack = vec![target.to_string()];
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(i) = store.get_item(&id) {
            ids.push(id.clone());
            stack.extend(i.children().iter().cloned());
        }
    }
    let keys: Vec<String> = ids.iter().flat_map(|id| [id.clone(), format!("{}#review", id)]).filter(|k| jobs.contains_key(k)).collect();
    let mut path = std::collections::HashSet::new();
    let mut cur = keys.iter().filter(|k| jobs[*k].step != Step::Plan).max_by_key(|k| (jobs[*k].end, std::cmp::Reverse((*k).clone()))).cloned();
    while let Some(c) = cur.filter(|c| path.len() < 10_000 && !path.contains(c)) {
        path.insert(c.clone());
        cur = jobs.get(&c).and_then(|j| j.before.clone());
    }
    let mut out: Vec<Planned> = keys
        .iter()
        .map(|k| {
            let j = &jobs[k];
            Planned { id: j.id.clone(), start: j.start, end: j.end, step: j.step, lane: j.lane.clone(), on_path: path.contains(k), guess: j.guess }
        })
        .collect();
    out.sort_by_key(|p| (p.start, p.end, p.step != Step::Plan, p.id.clone()));
    out
}

/// an open item with a deadline or a due (end of day); an outer target
/// carries the targets of its subtree as `inner` (markers in its block)
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: String,
    pub deadline: Option<i64>,
    pub due: Option<i64>,
    pub goal: bool,
    pub inner: Vec<Target>,
}

impl Target {
    /// the earlier of deadline and due
    pub fn date(&self) -> i64 {
        self.deadline.into_iter().chain(self.due).min().unwrap_or(i64::MAX)
    }
}

/// every open item (notes too, closed ones never) with a deadline or a
/// due; one nested in another target's subtree is an inner target of the
/// outermost one. By date, goals first on the same day, then id.
pub fn targets(store: &Store) -> Vec<Target> {
    let live = |i: &Item| i.status().is_none_or(|s| s.is_open());
    let ts = |d: Option<&String>| d.and_then(|d| crate::util::date_timestamp(d));
    let day = |t: &Target| t.date().div_euclid(86400);
    let sort = |v: &mut Vec<Target>| v.sort_by_key(|t| (day(t), !t.goal, t.date(), t.id.clone()));
    let mut outer: Vec<Target> = vec![];
    let mut inner: Vec<(String, Target)> = vec![];
    for i in store.get().values().filter(|i| live(i)) {
        let (deadline, due) = (ts(i.deadline()), ts(i.due()));
        if deadline.is_none() && due.is_none() {
            continue;
        }
        let t = Target { id: i.id().clone(), deadline, due, goal: i.tags().iter().any(|t| t == "goal"), inner: vec![] };
        // the outermost open target above it, if any
        let mut top = None;
        let mut cur = i.parents().first().cloned();
        let mut depth = 0;
        while let Some(p) = cur.filter(|_| depth < 64) {
            let Some(pi) = store.get_item(&p) else { break };
            if live(pi) && (pi.deadline().is_some() || pi.due().is_some()) {
                top = Some(p.clone());
            }
            cur = pi.parents().first().cloned();
            depth += 1;
        }
        match top {
            Some(p) => inner.push((p, t)),
            None => outer.push(t),
        }
    }
    for (p, t) in inner {
        if let Some(o) = outer.iter_mut().find(|o| o.id == p) {
            o.inner.push(t);
        }
    }
    for o in outer.iter_mut() {
        sort(&mut o.inner);
    }
    sort(&mut outer);
    outer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::new(std::path::Path::new("/definitely/does/not/exist/cake-gantt-test")).unwrap()
    }

    fn task(id: &str, who: &str, time: Vec<i64>) -> Item {
        let mut i = Item::new(id.into(), vec![], None, vec![]);
        i.set_content(format!("# {}\n", id));
        i.set_status(Status::Task).unwrap();
        i.set_assignee(Some(who.into()));
        i.set_timetrack(time);
        i
    }

    #[test]
    fn agents_share_one_lane_shaded_by_how_many_ran() {
        let h = 3600;
        let mut s = store();
        s.add(task("a", "claude-code", vec![0, 2 * h])).unwrap();
        s.add(task("b", "claude-code", vec![h, 3 * h])).unwrap();
        s.add(task("c", "claude-code", vec![3 * h, 4 * h])).unwrap();
        let mut blocked = task("blocked", "claude-code", vec![]);
        blocked.set_blocked_by(vec!["q".into()]);
        s.add(blocked).unwrap();
        let mut q = task("q", "jul", vec![]);
        q.set_status(Status::Done).unwrap();
        s.add(q).unwrap();
        let log = vec![LogLine::new(0, h, "jul", "chat"), LogLine::new(h, h + 600, "jul", "cake")];
        let src = Src { name: "cake", store: &s, log: &log };
        let lanes = sessions(&[src], "jul", 0, 4 * h);
        let names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["you", "agents · cake"], "the question was asked outside the window");
        assert_eq!(render(&lanes[1], 0, 4 * h, 4, &[Color::Reset], false, false).to_string(), "░▒░░", "a, a+b, b, c");
        let (max, avg, _) = summary(&lanes, 0, 4 * h);
        assert_eq!(max, 3, "you, a and b at 1h");
        assert!(avg > 1.0);
        let line = render(&lanes[0], 0, 4 * h, 8, &[Color::Reset], false, false).to_string();
        assert_eq!(line, "██▒     ", "chat 0-1h, the form 1h-1h10");
    }

    #[test]
    fn items_get_a_lane_each_with_the_users_chat_time() {
        let h = 3600;
        let mut s = store();
        s.add(task("a", "cc", vec![h, 2 * h])).unwrap();
        s.add(task("b", "cc", vec![0, h])).unwrap();
        s.add(task("old", "cc", vec![-9 * h, -8 * h])).unwrap();
        let mut l = LogLine::new(h, 3 * h, "jul", "chat");
        l.item = Some("a".into());
        let log = vec![l];
        let lanes = items(&[Src { name: "cake", store: &s, log: &log }], "jul", 0, 4 * h);
        let names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["b", "a"], "first started first, nothing outside the window");
        assert!(!lanes[0].stacked);
        assert_eq!(render(&lanes[1], 0, 4 * h, 4, &[Color::Reset], false, false).to_string(), " █▒ ", "timer, then chat only");
    }

    #[test]
    fn stores_shade_by_how_many_at_once() {
        let h = 3600;
        let mut s = store();
        s.add(task("a", "x", vec![0, 2 * h])).unwrap();
        s.add(task("b", "y", vec![h, 2 * h])).unwrap();
        let src = Src { name: "cake", store: &s, log: &[] };
        let lanes = stores(&[src], "jul", 0, 2 * h);
        assert_eq!(render(&lanes[0], 0, 2 * h, 4, &[Color::Reset], true, false).to_string(), "░░▒▒");
    }

    /// a task under `parent` for the schedule tests
    fn sub(s: &mut Store, id: &str, parent: &str, who: &str, est: &str, blocked: Vec<&str>) {
        let mut i = task(id, who, vec![]);
        i.set_parent(Some(parent.into()));
        if !est.is_empty() {
            i.set_estimate(Some(est.into())).unwrap();
        }
        i.set_blocked_by(blocked.into_iter().map(String::from).collect());
        s.add(i).unwrap();
    }

    fn goal(s: &mut Store, id: &str) {
        let mut g = Item::new(id.into(), vec![], None, vec!["goal".into()]);
        g.set_content(format!("# {}\n", id));
        s.add(g).unwrap();
    }

    #[test]
    fn the_user_works_in_a_row_agents_in_parallel_up_to_max_review() {
        let (h, m) = (3600, 60);
        let mut s = store();
        goal(&mut s, "g");
        sub(&mut s, "u1", "g", "jul", "1h", vec![]);
        sub(&mut s, "u2", "g", "jul", "2h", vec![]);
        for a in ["a1", "a2", "a3"] {
            sub(&mut s, a, "g", "cc", "1h", vec![]);
        }
        sub(&mut s, "q", "g", "jul", "", vec![]);
        sub(&mut s, "b", "g", "cc", "1h", vec!["q"]);
        let p = plan(&s, "g", "jul", 0, 2);
        let get = |id: &str, step: Step| p.iter().find(|x| x.id == id && x.step == step).unwrap().clone();
        assert_eq!((get("u1", Step::Work).start, get("u1", Step::Work).end), (0, h), "the user's first task");
        assert_eq!((get("a1", Step::Work).start, get("a2", Step::Work).start), (0, 0), "two agents at once");
        assert_eq!(get("a1", Step::Review).lane, "you");
        assert_eq!((get("a1", Step::Review).start, get("a2", Step::Review).start), (h, h + 15 * m), "reviews (15 min without history) in the user's lane after u1");
        assert_eq!(get("a3", Step::Work).start, h + 15 * m, "the third agent task waits for a free review slot");
        assert_eq!(get("u2", Step::Work).start, h + 30 * m, "u2 after the two reviews");
        assert_eq!((get("q", Step::Question).start, get("q", Step::Question).end), (0, 86400), "a question waits a day without history");
        assert_eq!(get("b", Step::Work).start, 86400, "after the answer");
        assert!(get("b", Step::Review).on_path && get("q", Step::Question).on_path && !get("u1", Step::Work).on_path);
        let unlimited = plan(&s, "g", "jul", 0, -1);
        assert_eq!(unlimited.iter().find(|x| x.id == "a3").unwrap().start, 0, "-1: no brake");
    }

    #[test]
    fn a_plan_spans_its_children_and_the_path_follows_the_lane() {
        let h = 3600;
        let mut s = store();
        goal(&mut s, "g");
        sub(&mut s, "p", "g", "jul", "", vec![]);
        sub(&mut s, "c1", "p", "jul", "1h", vec![]);
        sub(&mut s, "c2", "p", "jul", "2h", vec!["c1"]);
        sub(&mut s, "after", "g", "jul", "30m", vec!["p"]);
        let p = plan(&s, "g", "jul", 0, 8);
        let get = |id: &str| p.iter().find(|x| x.id == id).unwrap().clone();
        assert_eq!((get("p").step, get("p").start, get("p").end), (Step::Plan, 0, 3 * h));
        assert_eq!(get("after").start, 3 * h, "a blocker that is a plan waits for all its children");
        assert!(get("c1").on_path && get("c2").on_path && get("after").on_path && !get("p").on_path);
        let only = plan(&s, "c2", "jul", 0, 8);
        assert_eq!(only.len(), 1, "a leaf target is its own row");
    }

    #[test]
    fn targets_are_open_items_with_a_date_nested_ones_inside() {
        let mut s = store();
        let mut add = |id: &str, status: Option<Status>, parent: Option<&str>, deadline: Option<&str>, due: Option<&str>, goal: bool| {
            let mut i = Item::new(id.into(), vec![], None, if goal { vec!["goal".into()] } else { vec![] });
            i.set_content(format!("# {}\n", id));
            if let Some(st) = status {
                i.set_status(st).unwrap();
            }
            i.set_parent(parent.map(String::from));
            i.set_deadline(deadline.map(String::from)).unwrap();
            i.set_due(due.map(String::from)).unwrap();
            s.add(i).unwrap();
        };
        add("osdi", None, None, Some("2026-12-08"), Some("2026-12-04"), true);
        add("submit", Some(Status::Task), Some("osdi"), None, None, false);
        add("register", Some(Status::Task), Some("submit"), Some("2026-12-01"), None, false);
        add("final", None, Some("submit"), None, Some("2027-06-03"), false);
        add("lone", Some(Status::Task), None, None, Some("2026-12-04"), false);
        add("draft", Some(Status::Inbox), None, None, Some("2026-11-20"), false);
        add("old", Some(Status::Done), None, Some("2026-11-01"), None, false);
        add("gone", Some(Status::Dropped), Some("osdi"), Some("2026-11-02"), None, false);
        let t = targets(&s);
        let ids: Vec<&str> = t.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["draft", "osdi", "lone"], "by date, the goal first on 12-04, closed ones never");
        let inner: Vec<&str> = t[1].inner.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(inner, ["register", "final"], "a task deadline and a note due far ahead, through a plan without a date");
        assert!(t[1].goal && t[1].deadline.is_some() && t[1].due.is_some());
        assert!(t[1].date() < t[1].deadline.unwrap(), "the due is earlier");
    }

    #[test]
    fn axis_labels_round_hours() {
        let from = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 11, 15, 8, 30, 0).unwrap().timestamp();
        let a = axis(from, from + 8 * 3600, 48);
        assert!(a.contains("09") && a.contains("12"), "{:?}", a);
    }
}
