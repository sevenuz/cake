//! the archive: dropped items and old closed subtrees under items/archive/, out of the
//! views until they are needed

use std::collections::HashSet;

use super::Store;
use crate::item::{Item, Status};

impl Store {
    /// true if `id` lives in items/archive/
    pub fn is_archived(&self, id: &str) -> bool {
        self.archived.contains(id)
    }

    /// true if `resolve` found an id only in the archive
    pub fn archive_hit(&self) -> bool {
        self.archive_hit.get()
    }

    /// loads the archived items into the views (ls --archive, show,
    /// rename); their files stay where they are until they change
    pub fn include_archive(&mut self) {
        let archive = std::mem::take(&mut self.archive);
        self.changed();
        let ids: Vec<String> = archive.keys().cloned().collect();
        self.items.extend(archive);
        for id in ids {
            if let Some(p) = self.items[&id].parent().map(str::to_owned) {
                if let Some(p) = self.items.get_mut(&p) {
                    p.add_child(&id);
                }
            }
        }
    }

    /// moves closed items closed for at least `older` seconds into the
    /// archive, whole subtrees only: every item below must be closed
    /// that long too, or a note; returns the archived ids, sorted
    pub fn archive(&mut self, older: i64, now: i64) -> Vec<String> {
        let ids = self.archive_candidates(older, now);
        for id in &ids {
            self.archived.insert(id.clone());
        }
        // save moves the files
        self.relayout |= !ids.is_empty();
        ids
    }

    /// what `archive` would move, sorted
    pub fn archive_candidates(&self, older: i64, now: i64) -> Vec<String> {
        let old = |i: &Item| {
            matches!(i.status(), Some(Status::Done) | Some(Status::Dropped))
                && now - i.closed().unwrap_or(i.timestamp()) >= older
        };
        // ok: the item may go along with an archived ancestor
        fn ok(store: &Store, id: &str, old: &dyn Fn(&Item) -> bool, seen: &mut HashSet<String>) -> bool {
            let Some(i) = store.items.get(id) else { return true };
            if !seen.insert(id.to_owned()) {
                return true;
            }
            (old(i) || i.status().is_none()) && i.children().iter().all(|c| ok(store, c, old, seen))
        }
        let mut ids: Vec<String> = self
            .items
            .values()
            .filter(|i| !self.archived.contains(i.id()) && old(i))
            .filter(|i| ok(self, i.id(), &old, &mut HashSet::new()))
            .map(|i| i.id().to_owned())
            .collect();
        // with their subtrees (notes below too)
        let mut todo = ids.clone();
        while let Some(id) = todo.pop() {
            for c in self.items[&id].children().clone() {
                if !ids.contains(&c) && self.items.contains_key(&c) {
                    ids.push(c.clone());
                    todo.push(c);
                }
            }
        }
        ids.retain(|id| !self.archived.contains(id));
        ids.sort();
        ids
    }

    /// closes `id` for good: it and everything below go to the archive,
    /// what was still open there as dropped
    pub fn drop_tree(&mut self, id: &str) {
        let ids: Vec<String> = std::iter::once(id.to_string()).chain(self.descendants(id).into_iter().map(|i| i.id().clone())).collect();
        for i in ids {
            let item = self.get_item_mut(&i).expect("an item of the store");
            // notes below just go along
            if item.status() != Some(Status::Done) && (i == id || item.is_open()) {
                item.set_status(Status::Dropped);
            }
            self.archived.insert(i);
        }
        self.relayout = true;
    }

    /// back from the archive, with everything below and its archived
    /// ancestors; what was dropped along with it is open again
    pub fn restore_tree(&mut self, id: &str) {
        let closed = self.items.get(id).and_then(|i| i.closed());
        let below: Vec<String> = self.descendants(id).into_iter().map(|i| i.id().clone()).collect();
        self.unarchive(id);
        for i in std::iter::once(id.to_string()).chain(below) {
            self.archived.remove(&i);
            if self.items.get(&i).is_some_and(|x| x.status() == Some(Status::Dropped) && x.closed() == closed) {
                self.get_item_mut(&i).expect("an item of the store").restore();
            }
        }
        self.relayout = true;
    }

    /// `id` and its archived ancestors leave the archive
    pub fn unarchive(&mut self, id: &str) {
        let chain: Vec<String> = std::iter::once(id.to_string()).chain(self.ancestors(id).map(|a| a.id().clone())).collect();
        for c in chain {
            if !self.archived.remove(&c) {
                break;
            }
            self.relayout = true;
        }
    }

    /// archived items opened again leave the archive
    pub(super) fn reopen_archived(&mut self) {
        let open: Vec<String> = self.archived.iter().filter(|id| self.items.get(*id).is_some_and(|i| i.is_open())).cloned().collect();
        for id in open {
            self.unarchive(&id);
        }
    }
}
