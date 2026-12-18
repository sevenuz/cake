//! the items of a store: loaded from items/**/*.md, kept in memory,
//! written back on save

mod archive;
mod graph;
mod score;
#[cfg(test)]
mod tests;

pub use score::{init_weights, ScoreWeights};

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};

use crate::error;
use crate::item::Item;
use crate::util;

pub const MAX_DEPTH: usize = 10;

/// directory below items/ for old closed items, a reserved id
pub const ARCHIVE: &str = "archive";

pub struct Store {
    root: PathBuf,
    items: HashMap<String, Item>,
    dirty: HashSet<String>,
    /// where each item currently is on disk
    paths: HashMap<String, PathBuf>,
    /// items under items/archive/, kept out of the views until
    /// `include_archive`
    archive: HashMap<String, Item>,
    /// ids that live in the archive (loaded or not)
    archived: HashSet<String>,
    /// set when `resolve` found an id only in the archive
    archive_hit: std::cell::Cell<bool>,
    /// the store config's free field definitions, read on first use
    field_defs: std::cell::OnceCell<crate::fields::Defs>,
    /// formula errors already printed
    field_errors: std::cell::RefCell<HashSet<String>>,
    /// the configured stats sums per item, computed once per load
    sums: std::cell::RefCell<HashMap<String, Vec<f64>>>,
    /// files to move without content changes (archive)
    relayout: bool,
    /// relations over all items, built on first use after a change
    derived: std::cell::OnceCell<Derived>,
}

/// what follows from all items together
struct Derived {
    /// blocker → the items it blocks, sorted
    blocks: HashMap<String, Vec<String>>,
    /// everyone who owns an item or tracked time, agents by their person
    people: HashSet<String>,
    /// median tracked seconds of done tasks, [delegated, own work]
    done_median: [Option<i64>; 2],
}

/// own work: the assignee is the owner
fn own_work(i: &Item) -> bool {
    i.assignee().is_some() && i.assignee() == i.owner()
}

impl Derived {
    fn of(items: &HashMap<String, Item>) -> Derived {
        let mut blocks: HashMap<String, Vec<String>> = HashMap::new();
        for i in items.values() {
            for b in i.blocked_by() {
                let ids = blocks.entry(b.clone()).or_default();
                if !ids.contains(i.id()) {
                    ids.push(i.id().clone());
                }
            }
        }
        blocks.values_mut().for_each(|v| v.sort());
        let people = items
            .values()
            .flat_map(|i| i.owner().map(String::as_str).into_iter().chain(i.workers().map(|w| w.split_once('/').map_or(w, |(p, _)| p))))
            .map(str::to_string)
            .collect();
        let median = |own: bool| {
            let mut done: Vec<i64> = items
                .values()
                .filter(|i| i.status() == Some(crate::item::Status::Done) && own_work(i) == own)
                .map(|i| i.tracked_seconds())
                // a timer from start straight to review says nothing
                .filter(|t| *t >= 600)
                .collect();
            done.sort();
            done.get(done.len() / 2).copied()
        };
        Derived { blocks, people, done_median: [median(false), median(true)] }
    }
}

impl Store {
    pub fn check_id(&self, id: &String, itself: bool) -> Result<(), Box<dyn Error>> {
        if itself && !self.items.contains_key(id) {
            return Err(error::not_found(id));
        } else if !itself && self.archived.contains(id) {
            return Err(error::invalid(format!("{} already exists in the archive.", id)));
        } else if !itself && self.items.contains_key(id) {
            return Err(error::invalid(format!("{} already exists, use cake edit.", id)));
        }
        Ok(())
    }

    pub fn check_existence(&self, item: &Item, itself: bool) -> Result<(), Box<dyn Error>> {
        self.check_id(item.id(), itself)?;
        for id in item.children() {
            if !self.items.contains_key(id) {
                return Err(error::not_found(id));
            }
        }
        if let Some(id) = item.parent() {
            if !self.items.contains_key(id) {
                return Err(error::not_found(id));
            }
        }
        Ok(())
    }

    fn items_dir(root: &Path) -> PathBuf {
        root.join("items")
    }

    fn archive_dir(root: &Path) -> PathBuf {
        Self::items_dir(root).join(ARCHIVE)
    }

    /// loads all items/**/*.md, an empty store if the directory does not exist
    #[cfg(test)]
    pub fn new(root: &Path) -> Result<Store, Box<dyn Error>> {
        Self::new_except(root, &[])
    }

    /// like `new`, but skips the files in `skip` (e.g. conflicted items)
    pub fn new_except(root: &Path, skip: &[PathBuf]) -> Result<Store, Box<dyn Error>> {
        let mut items = HashMap::new();
        let mut paths = HashMap::new();
        let dir = Self::items_dir(root);
        let archive_dir = Self::archive_dir(root);
        let mut skip_all = skip.to_vec();
        skip_all.push(archive_dir.clone());
        if dir.is_dir() {
            Self::load_dir(&dir, None, &skip_all, &mut items, &mut paths)?;
        }
        let mut archive = HashMap::new();
        if archive_dir.is_dir() {
            Self::load_dir(&archive_dir, None, skip, &mut archive, &mut paths)?;
        }
        // dropped on one side of a sync, moved on the other: into the archive
        let gone: Vec<String> = items.values().filter(|i| i.status() == Some(crate::item::Status::Dropped)).map(|i| i.id().clone()).collect();
        for id in gone {
            archive.extend(items.remove_entry(&id));
        }
        let mut store = Store {
            root: root.to_path_buf(),
            items,
            dirty: HashSet::new(),
            paths,
            archived: archive.keys().cloned().collect(),
            archive,
            archive_hit: std::cell::Cell::new(false),
            field_defs: Default::default(),
            field_errors: Default::default(),
            sums: Default::default(),
            relayout: false,
            derived: Default::default(),
        };
        // a parent that does not exist (e.g. a directory left by a merge) detaches
        let dangling: Vec<String> = store
            .items
            .values()
            .filter(|i| i.parent().is_some_and(|p| !store.items.contains_key(p)))
            .map(|i| i.id().to_owned())
            .collect();
        for id in dangling {
            store.items.get_mut(&id).unwrap().set_parent(None);
        }
        let pairs: Vec<(String, String)> = store
            .items
            .values()
            .filter_map(|i| i.parent().map(|p| (p.to_owned(), i.id().to_owned())))
            .collect();
        for (parent, child) in pairs {
            if let Some(p) = store.items.get_mut(&parent) {
                p.add_child(&child);
            }
        }
        Ok(store)
    }

    /// loads `dir` recursively; inside `<parent>/` the directory decides the parent
    fn load_dir(
        dir: &Path,
        parent: Option<&str>,
        skip: &[PathBuf],
        items: &mut HashMap<String, Item>,
        paths: &mut HashMap<String, PathBuf>,
    ) -> Result<(), Box<dyn Error>> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if name.starts_with('.') || skip.contains(&path) {
                continue;
            }
            if path.is_dir() {
                Self::load_dir(&path, Some(&name), skip, items, paths)?;
                continue;
            }
            if path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let created = std::fs::metadata(&path)?
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs() as i64;
            let mut item = Item::from_markdown(&std::fs::read_to_string(&path)?, &stem, created)
                .map_err(|e| format!("{}: {}", path.display(), e))?;
            if let Some(p) = parent {
                item.set_parent(Some(p.to_owned()));
            }
            paths.insert(item.id().to_owned(), path);
            items.insert(item.id().to_owned(), item);
        }
        Ok(())
    }

    /// items/<ancestors>/<id>.md, unknown ancestors and cycles end the chain
    pub fn item_path(&self, id: &str) -> PathBuf {
        let chain: Vec<&String> = self.ancestors(id).map(|a| a.id()).collect();
        let mut path = if self.archived.contains(id) { Self::archive_dir(&self.root) } else { Self::items_dir(&self.root) };
        for p in chain.iter().rev() {
            path.push(p);
        }
        path.join(format!("{}.md", id))
    }

    /// removes empty directories from `dir` up to the items directory
    fn prune(&self, dir: Option<&Path>) {
        let top = Self::items_dir(&self.root);
        let mut dir = dir;
        while let Some(d) = dir {
            if d == top || !d.starts_with(&top) || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }

    /// records `session` on every changed item
    pub fn add_session(&mut self, session: &str) {
        for id in &self.dirty {
            if let Some(i) = self.items.get_mut(id) {
                i.add_session(session);
            }
        }
    }

    /// writes changed items, removes deleted ones and moves files whose
    /// parent changed (with their subtree); returns touched paths
    pub fn save(&mut self) -> Result<Vec<PathBuf>, Box<dyn Error>> {
        self.reopen_archived();
        if self.dirty.is_empty() && !std::mem::take(&mut self.relayout) {
            return Ok(vec![]);
        }
        let mut touched = vec![];
        let dirty = std::mem::take(&mut self.dirty);
        for id in dirty.iter().filter(|id| !self.items.contains_key(*id)) {
            if let Some(old) = self.paths.remove(id) {
                if old.exists() {
                    std::fs::remove_file(&old)?;
                    self.prune(old.parent());
                }
                touched.push(old);
            }
        }
        let mut ids: Vec<String> = self.items.keys().cloned().collect();
        ids.sort();
        for id in ids {
            let want = self.item_path(&id);
            let old = self.paths.get(&id).cloned();
            let changed = dirty.contains(&id);
            if !changed && old.as_ref() == Some(&want) {
                continue;
            }
            let dir = want.parent().unwrap();
            std::fs::create_dir_all(dir)?;
            match &old {
                Some(o) if !changed && o.exists() => std::fs::rename(o, &want)?,
                _ => {
                    let tmp = dir.join(format!(".{}.md.tmp", id));
                    std::fs::write(&tmp, self.items[&id].to_markdown())?;
                    std::fs::rename(&tmp, &want)?;
                }
            }
            if let Some(o) = old.filter(|o| *o != want) {
                if o.exists() {
                    std::fs::remove_file(&o)?;
                }
                self.prune(o.parent());
                touched.push(o);
            }
            self.paths.insert(id, want.clone());
            touched.push(want);
        }
        Ok(touched)
    }

    /// replaces an existing item, keeps derived children; the caller checks it exists
    pub fn edit(&mut self, item: Item) {
        let id = item.id().clone();
        let parent = item.parent().map(str::to_owned);
        self.set_parent(&id, parent.as_deref());
        self.get_item_mut(&id).unwrap().set(item);
    }

    /// adds an item; the caller checks the id is new. Children it lists
    /// move below it.
    pub fn add(&mut self, item: Item) {
        self.changed();
        let id = item.id().clone();
        self.link(&id, item.parent());
        for c in item.children() {
            self.set_parent(c, Some(&id));
        }
        self.touch(&id);
        self.items.insert(id, item);
    }

    pub fn remove(&mut self, id: &str) -> Result<(), Box<dyn Error>> {
        self.changed();
        let item = self.items.remove(id).ok_or_else(|| error::not_found(id))?;
        self.unlink(id, item.parent());
        for c in item.children() {
            if let Some(i) = self.items.get_mut(c) {
                i.set_parent(None);
                self.touch(c);
            }
        }
        self.touch(id);
        Ok(())
    }

    /// `compute` once per item and load (stats call it many times)
    pub fn cached_sums(&self, id: &str, compute: impl FnOnce() -> Vec<f64>) -> Vec<f64> {
        if let Some(v) = self.sums.borrow().get(id) {
            return v.clone();
        }
        let v = compute();
        self.sums.borrow_mut().insert(id.to_string(), v.clone());
        v
    }

    pub fn field_defs(&self) -> &crate::fields::Defs {
        self.field_defs.get_or_init(|| crate::config::Config::store(&self.root).map(|c| c.fields).unwrap_or_default())
    }

    /// stored and derived free fields of an item; formula errors go to
    /// stderr once each
    pub fn fields_json(&self, item: &Item) -> serde_json::Map<String, serde_json::Value> {
        let mut m = match serde_json::to_value(item.fields()) {
            Ok(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        let (derived, errors) = crate::fields::derive(self.field_defs(), item.fields());
        m.extend(derived);
        for e in errors {
            if self.field_errors.borrow_mut().insert(e.clone()) {
                eprintln!("store config: {}", e);
            }
        }
        m
    }

    /// item json with derived blocks, ready and path
    pub fn item_json(&self, id: &str) -> Option<serde_json::Value> {
        let item = self.items.get(id)?;
        let mut m = item.to_json();
        m.insert("fields".into(), self.fields_json(item).into());
        m.insert("blocks".into(), serde_json::json!(self.blocks(id)));
        m.insert("ready".into(), self.is_ready(id).into());
        m.insert("score".into(), self.score(id, util::timestamp()).into());
        // values that come from a parent, for views that show them dim
        let mut inherited = serde_json::Map::new();
        if let Some((p, true)) = self.effective_priority(id) {
            inherited.insert("priority".into(), p.into());
        }
        if let Some((d, true)) = self.effective_deadline(id) {
            inherited.insert("deadline".into(), d.into());
        }
        if let Some((e, true)) = self.expected(id).filter(|_| item.is_open()) {
            inherited.insert("estimate".into(), e.into());
        }
        if !inherited.is_empty() {
            m.insert("inherited".into(), inherited.into());
        }
        if self.archived.contains(id) {
            m.insert("archived".into(), true.into());
        }
        let path = self.item_path(id);
        m.insert("path".into(), path.to_string_lossy().into());
        Some(serde_json::Value::Object(m))
    }

    /// full id for an exact id or a unique prefix (at least 2 chars);
    /// unknown input is returned unchanged, so the caller reports not_found
    pub fn resolve(&self, input: &str) -> Result<String, Box<dyn Error>> {
        if self.items.contains_key(input) {
            return Ok(input.to_string());
        }
        if self.archive.contains_key(input) {
            self.archive_hit.set(true);
            return Ok(input.to_string());
        }
        if input.chars().count() < 2 {
            return Ok(input.to_string());
        }
        let mut matches: Vec<&String> = self.items.keys().filter(|k| k.starts_with(input)).collect();
        // archived ids only when no open one matches
        if matches.is_empty() {
            matches = self.archive.keys().filter(|k| k.starts_with(input)).collect();
            if matches.len() == 1 {
                self.archive_hit.set(true);
            }
        }
        matches.sort();
        match matches.len() {
            0 => Ok(input.to_string()),
            1 => {
                crate::out::debug(&format!("id {} → {}", input, matches[0]));
                Ok(matches[0].clone())
            }
            _ => Err(error::coded(
                "ambiguous_id",
                format!("{} matches {}", input, matches.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(", ")),
            )),
        }
    }

    /// resolves every id of a comma separated list
    pub fn resolve_list(&self, input: &str) -> Result<String, Box<dyn Error>> {
        Ok(input.split(',').map(|i| self.resolve(i.trim())).collect::<Result<Vec<_>, _>>()?.join(","))
    }

    /// shortest unique prefix of every id, at least 2 chars
    pub fn short_ids(&self) -> HashMap<String, String> {
        let mut ids: Vec<&String> = self.items.keys().collect();
        ids.sort();
        let common = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
        (0..ids.len())
            .map(|n| {
                let before = if n > 0 { common(ids[n - 1], ids[n]) } else { 0 };
                let after = ids.get(n + 1).map_or(0, |next| common(ids[n], next));
                let len = (before.max(after) + 1).max(2);
                (ids[n].clone(), ids[n].chars().take(len).collect())
            })
            .collect()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn get_item(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }

    /// the item to change; it is written on save
    pub fn get_item_mut(&mut self, id: &str) -> Option<&mut Item> {
        if !self.items.contains_key(id) {
            return None;
        }
        self.changed();
        self.touch(id);
        self.items.get_mut(id)
    }

    /// `id` is written on save, changed or not
    pub fn touch(&mut self, id: &str) {
        self.dirty.insert(id.to_owned());
    }

    fn derived(&self) -> &Derived {
        self.derived.get_or_init(|| Derived::of(&self.items))
    }

    /// items changed: derived relations are built again when needed
    fn changed(&mut self) {
        self.derived.take();
    }

    /// everyone who owns an item or tracked time here, without agents
    pub fn people(&self) -> &HashSet<String> {
        &self.derived().people
    }

    /// the ids of the items `id` blocks, sorted
    pub fn blocks(&self, id: &str) -> &[String] {
        self.derived().blocks.get(id).map_or(&[], |v| v.as_slice())
    }

    pub fn get(&self) -> &HashMap<String, Item> {
        &self.items
    }
}
