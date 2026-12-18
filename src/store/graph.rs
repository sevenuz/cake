//! relations between items: parent and children, blockers, moves and
//! renames

use std::collections::HashSet;
use std::error::Error;

use super::{Store, MAX_DEPTH};
use crate::error;
use crate::item::{Item, Status};

/// see `Store::ancestors`
pub struct Ancestors<'a> {
    store: &'a Store,
    cur: Option<&'a Item>,
    seen: HashSet<&'a str>,
}

impl<'a> Iterator for Ancestors<'a> {
    type Item = &'a Item;

    fn next(&mut self) -> Option<&'a Item> {
        let next = self
            .cur
            .and_then(|i| i.parent())
            .filter(|p| self.seen.insert(*p))
            .and_then(|p| self.store.items.get(p));
        self.cur = next;
        next
    }
}

impl Store {
    /// lists `id` as a child of `parent`
    pub(super) fn link(&mut self, id: &str, parent: Option<&str>) {
        if let Some(p) = parent.and_then(|p| self.items.get_mut(p)) {
            p.add_child(id);
        }
    }

    /// `id` is no child of `parent` any more
    pub(super) fn unlink(&mut self, id: &str, parent: Option<&str>) {
        if let Some(p) = parent.and_then(|p| self.items.get_mut(p)) {
            p.retain_child(id);
        }
    }

    /// sets the parent of the existing item `id` and the children lists
    /// on both sides
    pub(super) fn set_parent(&mut self, id: &str, parent: Option<&str>) {
        let old = self.items.get(id).and_then(|i| i.parent()).map(str::to_owned);
        self.unlink(id, old.as_deref());
        if let Some(i) = self.items.get_mut(id) {
            i.set_parent(parent.map(str::to_owned));
            self.touch(id);
        }
        self.link(id, parent);
    }

    /// the parent of `id`, its parent and so on; ends at an unknown
    /// parent or where the chain runs into a cycle
    pub fn ancestors(&self, id: &str) -> Ancestors<'_> {
        let cur = self.items.get(id);
        Ancestors { store: self, cur, seen: cur.map(|i| i.id().as_str()).into_iter().collect() }
    }

    /// true if `ancestor` is `id` or one of its parents, transitively
    pub fn is_ancestor(&self, ancestor: &str, id: &str) -> bool {
        ancestor == id || self.ancestors(id).any(|a| a.id() == ancestor)
    }

    /// the items below `id`, depth first, at most MAX_DEPTH levels
    /// counting `id`; an item met again (a cycle) is left out
    pub fn descendants(&self, id: &str) -> Vec<&Item> {
        fn walk<'a>(store: &'a Store, id: &str, depth: usize, seen: &mut HashSet<&'a str>, out: &mut Vec<&'a Item>) {
            if depth == MAX_DEPTH {
                return;
            }
            let Some(item) = store.items.get(id) else { return };
            for c in item.children() {
                if let Some(child) = store.items.get(c).filter(|c| seen.insert(c.id())) {
                    out.push(child);
                    walk(store, c, depth + 1, seen, out);
                }
            }
        }
        let mut out = vec![];
        let mut seen: HashSet<&str> = self.items.get(id).map(|i| i.id().as_str()).into_iter().collect();
        walk(self, id, 1, &mut seen, &mut out);
        out
    }

    /// gives `old` the id `new`: its file, its children's parent,
    /// blockers everywhere and `[[old]]` links in every body
    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), Box<dyn Error>> {
        crate::util::check_id(new)?;
        // archived children, blockers and links follow too
        self.include_archive();
        self.changed();
        let Some(mut item) = self.items.remove(old) else { return Err(error::not_found(old)) };
        if self.items.contains_key(new) {
            self.items.insert(old.to_owned(), item);
            return Err(error::invalid(format!("{} already exists.", new)));
        }
        item.set_id(new.to_owned());
        self.items.insert(new.to_owned(), item);
        if self.archived.remove(old) {
            self.archived.insert(new.to_owned());
        }
        // the old path is removed on save, the new one written
        self.touch(old);
        self.touch(new);
        let link = (format!("[[{}]]", old), format!("[[{}]]", new));
        for (id, i) in self.items.iter_mut() {
            let mut changed = false;
            if i.parent() == Some(old) {
                i.set_parent(Some(new.to_owned()));
                changed = true;
            }
            if i.children().iter().any(|c| c == old) {
                i.retain_child(old);
                i.add_child(new);
            }
            if i.blocked_by().iter().any(|b| b == old) {
                let b = i.blocked_by().iter().map(|b| if b == old { new.to_owned() } else { b.clone() }).collect();
                i.set_blocked_by(b);
                changed = true;
            }
            if i.content().contains(&link.0) {
                let c = i.content().replace(&link.0, &link.1);
                i.set_content(c);
                changed = true;
            }
            if changed {
                self.dirty.insert(id.clone());
            }
        }
        Ok(())
    }

    /// re-parents `id` under `parent`, None detaches; refuses cycles
    pub fn move_item(&mut self, id: &str, parent: Option<&str>) -> Result<(), Box<dyn Error>> {
        if !self.items.contains_key(id) {
            return Err(error::not_found(id));
        }
        if let Some(p) = parent {
            if !self.items.contains_key(p) {
                return Err(error::not_found(p));
            }
            if self.is_ancestor(id, p) {
                return Err(error::invalid(format!("{} is {} or below it, that would be a cycle.", p, id)));
            }
        }
        self.set_parent(id, parent);
        Ok(())
    }

    /// true if `from` waits on `target`, directly or transitively
    fn waits_on(&self, from: &str, target: &str) -> bool {
        let mut seen = HashSet::new();
        let mut todo = vec![from.to_owned()];
        while let Some(c) = todo.pop() {
            if c == target {
                return true;
            }
            if seen.insert(c.clone()) {
                if let Some(i) = self.items.get(&c) {
                    todo.extend(i.blocked_by().iter().cloned());
                }
            }
        }
        false
    }

    /// adds blockers to `id`, refuses unknown ids and cycles
    pub fn block(&mut self, id: &str, blockers: &[String]) -> Result<(), Box<dyn Error>> {
        for b in std::iter::once(&id.to_owned()).chain(blockers) {
            if !self.items.contains_key(b) {
                return Err(error::not_found(b));
            }
        }
        for b in blockers {
            if self.waits_on(b, id) {
                return Err(error::invalid(format!("{} waits on {}, that would be a cycle.", b, id)));
            }
            // a parent waits for its work children: blocking a child by it would deadlock
            if b != id && self.is_ancestor(b, id) {
                return Err(error::invalid(format!("{} is above {} and waits for it; block by a sibling instead.", b, id)));
            }
        }
        let item = self.get_item_mut(id).unwrap();
        let mut ids = item.blocked_by().clone();
        ids.extend(blockers.iter().filter(|b| !item.blocked_by().contains(b)).cloned());
        item.set_blocked_by(ids);
        Ok(())
    }

    pub fn unblock(&mut self, id: &str, blockers: &[String]) -> Result<(), Box<dyn Error>> {
        let item = self.get_item_mut(id).ok_or_else(|| error::not_found(id))?;
        let ids = item.blocked_by().iter().filter(|b| !blockers.contains(b)).cloned().collect();
        item.set_blocked_by(ids);
        Ok(())
    }

    /// open item with at least one open blocker
    pub fn is_blocked(&self, id: &str) -> bool {
        self.items.get(id).is_some_and(|i| {
            i.is_open()
                && i.blocked_by()
                    .iter()
                    .any(|b| self.items.get(b).is_some_and(|b| b.is_open()))
        })
    }

    /// the parts of `id`'s work: children with a status that do not block it
    /// (a question under a task blocks it, it is no part of its work)
    fn work_children(&self, id: &str) -> Vec<&Item> {
        self.items.get(id).map_or(vec![], |i| {
            i.children()
                .iter()
                .filter(|c| !i.blocked_by().contains(c))
                .filter_map(|c| self.items.get(c))
                .filter(|c| c.status().is_some_and(|s| s != Status::Dropped))
                .collect()
        })
    }

    /// open work below `id`
    pub fn open_children(&self, id: &str) -> usize {
        self.work_children(id).iter().filter(|c| c.is_open()).count()
    }

    /// a task without open blockers and open children
    pub fn is_ready(&self, id: &str) -> bool {
        self.items.get(id).is_some_and(|i| i.status() == Some(Status::Task))
            && !self.is_blocked(id)
            && self.open_children(id) == 0
    }

    /// a person, not an agent: named in the store config, or they own an
    /// item or tracked time here
    pub fn is_person(&self, name: &str, sc: &crate::config::StoreConfig) -> bool {
        sc.people.iter().any(|p| p == name) || (name != "ai" && !sc.agents.iter().any(|a| a == name) && self.people().contains(name))
    }

    /// ready for `worker`, who is `user` or one of their agents: nobody else's
    /// timer runs on it, and it is assigned to `user`, or theirs to look after
    /// and not assigned to another person
    pub fn is_ready_for(&self, id: &str, user: &str, worker: &str, sc: &crate::config::StoreConfig) -> bool {
        self.is_ready(id)
            && self.items.get(id).is_some_and(|i| {
                let mine = i.assignee().is_some_and(|a| a == user);
                let anothers = i.assignee().is_some_and(|a| self.is_person(a, sc));
                i.running().iter().all(|w| *w == worker) && (mine || (i.is_open_to(user) && !anothers))
            })
    }

    /// what `id` is once finished: review when someone other than its owner
    /// worked on or below it (an agent, another person), else done
    pub fn finished(&self, id: &str) -> Status {
        let Some(item) = self.items.get(id) else { return Status::Done };
        let owner = item.owner();
        let others = |i: &Item| i.workers().map(Some).chain([i.assignee().map(String::as_str)]).flatten().any(|w| owner.is_some_and(|o| o != w));
        if others(item) || self.descendants(id).into_iter().any(others) { Status::Review } else { Status::Done }
    }

    /// tasks whose work children are all closed are finished by
    /// themselves
    pub fn settle(&mut self) -> Vec<String> {
        let mut settled = vec![];
        loop {
            let ids = self.settle_once();
            // a done one may be the last part of the next
            if ids.is_empty() {
                return settled;
            }
            settled.extend(ids);
        }
    }

    fn settle_once(&mut self) -> Vec<String> {
        let ids: Vec<String> = self
            .items
            .values()
            .filter(|i| i.status() == Some(Status::Task))
            .filter(|i| {
                let work = self.work_children(i.id());
                // a part closed just now: a parent opened again stays open
                let now = i.children().iter().any(|c| self.dirty.contains(c));
                now && !work.is_empty() && work.iter().all(|c| !c.is_open())
            })
            .map(|i| i.id().to_owned())
            .collect();
        for id in &ids {
            let status = self.finished(id);
            self.get_item_mut(id).unwrap().set_status(status);
        }
        ids
    }
}
