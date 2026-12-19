//! who worked when: time-bar lanes for the dashboard's gantt overlay (per
//! session, per store, per item, critical paths). Pure: stores and log
//! lines in, styled lines out.

use crate::item::{Item, Status};
use crate::store::Store;
use crate::tui::{median, Src};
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

/// session lanes: you, the agents of each store (one lane, shaded by how
/// many sessions worked at once), other people, and what waited on you
pub fn sessions(srcs: &[Src], from: i64, to: i64) -> Vec<Lane> {
    let mut you = vec![];
    let mut out = vec![];
    let mut waited = vec![];
    for (n, s) in srcs.iter().enumerate() {
        for l in s.log.iter().filter(|l| l.who == s.user) {
            if overlaps(l.start, l.end, from, to) {
                you.push(Bar { start: l.start, end: l.end, store: n, fill: if l.kind == "cake" { Fill::Light } else { Fill::Solid } });
            }
        }
        for i in s.store.get().values() {
            you.extend(i.intervals_of(|who| who == s.user).into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)).map(|(a, b)| Bar { start: a, end: b, store: n, fill: Fill::Solid }));
        }
        // per session: several timers of one agent count once
        let ids: Vec<&str> = s.store.get().keys().map(String::as_str).collect();
        for (name, spans) in [("agents", crate::stats::agent_spans(s.store, &ids, s.log, s.user)), ("others", crate::stats::other_spans(s.store, &ids, s.log, s.user))] {
            let bars: Vec<Bar> = spans
                .into_iter()
                .filter(|(_, a, b)| overlaps(*a, *b, from, to))
                .map(|(_, a, b)| Bar { start: a, end: b, store: n, fill: Fill::Solid })
                .collect();
            if !bars.is_empty() {
                out.push(Lane { name: format!("{} · {}", name, s.name), bars, stacked: true });
            }
        }
        waited.extend(waits(s.store, s.user, to).into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)).map(|(a, b)| Bar { start: a, end: b, store: n, fill: Fill::Wait }));
    }
    let mut lanes = vec![Lane { name: "you".into(), bars: you, stacked: false }];
    lanes.extend(out);
    if !waited.is_empty() {
        lanes.push(Lane { name: "waits on you".into(), bars: waited, stacked: false });
    }
    lanes
}

/// item lanes: one per item worked in [from, to]: its timers, and the
/// user's chat time on it (light), first started first
pub fn items(srcs: &[Src], from: i64, to: i64) -> Vec<Lane> {
    let mut out: Vec<Lane> = vec![];
    for (n, s) in srcs.iter().enumerate() {
        let mut by_item: std::collections::BTreeMap<String, Vec<Bar>> = Default::default();
        for i in s.store.get().values() {
            for (a, b) in i.intervals().into_iter().filter(|(a, b)| overlaps(*a, *b, from, to)) {
                by_item.entry(i.id().clone()).or_default().push(Bar { start: a, end: b, store: n, fill: Fill::Solid });
            }
        }
        for l in s.log.iter().filter(|l| l.who == s.user) {
            if let (Some(id), true) = (&l.item, overlaps(l.start, l.end, from, to)) {
                by_item.entry(id.clone()).or_default().push(Bar { start: l.start, end: l.end, store: n, fill: Fill::Light });
            }
        }
        out.extend(by_item.into_iter().map(|(name, bars)| Lane { name, bars, stacked: false }));
    }
    out.sort_by_key(|l| (l.bars.iter().map(|b| b.start).min().unwrap_or(0), l.name.clone()));
    out
}

/// store lanes: one per store with everything that ran there; render
/// shades it by how many bars overlap
pub fn stores(srcs: &[Src], from: i64, to: i64) -> Vec<Lane> {
    let by_session = sessions(srcs, from, to);
    (0..srcs.len())
        .map(|n| Lane { name: srcs[n].name.to_string(), bars: by_session.iter().flat_map(|l| l.bars.iter().filter(|b| b.store == n).cloned()).collect(), stacked: true })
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

/// a lane as `width` cells: session lane bars in their store's color,
/// store lanes (`shade`) by how many at once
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
    /// seconds of work in it (a plan: in its tasks, without reviews); start to end also holds the pauses
    pub work: i64,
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
    work: i64,
    /// the job whose end decided the start (blocker, lane, review slot)
    before: Option<String>,
}

const DAY: i64 = 86400;
/// days of agents' timers the plan learns from
const PACE_DAYS: i64 = 30;
/// timers or done tasks needed before it does
const PACE_MIN: usize = 5;

/// how a person's agents worked in a store in the last days
#[derive(Debug, PartialEq)]
struct Pace {
    /// tasks at once while any ran, on average
    at_once: usize,
    /// tracked time per estimated time, the median of done tasks
    ratio: f64,
    /// seconds per day with an agent at work
    per_day: i64,
}

impl Pace {
    /// without enough history: one task at a time, estimates as they are,
    /// around the clock
    fn of(store: &Store, person: &str, now: i64) -> Pace {
        let from = now - PACE_DAYS * DAY;
        let agent = |who: &str| who.split_once('/').is_some_and(|(p, _)| p == person);
        let all: Vec<(i64, i64)> = store.get().values().flat_map(|i| i.intervals_of(agent)).collect();
        let mut recent: Vec<(i64, i64)> = all.iter().map(|(s, e)| ((*s).max(from), (*e).min(now))).filter(|(s, e)| e > s).collect();
        recent.sort();
        let (mut at_once, mut per_day) = (1, DAY);
        if recent.len() >= PACE_MIN {
            let total: i64 = recent.iter().map(|(s, e)| e - s).sum();
            // time with at least one at work
            let (mut busy, mut until) = (0, from);
            for (s, e) in &recent {
                busy += (e - until.max(*s)).max(0);
                until = until.max(*e);
            }
            // a younger store: since their first timer
            let since = all.iter().map(|(s, _)| *s).min().unwrap_or(from).max(from);
            at_once = ((total as f64 / busy as f64).round() as usize).max(1);
            per_day = (busy * DAY / (now - since).max(DAY)).clamp(1, DAY);
        }
        // in millionths; plans hold the time of their own only, not their tasks'
        let ratios: Vec<i64> = store
            .get()
            .values()
            .filter(|i| i.status() == Some(Status::Done) && i.children().is_empty())
            .filter_map(|i| {
                let runs = i.intervals_of(agent);
                let tracked: i64 = runs.iter().map(|(s, e)| e - s).sum();
                let lately = runs.iter().any(|(_, e)| *e > from);
                i.estimate().filter(|e| *e > 0 && tracked >= 60 && lately).map(|e| tracked * 1_000_000 / e)
            })
            .collect();
        let ratio = if ratios.len() >= PACE_MIN { median(ratios).unwrap_or(1_000_000) as f64 / 1e6 } else { 1.0 };
        Pace { at_once, ratio, per_day }
    }

    /// from start to end for `work` seconds
    fn span(&self, work: i64) -> i64 {
        (work as f64 * DAY as f64 / self.per_day as f64) as i64
    }
}

/// a person in the schedule
struct Person {
    /// of their agents
    pace: Pace,
    /// seconds they take to review
    review: i64,
    /// when their lane is free, and the job that ends then
    free: (i64, Option<String>),
    /// tasks to review: (ready at, task)
    reviews: Vec<(i64, String)>,
    /// work for them running or in review: the end of its review (None: not
    /// yet planned)
    slots: Vec<Option<i64>>,
    /// their agents at work: (end, task)
    at_work: Vec<(i64, String)>,
}

/// the store-wide plan from `now`. A task is done by its assignee, else its
/// owner, else the user. Each person does one task at a time; their agents
/// (an agent's person is the task's owner, else the user) as many at once,
/// as long and as many hours a day as they did lately (`Pace`), at most
/// `max_review` (-1: no limit) running or waiting for review. What someone
/// else than the owner did ends with a review step in the owner's lane.
/// Order in a lane: the nearest target date first, then score.
fn schedule(store: &Store, user: &str, now: i64, max_review: i64) -> std::collections::HashMap<String, Job> {
    use std::collections::{HashMap, HashSet};
    let items = store.get();
    let mine = |who: Option<&String>| who.is_none_or(|w| w == user);
    // a question: the user's task that blocks someone else's (an agent's) task
    let question = |i: &Item| i.assignee().is_some_and(|a| a == user) && items.values().any(|o| !mine(o.assignee()) && o.blocked_by().iter().any(|b| b == i.id()));
    // history: how long the user takes to answer and to review
    let answer = median(items.values().filter(|i| i.status() == Some(Status::Done) && question(i)).filter_map(|i| i.closed().map(|c| c - i.timestamp())).filter(|d| *d >= 60).collect()).unwrap_or(86400);
    let owner = |i: &Item| i.owner().cloned().unwrap_or(user.to_string());
    let doer = |i: &Item| i.assignee().cloned().unwrap_or_else(|| owner(i));
    let agent = |i: &Item| {
        let d = doer(i);
        d != user && !store.people().contains(&d)
    };
    let reviewed = |i: &Item| i.status() == Some(Status::Review) || doer(i) != owner(i);
    let review_time = |person: &str| {
        median(
            items
                .values()
                .filter(|i| i.status() == Some(Status::Done) && doer(i) != owner(i) && owner(i) == person)
                .filter_map(|i| Some(i.closed()? - i.intervals().iter().map(|(_, e)| *e).max()?))
                .filter(|d| *d >= 60)
                .collect(),
        )
        .unwrap_or(900)
    };
    // open work: tasks with a status (not inbox), plans apart
    let work = |i: &Item| matches!(i.status(), Some(Status::Task | Status::Review));
    let kids = |id: &str| -> Vec<String> { items.get(id).map_or(vec![], |i| i.children().iter().filter(|c| !i.blocked_by().contains(c)).filter(|c| items.get(*c).is_some_and(&work)).cloned().collect()) };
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
            cur = c.parent().and_then(|p| items.get(p));
            depth += 1;
        }
        i64::MAX
    };
    let mut jobs: HashMap<String, Job> = HashMap::new();
    // what waits for review is worked already
    let mut todo: Vec<&Item> = items.values().filter(|i| i.status() == Some(Status::Task) && !plans.contains(i.id())).collect();
    todo.sort_by_key(|i| (target_date(i), std::cmp::Reverse(store.score(i.id(), now)), i.id().clone()));
    let last_key = |id: &str| -> String {
        if reviewed(&items[id]) { format!("{}#review", id) } else { id.to_string() }
    };
    // when everything an item waits for is done: (time, the job that ended last)
    let ready = |i: &Item, jobs: &HashMap<String, Job>| -> Option<(i64, Option<String>)> {
        let mut at = (now, None);
        for b in i.blocked_by() {
            let mut ls = vec![];
            leaves(b, &plans, &kids, &mut ls, 0);
            for l in ls.iter().filter(|l| items.get(*l).is_some_and(&work)) {
                let j = jobs.get(&last_key(l))?;
                if j.end > at.0 {
                    at = (j.end, Some(last_key(l)));
                }
            }
        }
        Some(at)
    };
    let mut waiting: Vec<&Item> = items.values().filter(|i| i.status() == Some(Status::Review) && !plans.contains(i.id())).collect();
    waiting.sort_by_key(|i| i.id().clone());
    let names: std::collections::BTreeSet<String> = todo.iter().chain(&waiting).flat_map(|i| [Some(owner(i)), (!agent(i)).then(|| doer(i))]).flatten().collect();
    let mut people: std::collections::BTreeMap<String, Person> = names
        .into_iter()
        .map(|p| {
            let reviews: Vec<(i64, String)> = waiting.iter().filter(|i| owner(i) == p).map(|i| (now, i.id().clone())).collect();
            let slots = reviews.iter().map(|_| None).collect();
            let person = Person { pace: Pace::of(store, &p, now), review: review_time(&p), free: (now, None), reviews, slots, at_work: vec![] };
            (p, person)
        })
        .collect();
    let lane = |who: &str| if who == user { "you".to_string() } else { who.to_string() };
    // (work, from start to end, guessed)
    let length = |i: &Item, pace: &Pace| {
        let (work, guess) = store.expected(i.id()).unwrap_or((3600, true));
        if !agent(i) {
            return (work, work, guess);
        }
        let work = if i.estimate().is_some() { ((work as f64 * pace.ratio) as i64).max(60) } else { work };
        (work, pace.span(work), guess)
    };
    let mut t = now;
    for _ in 0..100_000 {
        let pending: Vec<&Item> = todo.iter().copied().filter(|i| !jobs.contains_key(i.id())).collect();
        if pending.is_empty() && people.values().all(|p| p.reviews.is_empty()) {
            break;
        }
        let mut progressed = false;
        // agents and questions start as soon as they can
        for i in pending.iter().filter(|i| agent(i) || question(i)) {
            let Some((at, before)) = ready(i, &jobs) else { continue };
            if at > t {
                continue;
            }
            if question(i) {
                jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Question, lane: "you".into(), guess: false, start: at, end: at + answer, work: answer, before });
                progressed = true;
                continue;
            }
            let p = people.get_mut(&owner(i)).expect("every owner");
            let busy = p.slots.iter().filter(|s| s.is_none_or(|e| e > t)).count() as i64;
            if (max_review >= 0 && busy >= max_review) || p.at_work.iter().filter(|(e, _)| *e > t).count() >= p.pace.at_once {
                continue;
            }
            let (work, len, guess) = length(i, &p.pace);
            // ready earlier: it waited for an agent to finish
            let before = if at < t { p.at_work.iter().find(|(e, _)| *e == t).map(|(_, id)| id.clone()).or(before) } else { before };
            jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane: doer(i), guess, start: t, end: t + len, work, before });
            p.at_work.push((t + len, i.id().clone()));
            p.reviews.push((t + len, i.id().clone()));
            p.slots.push(None);
            progressed = true;
        }
        // each person's lane: the first ready job in order, reviews first
        let names: Vec<String> = people.iter().filter(|(_, p)| p.free.0 <= t).map(|(n, _)| n.clone()).collect();
        for name in names {
            let p = people.get_mut(&name).expect("from the map");
            if let Some(n) = p.reviews.iter().position(|(at, _)| *at <= t) {
                let (_, id) = p.reviews.remove(n);
                let key = format!("{}#review", id);
                let before = if jobs.get(&id).is_some_and(|j| j.end >= p.free.0) { Some(id.clone()) } else { p.free.1.clone() };
                let end = t + p.review;
                jobs.insert(key.clone(), Job { id, step: Step::Review, lane: lane(&name), guess: true, start: t, end, work: p.review, before });
                // the slot this review held
                if let Some(s) = p.slots.iter_mut().find(|s| s.is_none()) {
                    *s = Some(end);
                }
                p.free = (end, Some(key));
                progressed = true;
            } else if let Some((i, b)) = pending.iter().filter(|i| !agent(i) && doer(i) == name && !question(i)).find_map(|i| ready(i, &jobs).filter(|(at, _)| *at <= t).map(|(_, b)| (*i, b))) {
                let before = if b.as_ref().is_some_and(|b| jobs[b].end >= p.free.0) { b } else { p.free.1.clone() };
                let (work, len, guess) = length(i, &p.pace);
                jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane: lane(&name), guess, start: t, end: t + len, work, before });
                p.free = (t + len, Some(i.id().clone()));
                if reviewed(i) {
                    let o = people.get_mut(&owner(i)).expect("every owner");
                    o.reviews.push((t + len, i.id().clone()));
                    o.slots.push(None);
                }
                progressed = true;
            }
        }
        if progressed {
            continue;
        }
        // the next moment something ends
        let next = jobs.values().map(|j| j.end).filter(|e| *e > t).min();
        match next {
            Some(n) => t = n,
            // waiting on something that never comes (a cycle): stop
            None => break,
        }
    }
    // the rest (cycles) from now, without order
    let rest: Vec<&Item> = todo.iter().copied().filter(|i| !jobs.contains_key(i.id())).collect();
    for i in rest {
        let (work, len, guess) = length(i, &people[&owner(i)].pace);
        jobs.insert(i.id().clone(), Job { id: i.id().clone(), step: Step::Work, lane: lane(&doer(i)), guess, start: now, end: now + len, work, before: None });
    }
    // plans span their leaves
    for p in &plans {
        let mut ls = vec![];
        leaves(p, &plans, &kids, &mut ls, 0);
        let spans: Vec<&Job> = ls.iter().flat_map(|l| [jobs.get(l), jobs.get(&format!("{}#review", l))]).flatten().collect();
        let (s, e) = (spans.iter().map(|j| j.start).min().unwrap_or(now), spans.iter().map(|j| j.end).max().unwrap_or(now));
        jobs.insert(p.to_string(), Job { id: p.to_string(), step: Step::Plan, lane: String::new(), guess: false, start: s, end: e, work: spans.iter().filter(|j| j.step == Step::Work).map(|j| j.work).sum(), before: None });
    }
    jobs
}

/// the rows of `target`'s subtree (the target itself when it is a task
/// without work children) from the store-wide schedule; the critical path
/// is the chain of jobs that decided the start of the one ending last
#[cfg(test)]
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
            Planned { id: j.id.clone(), start: j.start, end: j.end, step: j.step, lane: j.lane.clone(), on_path: path.contains(k), guess: j.guess, work: j.work }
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
    for i in store.get().values().filter(|i| live(i) && !store.is_archived(i.id())) {
        let (deadline, due) = (ts(i.deadline()), ts(i.due()));
        if deadline.is_none() && due.is_none() {
            continue;
        }
        let t = Target { id: i.id().clone(), deadline, due, goal: i.tags().iter().any(|t| t == "goal"), inner: vec![] };
        // the outermost open target above it, if any
        let mut top = None;
        let mut cur = i.parent().map(String::from);
        let mut depth = 0;
        while let Some(p) = cur.filter(|_| depth < 64) {
            let Some(pi) = store.get_item(&p) else { break };
            if live(pi) && (pi.deadline().is_some() || pi.due().is_some()) {
                top = Some(p.clone());
            }
            cur = pi.parent().map(String::from);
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
    use crate::log::Line as LogLine;


    fn store() -> Store {
        Store::new(std::path::Path::new("/definitely/does/not/exist/cake-gantt-test")).unwrap()
    }

    fn task(id: &str, who: &str, time: Vec<i64>) -> Item {
        let mut i = Item::new(id.into(), vec![], None, vec![]);
        i.set_content(format!("# {}\n", id));
        i.set_status(Status::Task);
        i.set_assignee(Some(who.into()));
        i.add_time(&if who == "jul" { who.to_string() } else { format!("jul/{}", who) }, time);
        i
    }

    #[test]
    fn agents_share_one_lane_shaded_by_how_many_ran() {
        let h = 3600;
        let mut s = store();
        s.add(task("a", "claude-code", vec![0, 2 * h]));
        s.add(task("b", "claude-code", vec![h, 3 * h]));
        s.add(task("c", "claude-code", vec![3 * h, 4 * h]));
        let mut blocked = task("blocked", "claude-code", vec![]);
        blocked.set_blocked_by(vec!["q".into()]);
        s.add(blocked);
        let mut q = task("q", "jul", vec![]);
        q.set_status(Status::Done);
        s.add(q);
        let log = vec![LogLine::new(0, h, "jul", "chat"), LogLine::new(h, h + 600, "jul", "cake")];
        let src = Src { name: "cake", store: &s, log: &log, user: "jul" };
        let lanes = sessions(&[src], 0, 4 * h);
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
        s.add(task("a", "cc", vec![h, 2 * h]));
        s.add(task("b", "cc", vec![0, h]));
        s.add(task("old", "cc", vec![-9 * h, -8 * h]));
        let mut l = LogLine::new(h, 3 * h, "jul", "chat");
        l.item = Some("a".into());
        let log = vec![l];
        let lanes = items(&[Src { name: "cake", store: &s, log: &log, user: "jul" }], 0, 4 * h);
        let names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["b", "a"], "first started first, nothing outside the window");
        assert!(!lanes[0].stacked);
        assert_eq!(render(&lanes[1], 0, 4 * h, 4, &[Color::Reset], false, false).to_string(), " █▒ ", "timer, then chat only");
    }

    #[test]
    fn stores_shade_by_how_many_at_once() {
        let h = 3600;
        let mut s = store();
        s.add(task("a", "x", vec![0, 2 * h]));
        s.add(task("b", "y", vec![h, 2 * h]));
        let src = Src { name: "cake", store: &s, log: &[], user: "jul" };
        let lanes = stores(&[src], 0, 2 * h);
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
        s.add(i);
    }

    fn goal(s: &mut Store, id: &str) {
        let mut g = Item::new(id.into(), vec![], None, vec!["goal".into()]);
        g.set_content(format!("# {}\n", id));
        s.add(g);
    }

    #[test]
    fn the_user_works_in_a_row_agents_in_parallel_up_to_max_review() {
        let (h, m) = (3600, 60);
        let mut s = store();
        // two agents at a time, around the clock
        history(&mut s, &[-3, -3, -2, -2, -1, -1].map(|d| (d * DAY, DAY, "")));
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
        assert_eq!(unlimited.iter().find(|x| x.id == "a3").unwrap().start, h, "-1: waits for an agent, not for a review");
    }

    /// done tasks of an agent: (start, seconds, estimate)
    fn history(s: &mut Store, runs: &[(i64, i64, &str)]) {
        for (n, (start, len, est)) in runs.iter().enumerate() {
            let mut i = task(&format!("old{}", n), "cc", vec![*start, start + len]);
            if !est.is_empty() {
                i.set_estimate(Some(est.to_string())).unwrap();
            }
            // closed now, not in the test's time: no review of the user's
            i.set_owner(Some("anna".into()));
            i.set_status(Status::Done);
            s.add(i);
        }
    }

    #[test]
    fn pace_comes_from_the_agents_timers_of_the_last_days() {
        let h = 3600;
        let none = Pace { at_once: 1, ratio: 1.0, per_day: DAY };
        assert_eq!(Pace::of(&store(), "jul", 0), none);
        let mut s = store();
        history(&mut s, &[(-4 * DAY, h, "10h"), (-3 * DAY, h, "10h"), (-2 * DAY, h, "10h"), (-DAY, h, "10h")]);
        assert_eq!(Pace::of(&s, "jul", 0), none, "four are too few");
        let mut s = store();
        // 10 days, 2 h each on 5 of them, two tasks at a time
        history(&mut s, &[(-10 * DAY, 2 * h, "4h"), (-10 * DAY, 2 * h, "4h"), (-8 * DAY, 2 * h, "4h"), (-8 * DAY, 2 * h, "8h"), (-6 * DAY, 2 * h, "1h"), (-6 * DAY, 2 * h, "4h")]);
        assert_eq!(Pace::of(&s, "jul", 0), Pace { at_once: 2, ratio: 0.5, per_day: 6 * h / 10 }, "since the first timer");
        assert_eq!(Pace::of(&s, "jul", 60 * DAY), none, "older than 30 days");
        // the user's own timers do not count
        let mut s = store();
        for n in 0..9 {
            s.add(task(&format!("mine{}", n), "jul", vec![-9 * DAY, -8 * DAY]));
        }
        assert_eq!(Pace::of(&s, "jul", 0), none);
    }

    #[test]
    fn agent_tasks_take_as_long_as_past_ones_the_users_as_estimated() {
        let h = 3600;
        let mut s = store();
        // half of the estimate, 2 h a day, one at a time
        history(&mut s, &[(-5 * DAY, 2 * h, "4h"), (-4 * DAY, 2 * h, "4h"), (-3 * DAY, 2 * h, "4h"), (-2 * DAY, 2 * h, "4h"), (-DAY, 2 * h, "4h")]);
        goal(&mut s, "g");
        sub(&mut s, "a1", "g", "cc", "8h", vec![]);
        sub(&mut s, "a2", "g", "cc", "4h", vec![]);
        sub(&mut s, "u", "g", "jul", "3h", vec![]);
        // a colleague is no agent
        let mut other = task("seen", "anna", vec![]);
        other.set_owner(Some("anna".into()));
        s.add(other);
        sub(&mut s, "c", "g", "anna", "5h", vec![]);
        let p = plan(&s, "g", "jul", 0, -1);
        let get = |id: &str| p.iter().find(|x| x.id == id && x.step == Step::Work).unwrap().clone();
        let mut agents = [get("a1"), get("a2")];
        agents.sort_by_key(|p| p.start);
        assert_eq!(agents[0].start, 0);
        assert_eq!(agents[1].start, agents[0].end, "one after another");
        assert_eq!((get("a1").work, get("a1").end - get("a1").start), (4 * h, 2 * DAY));
        assert_eq!((get("a2").work, get("a2").end - get("a2").start), (2 * h, DAY));
        assert!(agents[0].on_path && agents[1].on_path, "the path follows the agents' lane");
        assert_eq!((get("u").work, get("u").end - get("u").start), (3 * h, 3 * h));
        assert_eq!((get("c").start, get("c").end), (0, 5 * h));
    }

    #[test]
    fn several_people_have_their_own_lane_reviews_and_agents_pace() {
        let h = 3600;
        let mut s = store();
        let own = |s: &mut Store, id: &str, who: &str, owner: &str, est: &str| {
            sub(s, id, "g", who, est, vec![]);
            let mut i = s.get_item(id).unwrap().clone();
            i.set_owner(Some(owner.into()));
            s.edit(i);
        };
        goal(&mut s, "g");
        // anna's agents: 12 h a day; jul's have no history
        for d in 1..=5 {
            let mut i = Item::new(format!("old{}", d), vec![], None, vec![]);
            i.add_time("anna/cc", vec![-d * DAY, -d * DAY + 12 * h]);
            s.add(i);
        }
        assert_eq!(Pace::of(&s, "anna", 0), Pace { at_once: 1, ratio: 1.0, per_day: 12 * h });
        own(&mut s, "anna1", "anna", "anna", "2h");
        own(&mut s, "anna2", "anna", "anna", "2h");
        own(&mut s, "anna-ai", "cc", "anna", "6h");
        own(&mut s, "jul-ai", "cc", "jul", "6h");
        own(&mut s, "forjul", "anna", "jul", "30m");
        let p = plan(&s, "g", "jul", 0, -1);
        let get = |id: &str, step: Step| p.iter().find(|x| x.id == id && x.step == step).unwrap().clone();
        let mut anna: Vec<(i64, i64)> = ["anna1", "anna2", "forjul"].iter().map(|id| get(id, Step::Work)).map(|p| (p.start, p.end)).collect();
        anna.push((get("anna-ai", Step::Review).start, get("anna-ai", Step::Review).end));
        anna.sort();
        assert!(anna.windows(2).all(|w| w[0].1 <= w[1].0), "one at a time, reviews too: {:?}", anna);
        assert_eq!((get("anna-ai", Step::Work).start, get("anna-ai", Step::Work).end), (0, 12 * h), "the pace of anna's agents");
        assert_eq!((get("jul-ai", Step::Work).start, get("jul-ai", Step::Work).end), (0, 6 * h), "at the same time, at the pace of jul's");
        assert_eq!((get("anna-ai", Step::Review).lane.as_str(), get("jul-ai", Step::Review).lane.as_str()), ("anna", "you"));
        assert_eq!(get("forjul", Step::Review).lane, "you", "the owner reviews what a colleague did");
        assert!(!p.iter().any(|x| x.id == "anna1" && x.step == Step::Review), "own work needs none");
    }

    #[test]
    fn what_waits_for_review_is_not_worked_again() {
        let mut s = store();
        goal(&mut s, "g");
        sub(&mut s, "a", "g", "cc", "5h", vec![]);
        let mut i = s.get_item("a").unwrap().clone();
        i.set_status(Status::Review);
        s.edit(i);
        let p = plan(&s, "g", "jul", 0, -1);
        assert_eq!(p.iter().map(|x| (x.step, x.start, x.end)).collect::<Vec<_>>(), [(Step::Review, 0, 900)]);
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
                i.set_status(st);
            }
            i.set_parent(parent.map(String::from));
            i.set_deadline(deadline.map(String::from)).unwrap();
            i.set_due(due.map(String::from)).unwrap();
            s.add(i);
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
