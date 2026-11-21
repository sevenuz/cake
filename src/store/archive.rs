//! the archive: old closed subtrees under items/archive/, out of the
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

    /// archived items opened again leave the archive with their
    /// archived ancestors
    pub(super) fn reopen_archived(&mut self) {
        let open: Vec<String> = self.archived.iter().filter(|id| self.items.get(*id).is_some_and(|i| i.is_open())).cloned().collect();
        for id in open {
            let chain: Vec<String> = std::iter::once(id.clone()).chain(self.ancestors(&id).map(|a| a.id().clone())).collect();
            for c in chain {
                if !self.archived.remove(&c) {
                    break;
                }
            }
        }
    }
}
