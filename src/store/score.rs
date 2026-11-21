//! how much an item needs attention, and what it inherits from above

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::Store;
use crate::item::{Item, Status};
use crate::util;

/// points of the score, config `score`
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ScoreWeights {
    pub deadline_today: i64,
    pub deadline_per_day: i64,
    pub deadline_max: i64,
    pub due_today: i64,
    pub due_per_day: i64,
    pub due_max: i64,
    pub per_waiting: i64,
    pub prio: [i64; 3],
    pub age_max: i64,
}

impl Default for ScoreWeights {
    fn default() -> Self {
        ScoreWeights {
            deadline_today: 100,
            deadline_per_day: 10,
            deadline_max: 200,
            due_today: 50,
            due_per_day: 5,
            due_max: 100,
            per_waiting: 10,
            prio: [30, 20, 10],
            age_max: 20,
        }
    }
}

static WEIGHTS: OnceLock<ScoreWeights> = OnceLock::new();

pub fn init_weights(w: ScoreWeights) {
    let _ = WEIGHTS.set(w);
}

impl Store {
    /// the first ancestor value of `get` for an item without its own:
    /// (value, from an ancestor)
    fn inherited<T: Clone>(&self, id: &str, get: impl Fn(&Item) -> Option<T>) -> Option<(T, bool)> {
        if let Some(v) = get(self.items.get(id)?) {
            return Some((v, false));
        }
        self.ancestors(id).find_map(&get).map(|v| (v, true))
    }

    /// the priority that counts: its own, else the nearest ancestor's
    pub fn effective_priority(&self, id: &str) -> Option<(u64, bool)> {
        self.inherited(id, |i| i.priority())
    }

    /// the deadline that counts: its own, else the nearest ancestor's
    pub fn effective_deadline(&self, id: &str) -> Option<(String, bool)> {
        self.inherited(id, |i| i.deadline().cloned())
    }

    /// expected work in seconds: the item's estimate, else the median
    /// tracked time of done tasks of the same kind (delegated: assignee
    /// is not the owner, or the owner's own work); (seconds, from history)
    pub fn expected(&self, id: &str) -> Option<(i64, bool)> {
        let item = self.items.get(id)?;
        if let Some(e) = item.estimate() {
            return Some((e, false));
        }
        let own = |i: &Item| i.assignee().is_some() && i.assignee() == i.owner();
        let mut done: Vec<i64> = self
            .items
            .values()
            .filter(|i| i.status() == Some(Status::Done) && own(i) == own(item))
            .map(|i| i.tracked_seconds())
            // a timer from start straight to review says nothing
            .filter(|t| *t >= 600)
            .collect();
        if done.is_empty() {
            return None;
        }
        done.sort();
        Some((done[done.len() / 2], true))
    }

    /// how much an open item needs attention, 0 for closed ones: deadline
    /// pressure (hard and soft), items waiting on it, priority and age,
    /// weighted by config `score`
    pub fn score(&self, id: &str, now: i64) -> i64 {
        let Some(i) = self.items.get(id).filter(|i| i.status().map_or(true, |s| s.is_open())) else {
            return 0;
        };
        let w = WEIGHTS.get_or_init(ScoreWeights::default);
        let days = |d: Option<&String>| d.and_then(|d| util::date_timestamp(d)).map(|t| (t - now) / 86400);
        let mut score = 0;
        let deadline = self.effective_deadline(id).map(|(d, _)| d);
        if let Some(d) = days(deadline.as_ref()) {
            score += (w.deadline_today - w.deadline_per_day * d).clamp(0, w.deadline_max);
        }
        if let Some(d) = days(i.due()) {
            score += (w.due_today - w.due_per_day * d).clamp(0, w.due_max);
        }
        score += w.per_waiting * self.waiting_on(id) as i64;
        score += match self.effective_priority(id).map(|(p, _)| p) {
            Some(p @ 1..=3) => w.prio[p as usize - 1],
            _ => 0,
        };
        score + ((now - i.timestamp()) / 86400).clamp(0, w.age_max)
    }

    /// open items waiting on `id`, directly or transitively
    pub fn waiting_on(&self, id: &str) -> usize {
        let mut seen = HashSet::new();
        let mut todo = vec![id.to_owned()];
        while let Some(c) = todo.pop() {
            for i in self.items.values().filter(|i| i.blocked_by().contains(&c)) {
                if i.is_open() && seen.insert(i.id().to_owned()) {
                    todo.push(i.id().to_owned());
                }
            }
        }
        seen.len()
    }
}
