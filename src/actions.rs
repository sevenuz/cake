//! the changes the form makes, each in one go: the store loaded fresh
//! under its lock (agents keep working in between), the item changed,
//! saved and committed once, with the commit message the same `cake`
//! command would get.

use crate::commands::{self, EditOptions, Report};
use crate::config::Config;
use crate::item::Status;
use crate::selector::Selector;
use crate::session::StoreSession;
use crate::store::Store;
use crate::{error, out, stores, util};
use std::error::Error;
use std::path::Path;

/// how an item was before this run's first change, for undo
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    /// "note" for none
    pub status: String,
    pub who: Option<String>,
    pub prio: Option<u64>,
    pub due: Option<String>,
    pub deadline: Option<String>,
    pub tags: Vec<String>,
}

/// one change to an item
#[derive(Debug)]
pub enum Change {
    Status(&'static str),
    Who(Option<String>),
    Prio(Option<u64>),
    Due(Option<String>),
    /// a note that comes back to the inbox on that day
    Later(String),
    Deadline(Option<String>),
    /// `a,~b` as for `cake edit --tag`
    Tags(String),
    /// expected work, `-` clears
    Est(String),
    /// to the store of that name
    Move(String),
    /// a new id; children, blockers and links follow
    Rename(String),
    /// under another item, `-` the top level
    Parent(String),
    Timer(bool),
    /// news: back to you; its timer stops
    Hold,
    /// answer: an option's text or own words
    Answer(String),
    /// review, not ok yet: back to the user as a task tagged discuss, with
    /// what bothers them (may be empty)
    Talk(String),
    Undo(Before),
}

/// the commands' "3 started." lines stay off the form's screen
struct Quiet(bool);

impl Quiet {
    fn new() -> Quiet {
        let was = out::json();
        out::set_json(true);
        Quiet(was)
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        out::set_json(self.0);
    }
}

fn one(id: &str) -> Selector {
    Selector { ids: vec![id.to_string()], ..Default::default() }
}

/// `cake set <status> <id> [-m note]`: a task gets its default owner
fn set(config: &Config, store: &mut Store, id: &str, status: &str, note: Option<String>) -> Result<(), Box<dyn Error>> {
    let name = if status == "drop" { "dropped" } else { status };
    match Status::parse(name).map_err(error::invalid)? {
        None => {
            commands::to_note(store, one(id), &[])?;
        }
        Some(Status::Task) => {
            let report = commands::set_status(store, one(id), Status::Task, note, &[])?;
            commands::default_owner(store, &report, &config.user(store.root()));
        }
        Some(Status::Dropped) => {
            commands::archive_items(config, store, one(id), note, &[], false)?;
        }
        Some(Status::Done) => {
            commands::done(config, store, one(id), note, &[])?;
        }
        Some(st) => {
            commands::set_status(store, one(id), st, note, &[])?;
        }
    }
    Ok(())
}

/// for the form: a closed item that went to its owner instead
fn with_owner(store: &Store, id: &str) -> Option<String> {
    let item = store.get_item(id).filter(|i| i.status() == Some(Status::Review))?;
    Some(format!("to {} for review", item.owner()?))
}

fn edit(config: &Config, store: &mut Store, id: &str, options: EditOptions) -> Result<(), Box<dyn Error>> {
    commands::edit(config, store, &[id.to_string()], options)?;
    Ok(())
}

/// the `cake` command line the change stands for, for the commit message
fn command(id: &str, change: &Change, user: &str) -> Vec<String> {
    let opt = |v: &Option<String>| v.clone().unwrap_or("-".into());
    let v: Vec<String> = match change {
        Change::Status(s) => vec!["set".into(), s.to_string(), id.into()],
        Change::Who(w) => vec!["edit".into(), id.into(), "--assignee".into(), opt(w)],
        Change::Prio(p) => vec!["edit".into(), id.into(), "--prio".into(), p.unwrap_or(0).to_string()],
        Change::Due(d) => vec!["edit".into(), id.into(), "--due".into(), opt(d)],
        Change::Later(d) => vec!["set".into(), "note".into(), id.into(), "--due".into(), d.clone()],
        Change::Deadline(d) => vec!["edit".into(), id.into(), "--deadline".into(), opt(d)],
        Change::Tags(t) => vec!["edit".into(), id.into(), "--tag".into(), t.clone()],
        Change::Est(e) => vec!["edit".into(), id.into(), "--est".into(), e.clone()],
        Change::Move(to) => vec!["mv".into(), id.into(), "--to-store".into(), to.clone()],
        Change::Rename(new) => vec!["rename".into(), id.into(), new.clone()],
        Change::Parent(p) => vec!["edit".into(), id.into(), "--parent".into(), p.clone()],
        Change::Timer(start) => vec![if *start { "start" } else { "stop" }.into(), id.into()],
        Change::Hold => vec!["edit".into(), id.into(), "--assignee".into(), user.into()],
        Change::Answer(text) => vec!["set".into(), "done".into(), id.into(), "-m".into(), format!("answer: {}", text)],
        Change::Talk(_) => vec!["set".into(), "task".into(), id.into(), "--tag".into(), "discuss".into()],
        Change::Undo(b) => vec!["set".into(), b.status.clone(), id.into()],
    };
    v
}

/// applies `change` to item `id` of the store at `root` in one store
/// session and one commit; a field set on an inbox item makes it a task
/// first, with the default who `sort_who` (None: nobody). The result line
/// for the form ("to discuss", "now <id>"), empty for most changes.
pub fn apply(config: &Config, root: &Path, id: &str, change: &Change, sort_who: Option<&str>) -> Result<String, Box<dyn Error>> {
    let _quiet = Quiet::new();
    let user = config.user(root);
    let mut session = StoreSession::open(config, root, true)?;
    let store = &mut session.store;
    if store.is_archived(id) {
        store.include_archive();
        // another decision on an item just dropped
        if matches!(change, Change::Status(_) | Change::Undo(_)) && store.get_item(id).is_some_and(|i| i.status() == Some(Status::Dropped)) {
            store.restore_tree(id);
        }
    }
    let item = store.get_item(id).ok_or_else(|| error::not_found(id))?;
    let (inbox, unassigned, running) = (item.status() == Some(Status::Inbox), item.assignee().is_none(), item.is_started());
    let now_tags = item.tags().clone();
    let to_task = |store: &mut Store| -> Result<(), Box<dyn Error>> {
        if inbox {
            set(config, store, id, "task", None)?;
            if let (true, Some(w)) = (unassigned, sort_who) {
                edit(config, store, id, EditOptions { assignee: Some(w.to_string()), ..Default::default() })?;
            }
        }
        Ok(())
    };
    let opt = |v: &Option<String>| v.clone().unwrap_or("-".into());
    let message = crate::commit_message(&command(id, change, &user), config.agent());
    let result = match change {
        Change::Status("task") => {
            to_task(store)?;
            String::new()
        }
        Change::Status(s) => {
            set(config, store, id, s, None)?;
            with_owner(store, id).filter(|_| *s == "done").unwrap_or_default()
        }
        Change::Who(w) => {
            to_task(store)?;
            edit(config, store, id, EditOptions { assignee: Some(opt(w)), ..Default::default() })?;
            String::new()
        }
        Change::Talk(text) => {
            // the body keeps the work so far (the review note above); this
            // line says what bothers the user
            let head = format!("discuss ({})", user);
            let line = if text.trim().is_empty() { head } else { format!("{}: {}", head, text.trim()) };
            set(config, store, id, "task", Some(line))?;
            edit(config, store, id, EditOptions { tags: Some("discuss".into()), assignee: Some(user.clone()), ..Default::default() })?;
            "to discuss".into()
        }
        Change::Est(e) => {
            edit(config, store, id, EditOptions { estimate: Some(e.clone()), ..Default::default() })?;
            String::new()
        }
        Change::Tags(t) => {
            edit(config, store, id, EditOptions { tags: Some(t.clone()), ..Default::default() })?;
            String::new()
        }
        Change::Prio(p) => {
            to_task(store)?;
            edit(config, store, id, EditOptions { priority: Some(p.unwrap_or(0)), ..Default::default() })?;
            String::new()
        }
        Change::Due(d) => {
            to_task(store)?;
            edit(config, store, id, EditOptions { due: Some(opt(d)), ..Default::default() })?;
            String::new()
        }
        Change::Later(d) => {
            set(config, store, id, "note", None)?;
            edit(config, store, id, EditOptions { due: Some(d.clone()), ..Default::default() })?;
            format!("back on {}", d)
        }
        Change::Deadline(d) => {
            to_task(store)?;
            edit(config, store, id, EditOptions { deadline: Some(opt(d)), ..Default::default() })?;
            String::new()
        }
        Change::Parent(p) => {
            edit(config, store, id, EditOptions { parent: Some(p.clone()), ..Default::default() })?;
            if p == "-" { "at the top level".into() } else { format!("under {}", p) }
        }
        Change::Rename(new) => {
            commands::rename(store, id, new)?;
            format!("now {}", new)
        }
        Change::Move(to) => {
            let target = stores::resolve(&stores::load()?, to)?;
            commands::mv_to_store(config, store, id, &target, &message)?;
            format!("moved to {}", to)
        }
        Change::Timer(true) => {
            crate::agent::Policy::new(config).check_start(store, &config.user(store.root()))?;
            commands::start(config, store, one(id))?;
            String::new()
        }
        Change::Timer(false) => {
            commands::stop(config, store, one(id))?;
            String::new()
        }
        Change::Hold => {
            edit(config, store, id, EditOptions { assignee: Some(user.clone()), ..Default::default() })?;
            if running {
                store.get_item_mut(id).ok_or_else(|| error::not_found(id))?.stop_side(&user);
            }
            "stopped: back to you".into()
        }
        Change::Answer(text) => {
            set(config, store, id, "done", Some(format!("answer: {}", text)))?;
            with_owner(store, id).map_or(text.clone(), |w| format!("{} · {}", text, w))
        }
        Change::Undo(b) => {
            // exactly as it was, also someone else's that was done
            if b.status == "done" {
                commands::set_status(store, one(id), Status::Done, None, &[])?;
            } else {
                set(config, store, id, &b.status, None)?;
            }
            let back = EditOptions { assignee: Some(opt(&b.who)), priority: Some(b.prio.unwrap_or(0)), due: Some(opt(&b.due)), deadline: Some(opt(&b.deadline)), ..Default::default() };
            edit(config, store, id, back)?;
            let tags: Vec<String> = b.tags.iter().cloned().chain(now_tags.iter().filter(|t| !b.tags.contains(t)).map(|t| format!("~{}", t))).collect();
            if !tags.is_empty() {
                edit(config, store, id, EditOptions { tags: Some(tags.join(",")), ..Default::default() })?;
            }
            String::new()
        }
    };
    session.finish(&message)?;
    Ok(result)
}

/// `cake add -m <body> [-p parent]` into the store at `root`: the new id
pub fn add(config: &Config, root: &Path, body: &str, parent: Option<&str>) -> Result<String, Box<dyn Error>> {
    let _quiet = Quiet::new();
    let mut session = StoreSession::open(config, root, true)?;
    let options = commands::AddOptions { parent: parent.map(String::from), ..Default::default() };
    let Report::Items(ids) = commands::add(config, &mut session.store, Some(body.to_string()), options)? else { return Err(error::invalid("add: no item")) };
    let mut args = vec!["add".to_string(), "-m".into(), body.to_string()];
    if let Some(p) = parent {
        args.extend(["-p".into(), p.to_string()]);
    }
    session.finish(&crate::commit_message(&args, config.agent()))?;
    Ok(ids.into_iter().next().unwrap_or_default())
}

/// a span of time in the form into the session log of `root`
pub fn log_form_time(config: &Config, root: &Path, start: i64, end: i64) -> Result<(), Box<dyn Error>> {
    let _lock = util::lock(root, false)?;
    let (start, end) = (start.to_string(), end.to_string());
    commands::log_add(config, root, commands::LogSpan { start: &start, end: &end, who: None, kind: "cake", session: None, item: None })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Sandbox;
    use serial_test::serial;

    fn store_with(sandbox: &Sandbox, items: &[(&str, &str)]) -> std::path::PathBuf {
        let root = sandbox.path().join("s/.cake");
        std::fs::create_dir_all(root.join("items")).unwrap();
        let config = Config::default();
        for (id, text) in items {
            let mut s = StoreSession::open(&config, &root, true).unwrap();
            commands::add(&config, &mut s.store, Some(text.to_string()), commands::AddOptions { id: Some(id.to_string()), ..Default::default() }).unwrap();
            s.finish("add").unwrap();
        }
        root
    }

    #[test]
    #[serial]
    fn a_field_on_an_inbox_item_makes_it_a_task_in_one_save() {
        let sandbox = Sandbox::new();
        let root = store_with(&sandbox, &[("idea", "# an idea")]);
        let config = Config::default();
        apply(&config, &root, "idea", &Change::Prio(Some(2)), Some("ai")).unwrap();
        let store = Store::new(&root).unwrap();
        let i = store.get_item("idea").unwrap();
        assert_eq!((i.status(), i.assignee().map(String::as_str), i.priority()), (Some(Status::Task), Some("ai"), Some(2)));
        assert!(apply(&config, &root, "gone", &Change::Hold, None).is_err(), "an unknown id changes nothing");
    }

    #[test]
    #[serial]
    fn undo_puts_status_fields_and_tags_back() {
        let sandbox = Sandbox::new();
        let root = store_with(&sandbox, &[("x", "# x")]);
        let config = Config::default();
        let before = Before { status: "inbox".into(), who: None, prio: None, due: None, deadline: None, tags: vec![] };
        apply(&config, &root, "x", &Change::Talk("hm".into()), None).unwrap();
        let store = Store::new(&root).unwrap();
        assert!(store.get_item("x").unwrap().tags().contains(&"discuss".to_string()));
        apply(&config, &root, "x", &Change::Undo(before), None).unwrap();
        let store = Store::new(&root).unwrap();
        let i = store.get_item("x").unwrap();
        assert_eq!((i.status(), i.assignee(), i.tags().len()), (Some(Status::Inbox), None, 0));

        // a note that is due: sorted loses the date, undo brings both back
        apply(&config, &root, "x", &Change::Later("2020-01-01".into()), None).unwrap();
        let due = |root: &Path| Store::new(root).unwrap().get_item("x").map(|i| (i.status(), i.is_back(), i.due().cloned())).unwrap();
        let back = (Some(Status::Inbox), true, Some("2020-01-01".to_string()));
        assert_eq!(due(&root), back);
        let before = Before { status: "note".into(), who: None, prio: None, due: Some("2020-01-01".into()), deadline: None, tags: vec![] };
        apply(&config, &root, "x", &Change::Status("task"), None).unwrap();
        assert_eq!(due(&root), (Some(Status::Task), false, None));
        apply(&config, &root, "x", &Change::Undo(before), None).unwrap();
        assert_eq!(due(&root), back);

        let id = add(&config, &root, "# new one", Some("x")).unwrap();
        assert_eq!(Store::new(&root).unwrap().get_item(&id).unwrap().parent(), Some("x"));
    }
}
