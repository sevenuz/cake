//! numbers for a period: the user's time (session log and their own
//! timers), agents' time (timers of delegated items), tokens and their
//! footprint, done items; per store and per item of the tree, with buckets for a
//! sparkline. Pure: everything comes in as arguments, nothing is read here
//! except through `of_store`.

use crate::item::{is_agent_of, Item, Status};
use crate::log::Line;
use crate::store::Store;
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period {
    Day,
    /// today and the 6 days before
    Days7,
    Week,
    Month,
    Year,
}

impl Period {
    pub fn parse(s: &str) -> Option<Period> {
        match s {
            "day" | "d" | "today" => Some(Period::Day),
            "7d" | "7days" | "7 days" => Some(Period::Days7),
            "week" | "w" => Some(Period::Week),
            "month" | "m" => Some(Period::Month),
            "year" | "y" => Some(Period::Year),
            _ => None,
        }
    }

    /// day → week → month → year → day
    pub fn next(self) -> Period {
        match self {
            Period::Day => Period::Days7,
            Period::Days7 => Period::Week,
            Period::Week => Period::Month,
            Period::Month => Period::Year,
            Period::Year => Period::Day,
        }
    }

    /// what one sparkline mark stands for
    pub fn bucket(self) -> &'static str {
        match self {
            Period::Day => "per hour",
            Period::Year => "per month",
            _ => "per day",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Days7 => "7 days",
            Period::Week => "week",
            Period::Month => "month",
            Period::Year => "year",
        }
    }

    /// (start, bucket starts) of the period that contains `now`, local time:
    /// today in hours, this week (from Monday) and month in days, this year
    /// in months
    pub fn range(self, now: i64) -> (i64, Vec<i64>) {
        let today = Local.timestamp_opt(now, 0).single().map_or(NaiveDate::default(), |t| t.date_naive());
        let at = |d: NaiveDate| d.and_hms_opt(0, 0, 0).and_then(|t| Local.from_local_datetime(&t).earliest()).map_or(0, |t| t.timestamp());
        let days = |from: NaiveDate| -> Vec<i64> { from.iter_days().take_while(|d| *d <= today).map(at).collect() };
        match self {
            Period::Day => {
                let start = at(today);
                (start, (0..24).map(|h| start + h * 3600).filter(|t| *t < now).collect())
            }
            Period::Days7 => {
                let from = today - Duration::days(6);
                (at(from), days(from))
            }
            Period::Week => {
                let from = today - Duration::days(today.weekday().num_days_from_monday() as i64);
                (at(from), days(from))
            }
            Period::Month => {
                let from = today.with_day(1).unwrap();
                (at(from), days(from))
            }
            Period::Year => {
                let from = today.with_ordinal(1).unwrap();
                let months = (1..=today.month()).filter_map(|m| NaiveDate::from_ymd_opt(today.year(), m, 1)).map(at).collect();
                (at(from), months)
            }
        }
    }
}

/// seconds of [s, e] inside [from, to]
fn clip(s: i64, e: i64, from: i64, to: i64) -> i64 {
    (e.min(to) - s.max(from)).max(0)
}

/// the spans clipped to [from, to], overlaps counted once
fn union_in(spans: &[(i64, i64)], from: i64, to: i64) -> i64 {
    let mut v: Vec<(i64, i64)> = spans.iter().map(|(s, e)| ((*s).max(from), (*e).min(to))).filter(|(s, e)| e > s).collect();
    v.sort();
    let mut total = 0;
    let mut cur: Option<(i64, i64)> = None;
    for (s, e) in v {
        cur = match cur {
            Some((cs, ce)) if s <= ce => Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                Some((s, e))
            }
            None => Some((s, e)),
        };
    }
    total + cur.map_or(0, |(s, e)| e - s)
}

/// config `stats`: what is summed beyond time and done items, and how
/// agents' timers merge; see skill/hooks/stats.example.hjson
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct StatsConfig {
    /// timers of items with the same value of the first key they have
    /// count once (`sessions` and `by` are the item's own, others free fields)
    pub merge_by: Vec<String>,
    /// named formulas over an item's fields, in order
    pub sums: Vec<Sum>,
    /// sums shown as columns; empty: the first two
    pub show: Vec<String>,
    /// extra sections of the stats overlay
    pub sections: Vec<Section>,
}

impl Default for StatsConfig {
    fn default() -> Self {
        StatsConfig { merge_by: vec!["sessions".into(), "by".into()], sums: vec![], show: vec![], sections: vec![] }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Sum {
    pub name: String,
    pub of: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

/// `value`: a formula over the sums, you, agents (seconds) and done; or
/// `top` items `by` a sum
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub top: Option<usize>,
    pub by: Option<String>,
}

static CONF: std::sync::RwLock<Option<&'static StatsConfig>> = std::sync::RwLock::new(None);

/// set once at start (a later call replaces it, for tests)
pub fn init(c: StatsConfig) {
    *CONF.write().unwrap() = Some(Box::leak(Box::new(c)));
}

pub fn conf() -> &'static StatsConfig {
    if let Some(c) = *CONF.read().unwrap() {
        return c;
    }
    let c: &'static StatsConfig = Box::leak(Box::new(StatsConfig::default()));
    CONF.write().unwrap().get_or_insert(c)
}

/// the sums shown as columns
pub fn shown() -> Vec<String> {
    let c = conf();
    if c.show.is_empty() {
        c.sums.iter().take(2).map(|s| s.name.clone()).collect()
    } else {
        c.show.clone()
    }
}

/// 950, 1.2k, 3.4M; small numbers with one decimal
pub fn human(v: f64) -> String {
    let a = v.abs();
    if a >= 1e6 {
        format!("{:.1}M", v / 1e6)
    } else if a >= 1e3 {
        format!("{:.1}k", v / 1e3)
    } else if a >= 100.0 || v.fract() == 0.0 {
        format!("{:.0}", v)
    } else {
        format!("{:.1}", v)
    }
}

/// the configured sums of one item (its stored and derived fields)
pub fn item_sums(store: &Store, i: &Item) -> Vec<f64> {
    let c = conf();
    if c.sums.is_empty() {
        return vec![];
    }
    store.cached_sums(i.id(), || {
        let named: Vec<(String, String)> = c.sums.iter().map(|s| (s.name.clone(), s.of.clone())).collect();
        crate::fields::eval_all(&named, &store.fields_json(i))
    })
}

/// the share of an item's numbers that falls into [from, to]: by its time
/// there; without time, all of it when it was closed (or created) there
pub fn share(i: &Item, from: i64, to: i64) -> f64 {
    let spans = i.intervals();
    let total: i64 = spans.iter().map(|(s, e)| e - s).sum();
    if total > 0 {
        spans.iter().map(|(s, e)| clip(*s, *e, from, to)).sum::<i64>() as f64 / total as f64
    } else {
        let at = i.closed().unwrap_or(i.timestamp());
        if at >= from && at <= to { 1.0 } else { 0.0 }
    }
}

#[derive(Serialize, Default, Debug, Clone, PartialEq)]
pub struct Numbers {
    /// the user's time, overlaps once
    pub you: i64,
    /// agents' time, parallel agents add up
    pub agents: i64,
    /// other people's and their agents' time, each one's overlaps once
    pub others: i64,
    /// the configured sums (config stats.sums) by name
    pub sums: BTreeMap<String, f64>,
    /// closed as done in the period
    pub done: usize,
}

impl Numbers {
    pub fn add(&mut self, o: &Numbers) {
        self.you += o.you;
        self.agents += o.agents;
        self.others += o.others;
        for (k, v) in &o.sums {
            *self.sums.entry(k.clone()).or_default() += v;
        }
        self.done += o.done;
    }

    pub fn sum(&self, name: &str) -> f64 {
        self.sums.get(name).copied().unwrap_or(0.0)
    }

    /// a row formula over the sums, you, agents and done
    pub fn eval(&self, formula: &str) -> f64 {
        let mut vars: serde_json::Map<String, serde_json::Value> =
            self.sums.iter().map(|(k, v)| (k.clone(), serde_json::json!(v))).collect();
        vars.insert("you".into(), self.you.into());
        vars.insert("agents".into(), self.agents.into());
        vars.insert("others".into(), self.others.into());
        vars.insert("done".into(), self.done.into());
        crate::fields::eval_all(&[("v".into(), formula.into())], &vars)[0]
    }
}

#[derive(Serialize, Debug, Clone)]
pub struct Group {
    /// "" for what is in no group
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub numbers: Numbers,
}

#[derive(Serialize, Debug, Clone)]
pub struct StoreStats {
    pub period: &'static str,
    pub from: i64,
    pub to: i64,
    #[serde(flatten)]
    pub numbers: Numbers,
    /// by `group_of`, most time first
    pub groups: Vec<Group>,
    /// (bucket start, you + agents seconds) for a sparkline
    pub buckets: Vec<(i64, i64)>,
    /// open items past their deadline or due date
    pub overdue: usize,
    pub review: usize,
    /// open tasks of the user that block other items
    pub questions: usize,
    /// days in a row up to today with time or a done item
    pub streak: usize,
}

/// what `id` counts for: in `root` the child of it at or above `id` (its own
/// time: `root`), in the whole store the top item, when it holds others
pub fn group_of<'a>(store: &'a Store, id: &str, root: Option<&str>) -> Option<&'a Item> {
    let mut up = std::iter::once(store.get_item(id)?).chain(store.ancestors(id));
    match root {
        Some(r) if r == id => up.next(),
        Some(r) => up.find(|i| i.parent() == Some(r)),
        None => up.last().filter(|i| !i.children().is_empty()),
    }
}

/// the value of the first `merge_by` key the item has
fn merge_key(i: &Item) -> Option<String> {
    conf().merge_by.iter().find_map(|k| match k.as_str() {
        "sessions" => i.sessions().first().cloned(),
        "by" => i.by().cloned(),
        k => match i.field(k)? {
            serde_yaml_ng::Value::Sequence(l) => l.first().and_then(|v| v.as_str()).map(String::from),
            serde_yaml_ng::Value::String(s) => Some(s.clone()),
            serde_yaml_ng::Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
    })
}

/// assigned to the user
pub fn users(i: &Item, user: &str) -> bool {
    i.assignee().is_some_and(|a| a == user)
}

/// the work of the user's agents as (session, start, end), overlaps within
/// a session merged: one agent that started several timers works on one
/// thing at a time. Sources: timers (keyed by the session that changed the
/// item first) and agent turns from the session log.
pub fn agent_spans(store: &Store, ids: &[&str], log: &[Line], user: &str) -> Vec<(String, i64, i64)> {
    spans_of(store, ids, log, |who| is_agent_of(who, user))
}

/// the work of other people and their agents, as `agent_spans`; a person's
/// overlaps are merged too
pub fn other_spans(store: &Store, ids: &[&str], log: &[Line], user: &str) -> Vec<(String, i64, i64)> {
    spans_of(store, ids, log, |who| who != user && !is_agent_of(who, user))
}

fn spans_of(store: &Store, ids: &[&str], log: &[Line], pick: impl Fn(&str) -> bool) -> Vec<(String, i64, i64)> {
    let mut by: std::collections::BTreeMap<String, Vec<(i64, i64)>> = Default::default();
    // a person does one thing at a time, agents do per session
    let key = |who: &str, session: Option<String>| if who.contains('/') { session } else { None }.unwrap_or_else(|| who.to_string());
    for id in ids {
        let Some(i) = store.get_item(id) else { continue };
        for (who, span) in i.workers().zip(i.intervals()).filter(|(w, _)| pick(w)) {
            by.entry(key(who, merge_key(i).or_else(|| Some(format!("item:{}", id))))).or_default().push(span);
        }
    }
    for l in log.iter().filter(|l| pick(&l.who)) {
        by.entry(key(&l.who, l.session.clone())).or_default().push((l.start, l.end));
    }
    let mut out = vec![];
    for (k, mut v) in by {
        v.retain(|(a, b)| b > a);
        v.sort();
        let mut merged: Vec<(i64, i64)> = vec![];
        for (a, b) in v {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        out.extend(merged.into_iter().map(|(a, b)| (k.clone(), a, b)));
    }
    out
}

/// numbers of one item set in [from, to]; `you_log` the user's log spans,
/// `log` everyone else's lines
fn numbers(store: &Store, ids: &[&str], you_log: &[(i64, i64)], log: &[Line], user: &str, from: i64, to: i64) -> Numbers {
    let mut n = Numbers::default();
    let mut you: Vec<(i64, i64)> = you_log.to_vec();
    let sum = |spans: Vec<(String, i64, i64)>| spans.iter().map(|(_, a, b)| clip(*a, *b, from, to)).sum();
    n.agents = sum(agent_spans(store, ids, log, user));
    n.others = sum(other_spans(store, ids, log, user));
    for id in ids {
        let Some(i) = store.get_item(id) else { continue };
        you.extend(i.intervals_of(|who| who == user));
        // the sums by the share of the item's time in the period
        let vals = item_sums(store, i);
        if vals.iter().any(|v| *v != 0.0) {
            let share = share(i, from, to);
            if share > 0.0 {
                for (s, v) in conf().sums.iter().zip(vals) {
                    *n.sums.entry(s.name.clone()).or_default() += v * share;
                }
            }
        }
        if i.status() == Some(Status::Done) && i.closed().is_some_and(|c| c >= from && c <= to) {
            n.done += 1;
        }
    }
    n.you = union_in(&you, from, to);
    n
}

/// the numbers of `store` for `period` up to `now`, with `root` only of that
/// item and what is in it; `log` its session log lines, `user` whose time is
/// "you"
pub fn of_store(store: &Store, log: &[Line], user: &str, period: Period, now: i64, root: Option<&str>) -> StoreStats {
    let (from, starts) = period.range(now);
    let inside = |id: &str| root.is_none_or(|r| store.is_ancestor(r, id));
    let all: Vec<&str> = store.get().keys().map(String::as_str).filter(|id| inside(id)).collect();
    let log: Vec<Line> = log.iter().filter(|l| root.is_none() || l.item.as_deref().is_some_and(inside)).cloned().collect();
    let mine: Vec<(i64, i64, Option<String>)> =
        log.iter().filter(|l| l.who == user).map(|l| (l.start, l.end, l.item.clone())).collect();
    let spans = |pick: &dyn Fn(&Option<String>) -> bool| -> Vec<(i64, i64)> { mine.iter().filter(|(_, _, i)| pick(i)).map(|(s, e, _)| (*s, *e)).collect() };
    let theirs: Vec<Line> = log.iter().filter(|l| l.who != user).cloned().collect();
    let theirs_of = |pick: &dyn Fn(&Option<String>) -> bool| -> Vec<Line> { theirs.iter().filter(|l| pick(&l.item)).cloned().collect() };
    let total = numbers(store, &all, &spans(&|_| true), &theirs, user, from, now);

    // per group: its items and their log lines; the rest is ""
    let group_id = |id: &str| group_of(store, id, root).map_or(String::new(), |g| g.id().clone());
    let mut by_group: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for id in &all {
        by_group.entry(group_id(id)).or_default().push(id);
    }
    let mut groups: Vec<Group> = by_group
        .iter()
        .map(|(g, ids)| {
            let pick = |i: &Option<String>| i.as_deref().map_or(g.is_empty(), |i| group_id(i) == *g);
            let title = store.get_item(g).map_or("other".to_string(), |i| i.title());
            Group { id: g.clone(), title, numbers: numbers(store, ids, &spans(&pick), &theirs_of(&pick), user, from, now) }
        })
        .filter(|g| g.numbers != Numbers::default())
        .collect();
    groups.sort_by_key(|g| -(g.numbers.you + g.numbers.agents));

    let mut ends: Vec<i64> = starts.iter().skip(1).copied().collect();
    ends.push(now);
    let buckets = starts
        .iter()
        .zip(&ends)
        .map(|(s, e)| {
            let n = numbers(store, &all, &spans(&|_| true), &theirs, user, *s, *e);
            (*s, n.you + n.agents)
        })
        .collect();

    let today = crate::util::format_timestamp(now)[..10].to_string();
    let items: Vec<&Item> = all.iter().filter_map(|id| store.get_item(id)).collect();
    let overdue = items
        .iter()
        .filter(|i| i.is_open() && !i.is_back() && [i.deadline(), i.due()].into_iter().flatten().any(|d| d[..10.min(d.len())] < *today))
        .count();
    let review = items.iter().filter(|i| i.status() == Some(Status::Review)).count();
    let questions = items
        .iter()
        .filter(|i| i.is_open() && users(i, user) && store.get().values().any(|o| o.is_open() && o.blocked_by().contains(i.id())))
        .count();

    // streak: whole days back from today with time or a done item
    let mut streak = 0;
    let (mut day_start, _) = Period::Day.range(now);
    let mut day_end = now;
    loop {
        let n = numbers(store, &all, &spans(&|_| true), &theirs, user, day_start, day_end);
        if n.you + n.agents == 0 && n.done == 0 {
            break;
        }
        streak += 1;
        day_end = day_start;
        day_start = Period::Day.range(day_start - 3600).0;
        if streak > 366 {
            break;
        }
    }

    StoreStats { period: period.name(), from, to: now, numbers: total, groups, buckets, overdue, review, questions, streak }
}

/// a pause this long ends a work day
pub const DAY_BREAK: i64 = 5 * 3600;

/// where the current work day began: the first activity after the last
/// pause of DAY_BREAK or more; `now` when that pause is going on (a new
/// day starts clean)
pub fn workday_start(mut spans: Vec<(i64, i64)>, now: i64) -> i64 {
    spans.retain(|(s, e)| e > s && *s <= now);
    spans.sort();
    let mut merged: Vec<(i64, i64)> = vec![];
    for (s, e) in spans {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    let Some(&(mut start, end)) = merged.last() else { return now };
    if now - end.min(now) >= DAY_BREAK {
        return now;
    }
    for &(s, e) in merged.iter().rev().skip(1) {
        if start - e >= DAY_BREAK {
            break;
        }
        start = s;
    }
    start
}

/// every span of activity in `store`: timers and session log lines
pub fn activity(store: &Store, log: &[Line]) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = store.get().values().flat_map(|i| i.intervals()).collect();
    v.extend(log.iter().map(|l| (l.start, l.end)));
    v
}

/// the numbers of all of `store` in [from, to]
pub fn window(store: &Store, log: &[Line], user: &str, from: i64, to: i64) -> Numbers {
    let all: Vec<&str> = store.get().keys().map(String::as_str).collect();
    let mine: Vec<(i64, i64)> = log.iter().filter(|l| l.who == user).map(|l| (l.start, l.end)).collect();
    let theirs: Vec<Line> = log.iter().filter(|l| l.who != user).cloned().collect();
    numbers(store, &all, &mine, &theirs, user, from, to)
}

/// you + agents seconds for each of the last `n` days (today last)
pub fn days(store: &Store, log: &[Line], user: &str, n: usize, now: i64) -> Vec<i64> {
    let mut out = vec![];
    let (mut start, _) = Period::Day.range(now);
    let mut end = now;
    for _ in 0..n {
        let x = window(store, log, user, start, end);
        out.push(x.you + x.agents);
        end = start;
        start = Period::Day.range(start - 3600).0;
    }
    out.reverse();
    out
}

/// sum of several stores' numbers
pub fn sum<'a>(stats: impl IntoIterator<Item = &'a StoreStats>) -> Numbers {
    let mut n = Numbers::default();
    for s in stats {
        n.add(&s.numbers);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::new(std::path::Path::new("/definitely/does/not/exist/cake-stats-test")).unwrap()
    }

    fn item(id: &str, parent: Option<&str>) -> Item {
        let mut i = Item::new(id.into(), vec![], parent.map(String::from), vec![]);
        i.set_content(format!("# {}\n", id));
        i
    }

    #[test]
    fn the_work_day_starts_after_the_last_long_pause() {
        let h = 3600;
        // yesterday 18-23, a night, today 08-10 and 10:30-11
        let spans = vec![(18 * h, 23 * h), (32 * h, 34 * h), (34 * h + h / 2, 35 * h)];
        assert_eq!(workday_start(spans.clone(), 35 * h), 32 * h);
        // past midnight without a long pause: still the same day
        assert_eq!(workday_start(vec![(18 * h, 23 * h), (24 * h, 25 * h)], 25 * h), 18 * h);
        // nothing for 5 h: a clean start
        assert_eq!(workday_start(spans, 41 * h), 41 * h);
    }

    #[test]
    fn one_session_with_several_timers_counts_once() {
        let h = 3600;
        let mut s = store();
        for (id, sess, t) in [("a", "s1", vec![0, 2 * h]), ("b", "s1", vec![h, 3 * h]), ("c", "s2", vec![0, h])] {
            let mut i = item(id, None);
            i.set_assignee(Some("claude-code".into()));
            i.add_session(sess);
            i.add_time("jul/claude-code", t);
            s.add(i);
        }
        // a colleague on the same item, and their agent
        let mut d = item("d", None);
        d.add_time("bo", vec![0, h]);
        d.add_time("bo/codex", vec![0, h]);
        s.add(d);
        let ids = ["a", "b", "c", "d"];
        let spans = agent_spans(&s, &ids, &[], "jul");
        assert_eq!(spans.iter().map(|(_, a, b)| b - a).sum::<i64>(), 4 * h, "s1 0-3h once, s2 0-1h");
        let n = window(&s, &[], "jul", 0, 5 * h);
        assert_eq!((n.you, n.agents, n.others), (0, 4 * h, 2 * h));
    }

    #[test]
    fn clipping_and_union() {
        assert_eq!(clip(0, 100, 50, 200), 50);
        assert_eq!(clip(0, 10, 50, 200), 0);
        assert_eq!(union_in(&[(0, 100), (50, 150), (300, 400)], 0, 350), 200);
    }

    #[test]
    fn time_tokens_and_done_per_group_in_the_period() {
        let now = Local.with_ymd_and_hms(2026, 11, 15, 18, 0, 0).unwrap().timestamp();
        let h = 3600;
        let mut s = store();
        s.add(item("stats", None));
        // an agent's task: 2 h yesterday, 1 h today; 900 tokens
        let mut a = item("agent-task", Some("stats"));
        a.set_status(Status::Done);
        a.set_assignee(Some("claude-code".into()));
        a.add_time("jul/claude-code", vec![now - 26 * h, now - 24 * h, now - 3 * h, now - 2 * h]);
        a.set_field("tokens_out", serde_yaml_ng::Value::Number(900.into())).unwrap();
        init(StatsConfig { sums: vec![Sum { name: "tokens".into(), of: "tokens_in + tokens_out".into() }], ..Default::default() });
        s.add(a);
        // the user's own task at the top level: a running timer for 30 min
        let mut u = item("mine", None);
        u.set_status(Status::Task);
        u.set_assignee(Some("jul".into()));
        u.add_time("jul", vec![now - h / 2]);
        s.add(u);
        // the user chatted 1 h about agent-task, overlapping its timer 30 min
        let mut l = Line::new(now - 3 * h - h / 2, now - 2 * h - h / 2, "jul", "chat");
        l.item = Some("agent-task".into());
        let st = of_store(&s, &[l.clone()], "jul", Period::Day, now, None);
        assert_eq!(st.numbers.agents, h);
        // chat 1 h + own timer: the timer ran until the real now, clipped at `now`
        assert_eq!(st.numbers.you, h + h / 2);
        assert_eq!(st.numbers.sum("tokens"), 300.0, "a third of the item's time is today");
        let stats = st.groups.iter().find(|g| g.id == "stats").unwrap();
        assert_eq!((stats.numbers.you, stats.numbers.agents), (h, h));
        let other = st.groups.iter().find(|g| g.id.is_empty()).unwrap();
        assert_eq!(other.numbers.you, h / 2);
        assert_eq!(st.buckets.len(), 18, "hours of today up to 18:00");
        // the week holds yesterday too
        let week = of_store(&s, &[], "jul", Period::Week, now, None);
        assert_eq!(week.numbers.agents, 3 * h);
        assert_eq!(week.numbers.sum("tokens"), 900.0);
        // one item: only what is in it, by its children, deeper ones below them
        let mut sub = item("sub", Some("agent-task"));
        sub.add_time("jul/claude-code", vec![now - h, now - h / 2]);
        s.add(sub);
        let mut own = s.get_item("stats").unwrap().clone();
        own.add_time("jul", vec![now - h / 4, now]);
        s.edit(own);
        let inner = of_store(&s, &[l.clone()], "jul", Period::Day, now, Some("stats"));
        assert_eq!(inner.numbers.you, h + h / 4, "without the task at the top level");
        let groups: Vec<(&str, i64, i64)> = inner.groups.iter().map(|g| (g.id.as_str(), g.numbers.you, g.numbers.agents)).collect();
        assert_eq!(groups, [("agent-task", h, h + h / 2), ("stats", h / 4, 0)], "its own time under its own id");
        let deep = of_store(&s, &[l], "jul", Period::Day, now, Some("agent-task"));
        assert_eq!(deep.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["agent-task", "sub"]);
    }

    #[test]
    fn periods_start_at_midnight_monday_first_and_january() {
        let now = Local.with_ymd_and_hms(2026, 11, 15, 18, 0, 0).unwrap().timestamp(); // a Sunday
        let at = |y, m, d| Local.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap().timestamp();
        assert_eq!(Period::Day.range(now).0, at(2026, 11, 15));
        let (from, days) = Period::Week.range(now);
        assert_eq!((from, days.len()), (at(2026, 11, 9), 7));
        assert_eq!(Period::Month.range(now).1.len(), 15);
        assert_eq!(Period::Days7.range(now), (at(2026, 11, 9), Period::Week.range(now).1), "a Sunday: the same days");
        assert_eq!(Period::Year.range(now).1.len(), 11);
    }
}
