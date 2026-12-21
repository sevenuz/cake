use crate::config::Config;
use crate::item::{Item, Status};
use crate::store::Store;
use crate::view;
use crate::selector::Selector;
use crate::{error, git, out, say, style, util};
use std::error::Error;
use std::collections::HashSet;
use std::fs;
use crate::resolve::Outcome;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;
use crate::theme;
use ratatui::style::{Modifier, Style};

/// a new item, besides its content
#[derive(Default)]
pub struct AddOptions {
    /// a custom id, default: a random one
    pub id: Option<String>,
    /// the parent, "-" the top level; None: the goal of a linked dir
    pub parent: Option<String>,
    /// -g: never the goal of a linked dir
    pub global: bool,
    /// items moved under the new one
    pub children: Vec<String>,
    pub tags: Vec<String>,
    /// a task right away, or a note; else the inbox
    pub task: bool,
    pub note: bool,
    /// me, ai, a name, - (nobody)
    pub assignee: Option<String>,
    /// default: the parent's owner, for a task you
    pub owner: Option<String>,
    pub due: Option<String>,
    pub deadline: Option<String>,
    pub priority: Option<u64>,
    pub estimate: Option<String>,
    pub blocked_by: Vec<String>,
}

/// what a command reports, printed as json with `--json`
pub enum Report {
    None,
    /// items after the command, by id
    Items(Vec<String>),
    /// like Items, without body
    Brief(Vec<String>),
    /// one item with more keys, e.g. its diff
    ItemWith(String, serde_json::Map<String, serde_json::Value>),
    /// ids of removed items
    Removed(Vec<String>),
    Value(serde_json::Value),
}

fn store_report(root: &Path) -> Report {
    Report::Value(serde_json::json!({ "store": root }))
}

/// adds an item with `content` (from -m or the editor)
pub fn add(config: &Config, store: &mut Store, content: Option<String>, options: AddOptions) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("add {:?} under {:?}, content: {:?}", options.id, options.parent, content));
    let content = content.ok_or_else(|| error::invalid("No content, use -m TEXT (- for stdin)."))?;
    let root = store.root().to_path_buf();
    // -p - : the top level; no -p: the goal of the linked dir
    let parent = match options.parent.as_deref() {
        Some("-") => None,
        Some(p) => Some(p.to_string()),
        None if options.global => None,
        None => default_parent(store),
    };
    let id = match options.id {
        Some(id) => id,
        None => util::free_id(|id| store.get_item(id).is_some() || store.is_archived(id) || id == crate::store::ARCHIVE),
    };
    util::check_id(&id)?;
    let mut item = Item::new(id.clone(), options.children, parent.as_deref().and_then(|p| util::split_list(p).into_iter().next()), options.tags);
    store.check_existence(&item, false)?;
    if let Some(missing) = options.blocked_by.iter().find(|i| store.get_item(i).is_none()) {
        return Err(error::not_found(missing));
    }
    let status = if options.task {
        Some(Status::Task)
    } else if options.note {
        None
    } else {
        Some(Status::Inbox)
    };
    if let Some(st) = status {
        item.set_status(st);
    }
    item.set_assignee(options.assignee.as_deref().map(|w| config.who(&root, w)).transpose()?.flatten());
    // subtasks are reviewed by whoever owns the parent
    let parent_owner = item.parent().and_then(|p| store.get_item(p)).and_then(|p| p.owner().cloned());
    let owner = match options.owner.as_deref() {
        Some(w) => config.who(&root, w)?,
        None => parent_owner.or_else(|| (status == Some(Status::Task)).then(|| config.user(&root))),
    };
    item.set_owner(owner);
    item.set_due(options.due).map_err(error::invalid)?;
    item.set_deadline(options.deadline).map_err(error::invalid)?;
    item.set_priority(options.priority).map_err(error::invalid)?;
    item.set_estimate(options.estimate).map_err(error::invalid)?;
    item.set_blocked_by(options.blocked_by);
    item.set_by(config.author(&root));
    item.set_content(content);
    out::debug(item.content());
    store.add(item);
    view::print_items(config, store, std::slice::from_ref(&id))?;
    Ok(Report::Items(vec![id]))
}

/// the goal the dir we run in is linked to, when the link is to this store
fn linked_goal(store: &Store) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let (linked, parent) = crate::stores::link_of(&crate::stores::load().ok()?, &cwd)?;
    let same = |a: &Path| fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    if same(&linked) != same(store.root()) {
        return None;
    }
    parent
}

/// the default goal of the dir we run in, when it links to this store; a
/// goal that is gone: the top level, with a warning
fn default_parent(store: &Store) -> Option<String> {
    let parent = linked_goal(store)?;
    out::debug(&format!("scope: goal {} (this dir is linked to it in stores.json)", parent));
    if store.get_item(&parent).is_none() {
        eprintln!("the goal {} of this dir is gone: added at the top level (cake --store … init --parent <id> to fix)", parent);
        return None;
    }
    Some(parent)
}

/// what `cake edit` changes; `priority` 0 and "-" for dates, estimate,
/// assignee and owner clear the field
#[derive(Default)]
pub struct EditOptions {
    /// (item as markdown before, after) from `edit_in_editor`
    pub edited: Option<(String, String)>,
    pub body: Option<String>,
    pub priority: Option<u64>,
    pub due: Option<String>,
    pub deadline: Option<String>,
    pub estimate: Option<String>,
    /// me, ai, a name, - (nobody)
    pub assignee: Option<String>,
    pub owner: Option<String>,
    /// a,~b adds a, removes b
    pub tags: Option<String>,
    /// free fields: KEY=VALUE set, KEY=VALUE added, KEY removed
    pub set: Vec<String>,
    pub add: Vec<String>,
    pub unset: Vec<String>,
    /// x,~y: x blocks, y no longer
    pub blocked_by: Option<String>,
    /// - detaches
    pub parent: Option<String>,
    pub comment: Option<String>,
    /// git commits of the work, ~hash removes one
    pub commits: Vec<String>,
}

impl EditOptions {
    /// changes to the body or the plain header fields
    fn changes_fields(&self) -> bool {
        self.body.is_some()
            || self.priority.is_some()
            || self.due.is_some()
            || self.deadline.is_some()
            || self.estimate.is_some()
            || self.assignee.is_some()
            || self.owner.is_some()
    }

    /// nothing asked for: one item opens in the editor
    pub fn is_empty(&self) -> bool {
        !self.changes_fields()
            && self.edited.is_none()
            && self.tags.is_none()
            && self.set.is_empty()
            && self.add.is_empty()
            && self.unset.is_empty()
            && self.blocked_by.is_none()
            && self.parent.is_none()
            && self.comment.is_none()
            && self.commits.is_empty()
    }
}

/// the file an item is edited in: one per item, so a refused edit is not
/// overwritten by the next edit of another item
pub fn edit_path(id: &str) -> PathBuf {
    std::env::temp_dir().join(edit_file_name(id))
}

fn edit_file_name(id: &str) -> String {
    format!("cake-edit-{}.md", id)
}

/// exit code of `cake edit` after a refused save was discarded: the form
/// and the dashboard return without waiting for a key
pub const EDIT_DISCARDED: i32 = 3;

/// a refusal shown in the reopened text, as a YAML comment in the header
const NOTE: &str = "# cake: ";

/// opens the item file (frontmatter and body) in the editor, without the
/// lock, so other cake commands keep working meanwhile; the resolved id and
/// (text before, text saved)
pub fn edit_in_editor(config: &Config, root: &Path, id: &str) -> Result<(String, (String, String)), Box<dyn Error>> {
    let store = Store::new_except(root, &[])?;
    let id = store.resolve(id)?;
    let text = store.get_item(&id).ok_or_else(|| error::not_found(&id))?.to_markdown();
    if !std::io::stdin().is_terminal() || out::json() {
        return Err(error::invalid("cake edit without -m/--prio/--due needs a terminal and no --json."));
    }
    let edited = open_editor(config, &id, &text)?;
    Ok((id, (text, edited)))
}

/// `text` in the editor; `# cake:` notes cake put in are dropped again
fn open_editor(config: &Config, id: &str, text: &str) -> Result<String, Box<dyn Error>> {
    let edited = util::input_from_external_editor(&config.editor, &edit_file_name(id), Some(&text.to_string()))?;
    Ok(strip_notes(&edited))
}

/// `text` with `# cake: <message>` as the first header line; unchanged
/// without a header, where the note would become the title
fn add_note(text: &str, message: &str) -> String {
    match text.split_once('\n') {
        Some((first, rest)) if first.trim_end() == "---" => {
            format!("{}\n{}{}\n{}", first, NOTE, message.replace('\n', " "), rest)
        }
        _ => text.to_string(),
    }
}

/// `text` without the `# cake:` notes right after its first header line
fn strip_notes(text: &str) -> String {
    match text.split_once('\n') {
        Some((first, mut rest)) if first.trim_end() == "---" => {
            while let Some(r) = rest.strip_prefix(NOTE) {
                rest = r.split_once('\n').map_or("", |(_, r)| r);
            }
            format!("{}\n{}", first, rest)
        }
        _ => text.to_string(),
    }
}

/// after a refused editor save: shows `refused`, then `e` opens the editor
/// again with the saved text (the new text saved), any other key discards
/// it, which ends cake with EDIT_DISCARDED
pub fn edit_again(config: &Config, id: &str, (text, edited): &(String, String), refused: &dyn Error) -> Result<(String, String), Box<dyn Error>> {
    use ratatui::crossterm::{event::KeyCode, style::Stylize};
    let path = edit_path(id);
    eprintln!("Error: {}", refused.to_string().red());
    eprintln!("e: edit again with your text, any other key: discard it (kept in {})", path.display());
    if crate::tui::key() != Some(KeyCode::Char('e')) {
        eprintln!("Discarded, nothing written. Your text: {}", path.display());
        std::process::exit(EDIT_DISCARDED);
    }
    let again = open_editor(config, id, &add_note(edited, &refused.to_string()))?;
    Ok((text.clone(), again))
}

/// applies `options` to every item of `ids`; an editor result is refused
/// if the item changed meanwhile
pub fn edit(config: &Config, store: &mut Store, ids: &[String], options: EditOptions) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("edit {:?}", ids));
    let root = store.root().to_path_buf();
    let defs = Config::store(&root)?.fields;
    let pair = |kv: &String| -> Result<(String, serde_yaml_ng::Value), Box<dyn Error>> {
        let (k, v) = kv.split_once('=').ok_or_else(|| error::invalid(format!("'{}': use KEY=VALUE", kv)))?;
        let k = k.trim().to_string();
        let v = crate::fields::typed(&defs, &k, v.trim()).map_err(error::invalid)?;
        Ok((k, v))
    };
    let sets = options.set.iter().map(pair).collect::<Result<Vec<_>, _>>()?;
    let adds = options.add.iter().map(pair).collect::<Result<Vec<_>, _>>()?;
    let assignee = options.assignee.as_deref().map(|w| config.who(&root, w)).transpose()?;
    let owner = options.owner.as_deref().map(|w| config.who(&root, w)).transpose()?;
    let (tag, untag) = options.tags.as_deref().map(util::split_marked).unwrap_or_default();
    let (block, unblock) = options.blocked_by.as_deref().map(util::split_marked).unwrap_or_default();
    let mut done = vec![];
    for id in ids {
        store.get_item(id).ok_or_else(|| error::not_found(id))?;
        let mut id = id.clone();
        if options.changes_fields() {
            edit_fields(config, store, &id, &options, &assignee, &owner)?;
            view::print_items(config, store, std::slice::from_ref(&id))?;
        } else if let Some(edited) = &options.edited {
            id = apply_edited(config, store, &id, edited)?;
        }
        let id = &id;
        done.push(id.clone());
        let item = store.get_item_mut(id).unwrap();
        for (k, v) in &sets {
            item.set_field(k, v.clone()).map_err(error::invalid)?;
        }
        for (k, v) in &adds {
            let list = crate::fields::is_list(&defs, k, item.field(k));
            item.add_field(k, v.clone(), list).map_err(error::invalid)?;
        }
        for k in &options.unset {
            item.unset_field(k).map_err(error::invalid)?;
        }
        if options.tags.is_some() {
            item.append_tags(tag.clone()).remove_tags(untag.clone());
        }
        item.add_commits(&options.commits);
        if !block.is_empty() {
            store.block(id, &block)?;
        }
        if !unblock.is_empty() {
            store.unblock(id, &unblock)?;
        }
        if let Some(p) = &options.parent {
            store.move_item(id, (p != "-").then_some(p.as_str()))?;
        }
        if let Some(c) = &options.comment {
            comment(store, id, &config.author(&root), c)?;
        }
    }
    Ok(Report::Items(done))
}

/// body and plain header fields of `id`
fn edit_fields(
    config: &Config,
    store: &mut Store,
    id: &str,
    options: &EditOptions,
    assignee: &Option<Option<String>>,
    owner: &Option<Option<String>>,
) -> Result<(), Box<dyn Error>> {
    let mut item = store.get_item(id).unwrap().clone();
    if let Some(body) = &options.body {
        item.set_content(body.clone());
    }
    if let Some(p) = options.priority {
        item.set_priority(Some(p).filter(|p| *p != 0)).map_err(error::invalid)?;
    }
    let value = |v: &Option<String>| v.clone().filter(|v| v != "-");
    if options.due.is_some() {
        item.set_due(value(&options.due)).map_err(error::invalid)?;
    }
    if options.deadline.is_some() {
        item.set_deadline(value(&options.deadline)).map_err(error::invalid)?;
    }
    if options.estimate.is_some() {
        item.set_estimate(value(&options.estimate)).map_err(error::invalid)?;
    }
    let me = config.user(store.root());
    if let Some(o) = owner {
        if let Some(current) = item.owner().filter(|c| Some(*c) != o.as_ref() && **c != me).cloned() {
            // cake give hands over owner and assignee together
            if assignee.as_ref() != Some(o) {
                return Err(error::invalid(format!("Only {} changes the owner of {}. To take it over: cake give {} me.", current, id, id)));
            }
            item.append_log(&format!("owner {} → {} ({})", current, o.as_deref().unwrap_or("-"), config.author(store.root())));
        }
        item.set_owner(o.clone());
    }
    if let Some(a) = assignee {
        item.set_assignee(a.clone());
    }
    // now someone else's: your timer and your agents' stop
    let sc = Config::store(store.root())?;
    let given = owner.as_ref().is_some_and(|o| o.as_ref().is_some_and(|o| *o != me))
        || assignee.as_ref().is_some_and(|a| a.as_ref().is_some_and(|a| *a != me && store.is_person(a, &sc)));
    if given {
        item.stop_side(&me);
    }
    store.get_item_mut(id).unwrap().set(item);
    Ok(())
}

/// the item as written in the editor, refused if it changed meanwhile.
/// Every changed field goes through the code of the command that sets it,
/// with its checks: assignee and owner like --assignee/--owner, dates like
/// --due/--deadline, the parent like --parent, blockers like
/// --blocked-by, the status like cake done/review/task/note; a new `id:`
/// renames it like `cake rename`. Any error: nothing is written. The id it
/// has now.
fn apply_edited(config: &Config, store: &mut Store, id: &str, (text, edited): &(String, String)) -> Result<String, Box<dyn Error>> {
    let old = store.get_item(id).unwrap().clone();
    if old.to_markdown() != *text {
        return Err(error::conflict(format!(
            "{} changed while you were editing it, nothing written. Your version: {}",
            id,
            edit_path(id).display()
        )));
    }
    if crate::item::unclosed_header(edited) {
        return Err(error::invalid("The header is not closed: end it with a line of only ---."));
    }
    if edited == text {
        say!("{} unchanged.", id);
        return Ok(id.to_string());
    }
    let mut new = Item::from_markdown(edited, id, old.timestamp())?;
    let new_id = new.id().clone();
    new.set_id(id.to_string());
    let root = store.root().to_path_buf();
    let me = config.user(&root);
    let field = |name: &str, e: Box<dyn Error>| -> Box<dyn Error> { error::invalid(format!("{}: {}", name, e)) };
    check_edited_time(&old, &new, &me)?;
    if new.closed() != old.closed() && new.stored_status() == old.stored_status() {
        return Err(error::invalid(format!(
            "closed: set by cake done and cake drop, not written; change the status, or bring a dropped item back with cake archive --back {}.",
            id
        )));
    }
    // body, title, tags, estimate, prio, commits and free fields as written;
    // the rest below, through the commands
    let mut plain = new.clone();
    plain.keep_checked_fields(&old);
    let defs = Config::store(&root)?.fields;
    for (k, v) in new.fields() {
        let key = crate::fields::text(k).unwrap_or_default();
        if old.field(&key) == Some(v) || !defs.contains_key(&key) {
            continue;
        }
        if let Some(raw) = crate::fields::text(v) {
            let typed = crate::fields::typed(&defs, &key, &raw).map_err(error::invalid)?;
            plain.set_field(&key, typed).map_err(error::invalid)?;
        }
    }
    store.edit(plain);
    // assignee, owner and dates as their flags
    let dash = |v: Option<&String>| Some(v.cloned().unwrap_or("-".into()));
    let mut flags = EditOptions::default();
    if new.due() != old.due() {
        flags.due = dash(new.due());
    }
    if new.deadline() != old.deadline() {
        flags.deadline = dash(new.deadline());
    }
    let who = |v: Option<&String>| -> Result<Option<Option<String>>, Box<dyn Error>> { Ok(Some(config.who(&root, v.map_or("-", |s| s.as_str()))?)) };
    let assignee = if new.assignee() != old.assignee() { who(new.assignee())? } else { None };
    let owner = if new.owner() != old.owner() { who(new.owner())? } else { None };
    edit_fields(config, store, id, &flags, &assignee, &owner)?;
    if new.parent() != old.parent() {
        store.move_item(id, new.parent()).map_err(|e| field("parent", e))?;
    }
    if new.blocked_by() != old.blocked_by() {
        let added: Vec<String> = new.blocked_by().iter().filter(|b| !old.blocked_by().contains(b)).cloned().collect();
        let removed: Vec<String> = old.blocked_by().iter().filter(|b| !new.blocked_by().contains(b)).cloned().collect();
        store.unblock(id, &removed)?;
        if added.iter().any(|b| b == id) {
            return Err(error::invalid(format!("blocked_by: {} cannot wait for itself.", id)));
        }
        store.block(id, &added).map_err(|e| field("blocked_by", e))?;
    }
    if new.participants() != old.participants() || new.intervals() != old.intervals() {
        store.get_item_mut(id).unwrap().set_timetrack_of(&new);
    }
    // the status last: done and review look at the open tasks in it
    if new.stored_status() != old.stored_status() {
        let one = Selector { ids: vec![id.to_string()], ..Default::default() };
        match new.stored_status() {
            None => {
                to_note(store, one, &[])?;
            }
            Some(Status::Done) => {
                done(config, store, one, None, &[])?;
            }
            Some(Status::Review) => {
                review(config, store, one, None, &[])?;
            }
            Some(Status::Task) => {
                let report = set_status(store, one, Status::Task, None, &[])?;
                default_owner(store, &report, &me);
            }
            Some(st) => {
                set_status(store, one, st, None, &[])?;
            }
        }
    }
    if new_id != id {
        rename(store, id, &new_id)?;
    }
    view::print_items(config, store, std::slice::from_ref(&new_id))?;
    Ok(new_id)
}

/// tracked time in the editor: your own and your agents' can be corrected,
/// nobody else's; a timer is started with cake start, not written
fn check_edited_time(old: &Item, new: &Item, me: &str) -> Result<(), Box<dyn Error>> {
    let mut who: Vec<&str> = old.participants();
    who.extend(new.participants().into_iter().filter(|w| !old.participants().contains(w)));
    for w in who {
        let (before, after) = (old.intervals_by(w), new.intervals_by(w));
        if before == after {
            continue;
        }
        if w != me && !crate::item::is_agent_of(w, me) {
            return Err(error::invalid(format!("time: the time of {} is theirs to change, nothing written.", w)));
        }
        let running = |l: &[&crate::item::Interval]| l.iter().filter(|t| t.end.is_none()).map(|t| t.start).collect::<Vec<_>>();
        if running(&after).iter().any(|s| !running(&before).contains(s)) {
            return Err(error::invalid("time: a timer is started with cake start, not written; give the interval an end.".to_string()));
        }
    }
    Ok(())
}

/// ids for commands that change items: refuses an empty selector (it would
/// match everything) and unknown ids
fn select(store: &Store, selector: &Selector) -> Result<Vec<String>, Box<dyn Error>> {
    if selector.is_empty() {
        return Err(error::invalid("No items selected, give ids or selectors."));
    }
    if let Some(id) = selector.ids.iter().find(|id| store.get_item(id).is_none()) {
        return Err(error::not_found(id));
    }
    Ok(selector.get(store, true))
}

/// removes your own items and ones nobody owns
pub fn remove(config: &Config, store: &mut Store, selector: Selector) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("remove {:?}", selector));
    let ids = select(store, &selector)?;
    let user = config.user(store.root());
    if let Some(i) = ids.iter().filter_map(|id| store.get_item(id)).find(|i| !i.is_open_to(&user)) {
        return Err(error::invalid(format!(
            "{} belongs to {}, nothing removed. Drop it instead: cake drop {} -m WHY.",
            i.id(),
            i.owner().unwrap(),
            i.id()
        )));
    }
    for id in &ids {
        store.remove(id)?;
    }
    say!("{} removed.", ids.len());
    Ok(Report::Removed(ids))
}


/// starts your timer; an item without owner or assignee becomes yours, so it
/// stays with you while paused
pub fn start(config: &Config, store: &mut Store, selector: Selector) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("start {:?}", selector));
    let ids = select(store, &selector)?;
    let me = config.worker(store.root());
    let user = config.user(store.root());
    for id in &ids {
        let item = store.get_item_mut(id).expect("Could not found id");
        let others = item.running().join(", ");
        item.start(&me)?;
        if item.owner().is_none() {
            item.set_owner(Some(user.clone()));
        }
        if item.assignee().is_none() {
            item.set_assignee(Some(config.agent().unwrap_or_else(|| user.clone())));
        }
        if !others.is_empty() {
            say!("{} runs also for {}.", id, others);
        }
        let waits = store.open_blockers(id);
        if !waits.is_empty() {
            say!("{} waits for {}.", id, waits.join(", "));
        }
    }
    say!("{} started.", ids.len());
    Ok(Report::Items(ids))
}

/// stops your timers on the selected items (on one where only your agents
/// run: theirs), without selector all your running ones
pub fn stop(
    config: &Config,
    store: &mut Store,
    selector: Selector,
) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("stop {:?}", selector));
    let me = config.worker(store.root());
    let ids = if selector.is_empty() {
        let mut ids: Vec<String> = store
            .get()
            .values()
            .filter(|i| i.running().contains(&me.as_str()))
            .map(|i| i.id().to_owned())
            .collect();
        ids.sort();
        ids
    } else {
        select(store, &selector)?
    };
    for id in &ids {
        store.get_item_mut(id).expect("Could not found id").stop(&me)?;
    }
    say!("{} stopped.", ids.len());
    Ok(Report::Items(ids))
}

/// re-parents an item, "-" detaches it
pub fn mv(store: &mut Store, id: &str, parent: &str) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("mv {:?} {:?}", id, parent));
    let parent = if parent == "-" { None } else { Some(parent) };
    store.move_item(id, parent)?;
    match parent {
        Some(p) => say!("{} moved under {}.", id, p),
        None => say!("{} detached.", id),
    }
    Ok(Report::Items(vec![id.to_owned()]))
}

pub fn rename(store: &mut Store, id: &str, new: &str) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("rename {:?} {:?}", id, new));
    store.rename(id, new)?;
    if let Err(e) = crate::stores::rename_parent(store.root(), id, new) {
        eprintln!("stores.json: links to {} keep the old id: {}", id, e);
    }
    say!("{} is now {}.", id, new);
    Ok(Report::Items(vec![new.to_owned()]))
}

/// `cake drop`: the items with everything below go to the archive, what was
/// open there as dropped; with `back` they return as they were
pub fn archive_items(config: &Config, store: &mut Store, selector: Selector, note: Option<String>, commits: &[String], back: bool) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("archive {:?} back {}", selector, back));
    let ids = select(store, &selector)?;
    let user = config.user(store.root());
    // only the owner closes a task: someone else's is taken over first
    let theirs = |i: &Item| matches!(i.status(), Some(Status::Task | Status::Review)) && !i.is_open_to(&user);
    if !back {
        for id in &ids {
            let item = store.get_item(id).unwrap();
            if theirs(item) {
                let owner = item.owner().unwrap();
                return Err(error::invalid(format!("Nothing dropped: {} belongs to {}. Ask {}, or take it over first: cake give {} me.", id, owner, owner, id)));
            }
            let others: Vec<&Item> = store.descendants(id).into_iter().filter(|i| theirs(i)).collect();
            if let Some(first) = others.first() {
                let list: Vec<String> = others.iter().map(|i| format!("{} ({})", i.id(), i.owner().unwrap())).collect();
                return Err(error::invalid(format!(
                    "Nothing dropped: tasks of others are in {}: {}. Ask them, or take each over first: cake give {} me.",
                    id,
                    list.join(", "),
                    first.id()
                )));
            }
        }
    }
    for id in &ids {
        if back {
            store.restore_tree(id);
        } else {
            store.drop_tree(id);
        }
        let item = store.get_item_mut(id).ok_or_else(|| error::not_found(id))?;
        if let Some(n) = &note {
            item.append_log(n);
        }
        item.add_commits(commits);
    }
    say!("{} {}.", ids.len(), if back { "back from the archive" } else { "archived" });
    Ok(Report::Items(ids))
}

/// moves closed subtrees closed for at least `older` into items/archive/
/// (with `dry_run` only lists them)
pub fn archive(store: &mut Store, older: &str, dry_run: bool) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("archive --older {:?} dry_run {}", older, dry_run));
    let (age, now) = (util::parse_age(older)?, util::timestamp());
    if dry_run {
        let ids = store.archive_candidates(age, now);
        if !out::json() {
            let short = store.short_ids();
            for id in &ids {
                println!("{}", line(store.get_item(id).unwrap(), &short[id], style::color()));
            }
        }
        say!("{} would be archived (closed longer than {}).", ids.len(), older);
        return Ok(Report::Value(serde_json::json!({ "archived": ids, "dry_run": true })));
    }
    let ids = store.archive(age, now);
    say!("{} archived (closed longer than {}).", ids.len(), older);
    Ok(Report::Value(serde_json::json!({ "archived": ids })))
}

/// moves `id` and its subtree to the store at `target`, top-level there;
/// the target is locked, saved and committed on its own, first
pub fn mv_to_store(
    config: &Config,
    store: &mut Store,
    id: &str,
    target: &Path,
    message: &str,
) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("mv {:?} --to-store {:?}", id, target));
    store.get_item(id).ok_or_else(|| error::not_found(id))?;
    if !target.join("items").is_dir() {
        return Err(error::invalid(format!("{} is not a store.", target.display())));
    }
    if fs::canonicalize(target)? == fs::canonicalize(store.root())? {
        return Err(error::invalid("That is this store."));
    }
    let mut ids = vec![id.to_owned()];
    let mut n = 0;
    while n < ids.len() {
        let children = store.get_item(&ids[n]).unwrap().children().clone();
        for c in children {
            if !ids.contains(&c) {
                ids.push(c);
            }
        }
        n += 1;
    }
    let mut other = crate::session::StoreSession::open(config, target, true)?;
    if let Some(taken) = ids.iter().find(|i| other.store.get_item(i).is_some()) {
        return Err(error::invalid(format!("{} already exists in {}.", taken, target.display())));
    }
    for i in &ids {
        let mut item = store.get_item(i).unwrap().clone();
        if i == id {
            item.set_parent(None);
        }
        other.store.add(item);
    }
    other.finish(message)?;
    for i in ids.iter().rev() {
        store.remove(i)?;
    }
    say!("{} moved to {} ({} items).", id, target.display(), ids.len());
    Ok(Report::Value(serde_json::json!({ "moved": ids, "store": target })))
}


/// an item with open tasks in it cannot be closed, nor reviewed while one of
/// them is still to do (those in review may be checked together with it)
fn check_open_tasks(store: &Store, id: &str, status: Status) -> Result<(), Box<dyn Error>> {
    let open: Vec<&str> =
        store.open_tasks(id).into_iter().filter(|p| status == Status::Done || p.status() == Some(Status::Task)).map(|p| p.id().as_str()).collect();
    if open.is_empty() {
        return Ok(());
    }
    Err(error::invalid(format!("{} cannot be closed, tasks in it are open: {}", id, open.join(", "))))
}

pub fn set_status(
    store: &mut Store,
    selector: Selector,
    status: Status,
    note: Option<String>,
    commits: &[String],
) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("set_status {:?} {:?}", selector, status));
    let ids = select(store, &selector)?;
    for id in &ids {
        let item = store.get_item_mut(id).unwrap();
        item.set_status(status);
        if let Some(n) = &note {
            item.append_log(n);
        }
        item.add_commits(commits);
    }
    // after all are set: a parent may be closed together with the tasks in it
    if matches!(status, Status::Done | Status::Review) {
        for id in &ids {
            check_open_tasks(store, id, status)?;
        }
    }
    say!("{} {}.", ids.len(), status.as_str());
    Ok(Report::Items(ids))
}

/// a note has nothing to finish
fn check_no_notes(store: &Store, ids: &[String]) -> Result<(), Box<dyn Error>> {
    match ids.iter().find(|id| store.get_item(id).is_some_and(|i| i.status().is_none())) {
        Some(id) => Err(error::invalid(format!("{} is a note and cannot be done. Make it a task (cake task {}) or drop it (cake drop {}).", id, id, id))),
        None => Ok(()),
    }
}

/// closes the user's items and those without an owner; someone else's go to
/// their owner for review
pub fn done(config: &Config, store: &mut Store, selector: Selector, note: Option<String>, commits: &[String]) -> Result<Report, Box<dyn Error>> {
    let ids = select(store, &selector)?;
    check_no_notes(store, &ids)?;
    let user = config.user(store.root());
    // what the owner closed stays closed
    let (own, others): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|id| store.get_item(id).is_some_and(|i| i.is_open_to(&user) || i.status() == Some(Status::Done)));
    let of = |ids: Vec<String>| Selector { ids, ..Default::default() };
    // others first: one may be in an own one, which then stays open
    if !others.is_empty() {
        set_status(store, of(others.clone()), Status::Review, note.clone(), commits)?;
        for id in &others {
            let owner = store.get_item(id).and_then(|i| i.owner().cloned()).unwrap_or_default();
            say!("{} waits for a review by {}: only the owner closes a task.", id, owner);
        }
    }
    if !own.is_empty() {
        set_status(store, of(own), Status::Done, note, commits)?;
    }
    Ok(Report::Items(ids))
}

/// finished work: to its owner for review, done when the owner did it alone
pub fn review(config: &Config, store: &mut Store, selector: Selector, note: Option<String>, commits: &[String]) -> Result<Report, Box<dyn Error>> {
    let ids = select(store, &selector)?;
    check_no_notes(store, &ids)?;
    let user = config.user(store.root());
    let (own, others): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|id| {
        config.agent().is_none() && store.get_item(id).is_some_and(|i| i.is_open_to(&user)) && store.finished(id) == Status::Done
    });
    let of = |ids: Vec<String>| Selector { ids, ..Default::default() };
    // own first: one may be in another's
    if !own.is_empty() {
        set_status(store, of(own), Status::Done, note.clone(), commits)?;
        say!("Your own work needs no review.");
    }
    if !others.is_empty() {
        set_status(store, of(others), Status::Review, note, commits)?;
    }
    Ok(Report::Items(ids))
}

/// Some(message) while `max` (config `max_review`, -1 off) items wait for a
/// review of `user`
pub fn reviews_full(store: &Store, max: i64, user: &str) -> Option<String> {
    let waiting = store.get().values().filter(|i| i.status() == Some(Status::Review) && i.is_open_to(user)).count() as i64;
    (max >= 0 && waiting >= max)
        .then(|| format!("waiting for review: {} items, max_review is {}; no new work for agents", waiting, max))
}

/// tasks without owner get `user` (whoever made them tasks)
pub fn default_owner(store: &mut Store, report: &Report, user: &str) {
    if let Report::Items(ids) = report {
        for id in ids {
            let item = store.get_item_mut(id).unwrap();
            if item.owner().is_none() {
                item.set_owner(Some(user.to_string()));
            }
        }
    }
}

/// selected items become plain notes
pub fn to_note(store: &mut Store, selector: Selector, commits: &[String]) -> Result<Report, Box<dyn Error>> {
    let ids = select(store, &selector)?;
    for id in &ids {
        let item = store.get_item_mut(id).unwrap();
        item.set_note();
        item.add_commits(commits);
        store.unarchive(id);
    }
    say!("{} note.", ids.len());
    Ok(Report::Items(ids))
}


/// logs "comment (user): text"; work in review goes back to its
/// assignee as a task
pub fn comment(store: &mut Store, id: &str, user: &str, text: &str) -> Result<Report, Box<dyn Error>> {
    let item = store.get_item_mut(id).ok_or_else(|| error::not_found(id))?;
    item.append_log(&format!("comment ({}): {}", user, text.trim()));
    if item.status() == Some(Status::Review) {
        item.set_status(Status::Task);
    }
    say!("{} commented.", id);
    Ok(Report::Items(vec![id.to_owned()]))
}

/// one line for prompts, tmux and status lines, segments from config `status`
/// "1h05", "0h00"
fn hm(s: i64) -> String {
    format!("{}h{:02}", s / 3600, s / 60 % 60)
}

/// a sparkline of `values`, scaled to the largest
pub(crate) fn spark(values: &[i64]) -> String {
    let marks: Vec<char> = if style::ascii() { " .:-=+*#".chars().collect() } else { " ▁▂▃▄▅▆▇█".chars().collect() };
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    values.iter().map(|v| if *v <= 0 { marks[0] } else { marks[1 + (*v * (marks.len() as i64 - 2) / max) as usize] }).collect()
}

/// numbers for a period: this store, or all known stores with `all`
pub fn stats(config: &Config, store: &Store, period: &str, all: bool, parent: Option<&str>) -> Result<Report, Box<dyn Error>> {
    use crate::stats::{self, Period};
    let period = Period::parse(period).ok_or_else(|| error::invalid(format!("'{}' is no period: day, 7d, week, month, year", period)))?;
    let now = util::timestamp();
    let user = config.user(store.root());
    let (from, _) = period.range(now);
    let mut listed = crate::stores::here_first(store.root(), all).into_iter();
    let here = listed.next().map_or("this store".to_string(), |(n, _)| n);
    let here = parent.map_or(here, String::from);
    let mut rows: Vec<(String, stats::StoreStats)> = vec![(here, stats::of_store(store, &crate::log::read(store.root(), from, now), &user, period, now, parent))];
    for (name, path) in listed {
        let mut s = Store::new_except(&path, &[])?;
        s.include_archive();
        rows.push((name, stats::of_store(&s, &crate::log::read(&path, from, now), &config.user(&path), period, now, None)));
    }
    if !out::json() {
        let w = rows.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(5).max(5);
        println!("{} {}", period.name(), util::format_timestamp(from)[..10].to_string() + " – now");
        let cols = stats::shown();
        let head: String = cols.iter().map(|c| format!("  {:>7}", cut_to(c, 7))).collect();
        // the other people's column only where others work
        let others = rows.iter().any(|(_, s)| s.numbers.others > 0);
        let other = |v: &str| if others { format!("  {:>6}", v) } else { String::new() };
        println!("{:w$}  {:>6}  {:>6}{}{}  {:>4}  {}", "", "you", "agents", other("others"), head, "done", period.bucket(), w = w);
        let line = |name: &str, n: &stats::Numbers, buckets: &str| {
            let sums: String = cols.iter().map(|c| format!("  {:>7}", stats::human(n.sum(c)))).collect();
            println!("{:w$}  {:>6}  {:>6}{}{}  {:>4}  {}", name, hm(n.you), hm(n.agents), other(&hm(n.others)), sums, n.done, buckets, w = w)
        };
        for (name, s) in &rows {
            line(name, &s.numbers, &spark(&s.buckets.iter().map(|(_, v)| *v).collect::<Vec<_>>()));
        }
        if rows.len() > 1 {
            line("all", &stats::sum(rows.iter().map(|(_, s)| s)), "");
        }
        let s = &rows[0].1;
        println!("overdue {} · review {} · questions {} · streak {} d", s.overdue, s.review, s.questions, s.streak);
        let groups: Vec<String> = s.groups.iter().map(|g| format!("{} {}", if g.id.is_empty() { "other" } else { &g.id }, hm(g.numbers.you + g.numbers.agents))).collect();
        if !groups.is_empty() {
            println!("in {}: {}", rows[0].0, groups.join(" · "));
        }
    }
    let stores: Vec<serde_json::Value> =
        rows.iter().map(|(n, s)| serde_json::json!({ "store": n, "stats": s })).collect();
    Ok(Report::Value(serde_json::json!({ "period": period.name(), "stores": stores })))
}

pub fn status(config: &Config, store: &Store) -> Result<Report, Box<dyn Error>> {
    let me = config.user(store.root());
    let short = store.short_ids();
    let items: Vec<&Item> = store.get().values().collect();
    let mut mine: Vec<(&Item, i64)> = items
        .iter()
        .filter_map(|i| i.running_seconds_of(&me).map(|s| (*i, s)))
        .collect();
    mine.sort_by_key(|(i, _)| i.id().to_owned());
    let others = items.iter().filter(|i| i.running().iter().any(|w| *w != me)).count();
    let sc = Config::store(store.root())?;
    let ready = items.iter().filter(|i| store.is_ready_for(i.id(), &me, &me, &sc)).count();
    let midnight = chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|t| t.and_local_timezone(chrono::Local).earliest())
        .map_or(0, |t| t.timestamp());
    // everyone's time on this store, e.g. you and your agents on one project
    let today = union_seconds(
        items
            .iter()
            .flat_map(|i| i.intervals())
            .map(|(s, e)| (s.max(midnight), e))
            .filter(|(s, e)| e > s)
            .collect(),
    );
    // week and streak need the stats of the week (session log too): only
    // computed when one of them is shown
    let week = std::cell::OnceCell::new();
    let week = || {
        week.get_or_init(|| {
            let now = util::timestamp();
            let (from, _) = crate::stats::Period::Week.range(now);
            let log = crate::log::read(store.root(), from.min(now - 400 * 86400), now);
            crate::stats::of_store(store, &log, &me, crate::stats::Period::Week, now, None)
        })
    };
    let mut tags = serde_json::Map::new();
    let mut parts: Vec<String> = vec![];
    for segment in &config.status {
        match segment.as_str() {
            "mine" => parts.extend(mine.iter().map(|(i, s)| {
                let mut title: String = i.title().chars().take(24).collect();
                if title.len() < i.title().len() {
                    title.push_str(style::g().more);
                }
                format!("{} {} {} {}", style::g().running, short[i.id()], title, hm(*s))
            })),
            "others" if others > 0 => parts.push(format!("{} {} others", style::g().running, others)),
            "ready" if ready > 0 => parts.push(format!("ready {}", ready)),
            "review" => {
                let n = items.iter().filter(|i| i.status() == Some(Status::Review)).count();
                tags.insert("review".into(), n.into());
                if n > 0 {
                    parts.push(format!("review {}", n));
                }
            }
            "today" if today >= 60 => parts.push(format!("today {}", hm(today))),
            "week" => {
                let n = &week().numbers;
                if n.you + n.agents >= 60 {
                    parts.push(format!("week {}", hm(n.you + n.agents)));
                }
            }
            "streak" if week().streak > 1 => parts.push(format!("streak {} d", week().streak)),
            s if s.starts_with("tag:") => {
                let tag = &s[4..];
                let n = items.iter().filter(|i| i.is_open() && i.tags().iter().any(|t| t == tag)).count();
                tags.insert(tag.to_string(), n.into());
                if n > 0 {
                    parts.push(format!("{} {}", tag, n));
                }
            }
            _ => (),
        }
    }
    if !parts.is_empty() {
        say!("{}", parts.join(style::g().sep));
    }
    let mine: Vec<_> = mine
        .iter()
        .map(|(i, s)| serde_json::json!({ "id": i.id(), "title": i.title(), "seconds": s }))
        .collect();
    Ok(Report::Value(serde_json::json!({
        "user": me, "mine": mine, "others": others, "ready": ready, "today_seconds": today, "tags": tags,
    })))
}

/// total length of possibly overlapping (start, end) intervals, overlaps once
fn union_seconds(mut spans: Vec<(i64, i64)>) -> i64 {
    spans.sort();
    let mut total = 0;
    let mut current: Option<(i64, i64)> = None;
    for (s, e) in spans {
        current = match current {
            Some((cs, ce)) if s <= ce => Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                Some((s, e))
            }
            None => Some((s, e)),
        };
    }
    total + current.map_or(0, |(s, e)| e - s)
}

/// how `cake ls` shows what it selects
pub struct ListOptions {
    /// all fields and the body
    pub long: bool,
    /// also done and dropped items
    pub all: bool,
    /// in a dir linked to a goal: the whole store
    pub wide: bool,
    /// -g: the whole store too
    pub global: bool,
}

pub fn list(config: &Config, store: &mut Store, mut selector: Selector, options: ListOptions, policy: &crate::agent::Policy) -> Result<Report, Box<dyn Error>> {
    // --along without an id: in a linked dir its goal, else the top level
    if selector.along.as_deref() == Some("") && !options.wide && !options.global {
        selector.along = default_parent(store).or(selector.along);
    }
    if let Some(a) = selector.along.as_ref().filter(|a| !a.is_empty() && store.get_item(a).is_none()) {
        return Err(error::coded("not_found", format!("{} is no item id.", a)));
    }
    // a dir linked to a goal sees that goal's subtree
    let scope = if options.wide || options.global || !selector.ids.is_empty() || !selector.parents.is_empty() || selector.along.is_some() {
        None
    } else {
        default_parent(store)
    };
    // ready: what you or your agents can take, unless asked for all or for
    // someone's
    let only_mine = selector.ready && selector.assignee.is_empty() && (!options.all || config.agent().is_some());
    if selector.ready {
        if let Some(msg) = policy.ready_selector(&mut selector, store, &config.user(store.root()))? {
            say!("{}", msg);
            return Ok(Report::Brief(vec![]));
        }
    } else if selector.along.is_none() && selector.only.is_none() && !selector.started && !selector.paused {
        selector.rchildren = true;
    }
    let (long, all, scope) = (options.long, options.all, scope.as_deref());
    out::debug(&format!("list: long {} scope {}", long, scope.unwrap_or("-")));
    let show_closed = all || !selector.ids.is_empty() || !selector.status.is_empty();
    let in_scope = |id: &str| scope.is_none_or(|g| store.is_ancestor(g, id));
    let mut ids: HashSet<String> = selector
        .get(store, true)
        .into_iter()
        .filter(|id| show_closed || store.get_item(id).is_some_and(|i| i.status().is_none_or(|s| s.is_open())))
        .filter(|id| in_scope(id))
        .collect();
    if only_mine {
        let (user, worker) = (config.user(store.root()), config.worker(store.root()));
        let sc = Config::store(store.root())?;
        let all = ids.len();
        ids.retain(|id| store.is_ready_for(id, &user, &worker, &sc));
        if ids.len() < all && config.agent().is_none() {
            say!("{} more with others: cake ready -A", all - ids.len());
        }
    }
    let order = tree(store, &ids);

    if long {
        let ids: Vec<String> = order.iter().map(|(_, id)| id.clone()).collect();
        view::print_items(config, store, &ids)?;
    } else if !out::json() {
        let color = style::color();
        let short = store.short_ids();
        for (prefix, id) in &order {
            println!("{}{}", prefix, line(store.get_item(id).unwrap(), &short[id], color));
        }
    }
    let ids = order.into_iter().map(|(_, id)| id).collect();
    Ok(if long { Report::Items(ids) } else { Report::Brief(ids) })
}

/// the ids `cake ls` lists (`all`: `ls -A`, closed ones too), in its
/// order; quiet, for the form
pub fn ordered(store: &Store, all: bool) -> Vec<String> {
    let scope = linked_goal(store).filter(|g| store.get_item(g).is_some());
    let selector = Selector { rchildren: true, ..Default::default() };
    let ids: HashSet<String> = selector
        .get(store, true)
        .into_iter()
        .filter(|id| all || store.get_item(id).is_some_and(|i| i.status().is_none_or(|s| s.is_open())))
        .filter(|id| scope.as_deref().is_none_or(|g| store.is_ancestor(g, id)))
        .collect();
    tree(store, &ids).into_iter().map(|(_, id)| id).collect()
}

/// depth-first order of `ids` as (tree prefix, id): items whose parent is not
/// listed are roots; siblings by score, then creation
fn tree(store: &Store, ids: &HashSet<String>) -> Vec<(String, String)> {
    let now = util::timestamp();
    let key = |id: &String| {
        let i = store.get_item(id).unwrap();
        (std::cmp::Reverse(store.score(id, now)), i.timestamp(), id.clone())
    };
    let sorted = |mut v: Vec<String>| {
        v.sort_by_cached_key(|id| key(id));
        v
    };
    fn walk(
        store: &Store,
        ids: &HashSet<String>,
        sorted: &dyn Fn(Vec<String>) -> Vec<String>,
        id: &str,
        prefix: (&str, &str),
        out: &mut Vec<(String, String)>,
    ) {
        if out.iter().any(|(_, seen)| seen == id) {
            return; // cycle
        }
        out.push((prefix.0.to_string(), id.to_string()));
        let children = sorted(
            store.get_item(id).unwrap().children().iter().filter(|c| ids.contains(*c)).cloned().collect(),
        );
        for (n, c) in children.iter().enumerate() {
            let last = n + 1 == children.len();
            let g = style::g();
            let own = format!("{}{}", prefix.1, if last { g.last } else { g.branch });
            let below = format!("{}{}", prefix.1, if last { g.space } else { g.pipe });
            walk(store, ids, sorted, c, (&own, &below), out);
        }
    }
    let roots = sorted(
        ids.iter()
            .filter(|id| store.get_item(id).unwrap().parent().is_none_or(|p| !ids.contains(p)))
            .cloned()
            .collect(),
    );
    let mut out = vec![];
    for r in roots {
        walk(store, ids, &sorted, &r, ("", ""), &mut out);
    }
    out
}

/// one list line: status marker, id, title, tags; the short id without
/// color, the whole id with its prefix marked with color
fn line(item: &Item, short: &str, color: bool) -> String {
    let g = style::g();
    let marker = match item.status() {
        None => g.note,
        Some(Status::Inbox) => g.inbox,
        Some(Status::Task) if item.is_started() => g.running,
        Some(Status::Task) if item.is_paused() => g.doing,
        Some(Status::Task) => g.todo,
        Some(Status::Review) => g.review,
        Some(Status::Done) => g.done,
        Some(Status::Dropped) => g.dropped,
    };
    let tags: String = item.tags().iter().map(|t| format!(" #{}", t)).collect();
    let open = item.status().is_none_or(|s| s.is_open());
    if !color {
        return format!("{} {} {}{}", marker, short, item.title(), tags);
    }
    let t = theme::t();
    let marker = if item.is_started() {
        theme::paint(marker, Style::default().fg(t.running).add_modifier(Modifier::BOLD))
    } else if item.is_paused() {
        theme::fg(marker, t.doing)
    } else {
        marker.to_string()
    };
    let title = if open { item.title() } else { theme::fg(&item.title(), t.dim) };
    let text = format!("{} {}", theme::id(item.id(), short), title);
    format!("{} {}{}", marker, text, theme::fg(&tags, t.dim))
}

/// shows an item by id, or any markdown file by path
pub fn show(config: &Config, store: &Store, target: &str) -> Result<Report, Box<dyn Error>> {
    out::debug(&format!("show: {:?}", target));
    let data = match store.get_item(target) {
        Some(item) => {
            view::print_items(config, store, &[target.to_owned()])?;
            let ids: HashSet<String> = item.children().iter().cloned().collect();
            let children = tree(store, &ids);
            if !children.is_empty() && !out::json() {
                let color = style::color();
                print!("{}", if item.content().ends_with('\n') { "\n" } else { "\n\n" });
                let short = store.short_ids();
                for (prefix, id) in children {
                    println!("{}{}", prefix, line(store.get_item(&id).unwrap(), &short[&id], color));
                }
            }
            return Ok(Report::Items(vec![target.to_owned()]));
        }
        None if Path::new(target).is_file() => fs::read_to_string(target)?,
        None => return Err(error::coded("not_found", format!("{} is no item id or file.", target))),
    };
    view::print(config, data.clone())?;
    Ok(Report::Value(serde_json::json!({ "path": target, "content": data })))
}

/// the item's git diff since `since`: "" you last changed it, a date, or
/// who (me, ai, a name) last changed it
pub fn show_diff(config: &Config, store: &Store, target: &str, since: &str) -> Result<Report, Box<dyn Error>> {
    use crate::history::{self, Since, Who};
    let root = store.root();
    if store.get_item(target).is_none() {
        return Err(error::coded("not_found", format!("{} is no item id.", target)));
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let since = if since.is_empty() {
        Since::Who(Who::caller(config, root))
    } else if let Ok(day) = util::parse_date(since) {
        if day > today {
            return Err(error::invalid(format!("--diff {}: {} lies in the future", since, day)));
        }
        Since::Date(day)
    } else {
        Since::Who(Who::parse(config, root, since))
    };
    let path = store.item_path(target);
    let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().to_string();
    if !git::is_store_repo(root) {
        return Err(error::invalid("--diff needs the store's git history; this store has none."));
    }
    let diff = history::diff(root, &rel, &since)?;
    say!("{}", if diff.is_empty() { "no change since then" } else { diff.as_str() });
    let extra = serde_json::Map::from_iter([("diff".to_string(), diff.into())]);
    Ok(Report::ItemWith(target.to_string(), extra))
}

/// Creates the store `.cake` of the current dir, or with `global` of the
/// global dir (made a git repo first): in a git repo a worktree of
/// `config.git_branch` at `<repo>/.cake`, attached if the branch exists
/// locally or on the remote, else a plain `.cake`. A plain `.cake` with
/// items, used before git, is adopted. With `store` (an existing store) the
/// current dir is linked to it instead; captures there go under `parent`.
pub fn init(config: &Config, global: bool, store: Option<&Path>, parent: Option<&str>, items: &Store) -> Result<Report, Box<dyn Error>> {
    if parent.is_some() && (store.is_none() || global) {
        return Err(error::invalid("--parent links a dir to a store: use it with --store DIR."));
    }
    if let Some(p) = store {
        return link(p, parent, items);
    }
    let dir = if global {
        let dir = util::global_dir()?;
        if !config.disable_git && !git::is_store_repo(&dir) {
            out::debug(&format!("init: global repo {:?}", dir));
            git::init_repo(&dir, "cake: init")?;
        }
        dir
    } else {
        std::env::current_dir()?
    };
    if config.disable_git || !git::is_repo(&dir) {
        let p = dir.join(util::STORE_DIR);
        out::debug(&format!("init: new store {:?}", p));
        if p.join("items").is_dir() {
            return Err(error::invalid(format!("There is already a store at {}.", p.display())));
        }
        create_store_files(&p)?;
        say!("New store {} created :)", p.display());
        return Ok(store_report(&p));
    }
    let repo = git::toplevel(&dir)?;
    let p = repo.join(util::STORE_DIR);
    if git::is_store_repo(&p) {
        return Err(error::invalid(format!("There is already a store at {}.", p.display())));
    }
    // a plain .cake with items, used before git: set aside and moved in
    let adopt = match p.exists() {
        false => None,
        true if p.join("items").is_dir() => {
            let tmp = repo.join(".cake-adopt");
            fs::rename(&p, &tmp)?;
            Some(tmp)
        }
        true => return Err(error::invalid(format!("{} already exists.", p.display()))),
    };
    out::debug(&format!("init: worktree {:?} on {}", p, config.git_branch));
    let attached = match git::add_worktree(&repo, &p, &config.git_branch, &config.git_remote_name) {
        Ok(a) => a,
        Err(e) => {
            if let Some(tmp) = &adopt {
                let _ = fs::rename(tmp, &p);
            }
            return Err(e);
        }
    };
    git::exclude(&repo, &format!("/{}/", util::STORE_DIR))?;
    let mut files = if attached {
        fs::create_dir_all(p.join("items"))?;
        vec![]
    } else {
        create_store_files(&p)?
    };
    if let Some(tmp) = adopt {
        // the adopted store's own config wins over the fresh template
        let config = p.join("config.hjson");
        if tmp.join("config.hjson").exists() && config.exists() {
            fs::remove_file(&config)?;
            files.retain(|f| f != &config);
        }
        move_into(&tmp, &p, &mut files).map_err(|e| format!("{} (the rest is in {})", e, tmp.display()))?;
        fs::remove_dir_all(&tmp)?;
    }
    git::commit(&p, &files, "cake: init")?;
    match attached {
        true => say!("Attached store {} on branch {} :)", p.display(), config.git_branch),
        false => say!("New store {} created on branch {} :)", p.display(), config.git_branch),
    }
    Ok(store_report(&p))
}

/// links the current dir to the existing store `p`
fn link(p: &Path, parent: Option<&str>, items: &Store) -> Result<Report, Box<dyn Error>> {
    if !p.join("items").is_dir() {
        let dir = p.parent().unwrap_or(p);
        return Err(error::coded("not_found", format!("No store at {}: run `cake init` in {} first.", p.display(), dir.display())));
    }
    let cwd = std::env::current_dir()?;
    let abs = fs::canonicalize(p)?;
    let dir = abs.parent().unwrap_or(&abs);
    if cwd.starts_with(dir) {
        return Err(error::invalid(format!("{} uses the store {} already.", cwd.display(), p.display())));
    }
    if let Some(id) = parent.filter(|id| items.get_item(id).is_none()) {
        return Err(error::not_found(id));
    }
    let name = dir.file_name().map_or("store".into(), |n| n.to_string_lossy().to_string());
    crate::stores::link(&abs, &name, &cwd, parent)?;
    say!("{} uses the store {}{}.", cwd.display(), p.display(), parent.map_or(String::new(), |g| format!(", captures go under {}", g)));
    Ok(store_report(p))
}

/// moves the entries of `from` into `to`, dirs merged; the lock and the
/// .gitignore of `from` stay behind; an entry in both is an error
fn move_into(from: &Path, to: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".lock" || name == ".gitignore" {
            continue;
        }
        let target = to.join(&name);
        if !target.exists() {
            fs::rename(entry.path(), &target)?;
            files.push(target);
        } else if target.is_dir() && entry.path().is_dir() {
            move_into(&entry.path(), &target, files)?;
        } else {
            return Err(error::invalid(format!("{} exists already", target.display())));
        }
    }
    Ok(())
}

/// creates `items/` and `.gitignore` in `root`, returns the files to commit
fn create_store_files(root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    fs::create_dir_all(root.join("items"))?;
    let gitignore = root.join(".gitignore");
    fs::write(&gitignore, util::STORE_GITIGNORE)?;
    let config = root.join("config.hjson");
    fs::write(&config, crate::config::STORE_TEMPLATE)?;
    Ok(vec![gitignore, config])
}

/// takes the lock for each step, not while it asks about a conflict
pub fn sync(
    config: &Config,
    root: &Path,
    publish: &Option<String>,
    cont: bool,
    abort: bool,
) -> Result<Report, Box<dyn Error>> {
    if !config.git_store(root) {
        return Err(error::invalid(format!("{} is not a git store, see `cake help init`.", root.display())));
    }
    let lock = || util::lock(root, true);
    let mut notes = vec![];
    let mut step = if abort {
        out::debug("sync: abort");
        let _lock = lock()?;
        git::sync_abort(root)?;
        say!("Merge aborted.");
        return Ok(Report::Value(serde_json::json!({ "aborted": true })));
    } else if cont {
        out::debug("sync: continue");
        let _lock = lock()?;
        git::sync_continue(root, &mut notes)
    } else if let Some(remote) = publish {
        let remote = if remote.is_empty() { &config.git_remote_name } else { remote };
        out::debug(&format!("sync: publish to {}", remote));
        let _lock = lock()?;
        git::publish(root, remote)?;
        say!("Published to {}.", remote);
        return Ok(Report::Value(serde_json::json!({ "published": remote })));
    } else {
        out::debug("sync");
        let _lock = lock()?;
        git::sync(root, &mut notes)
    };
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let asks = terminal && !out::json() && config.agent().is_none();
    while let Err(e) = step {
        if !(asks && error::is_conflict(&*e)) {
            let lines: String = notes.iter().map(|n| format!("\n{}", n)).collect();
            return Err(if error::is_conflict(&*e) { error::conflict(format!("{}{}", e, lines)) } else { e });
        }
        step = match crate::resolve::ask(config, root)? {
            Outcome::Solved => {
                let _lock = lock()?;
                git::sync_continue(root, &mut notes)
            }
            Outcome::Renamed => {
                let _lock = lock()?;
                // the merge starts over, so do its notes
                notes.clear();
                git::sync(root, &mut notes)
            }
            Outcome::Later => return Err(error::conflict("Not synced yet: `cake sync` asks again, `cake sync --abort` gives up.")),
        };
    }
    for n in &notes {
        say!("{}", n);
    }
    say!("Synced.");
    Ok(Report::Value(serde_json::json!({ "synced": true, "notes": notes })))
}

/// opens your config in the editor, or with `store` that store's config,
/// written from its template when missing and committed with `message`
pub fn config(config: &Config, store: Option<&Path>, message: &str) -> Result<Report, Box<dyn Error>> {
    let Some(root) = store else {
        out::debug(&format!("config: open editor {:?} with file {:?}", config.editor, util::config_file()?));
        edit_file(config, &util::config_file()?, None)?;
        return Ok(Report::None);
    };
    let file = root.join("config.hjson");
    edit_file(config, &file, Some(crate::config::STORE_TEMPLATE))?;
    if config.git_store(root) {
        git::commit(root, &[file], message)?;
    }
    Ok(Report::None)
}

/// opens `file` in the configured editor, first written from `template`
/// when missing; no --json (it is interactive)
pub fn edit_file(config: &Config, file: &Path, template: Option<&str>) -> Result<(), Box<dyn Error>> {
    if out::json() {
        return Err(error::invalid("cake config opens an editor, it has no --json output."));
    }
    if let Some(t) = template.filter(|_| !file.is_file()) {
        fs::write(file, t)?;
    }
    Command::new(&config.editor).arg(file).status()?;
    Ok(())
}

/// one span of the session log, as `cake log add` takes it
pub struct LogSpan<'a> {
    /// unix seconds or RFC 3339
    pub start: &'a str,
    pub end: &'a str,
    /// default: you
    pub who: Option<&'a str>,
    pub kind: &'a str,
    pub session: Option<String>,
    pub item: Option<String>,
}

/// appends one span to the session log of `root`
pub fn log_add(config: &Config, root: &Path, span: LogSpan) -> Result<Report, Box<dyn Error>> {
    let at = |t: &str| t.parse::<i64>().or_else(|_| util::parse_timestamp(t)).map_err(|_| error::invalid(format!("'{}' is no time (unix seconds or RFC 3339)", t)));
    let (s, e) = (at(span.start)?, at(span.end)?);
    if e < s {
        return Err(error::invalid("--end is before --start"));
    }
    let user = config.user(root);
    // an adapter names its agent, the log also whose it is
    let who = match span.who {
        Some(w) if span.kind == "agent" && !w.contains('/') => format!("{}/{}", user, w),
        Some(w) => w.to_string(),
        None => user,
    };
    let mut l = crate::log::Line::new(s, e, &who, span.kind);
    l.session = span.session;
    l.item = span.item;
    crate::log::append(root, &[l])?;
    Ok(Report::None)
}

/// at most `n` characters of `s`
fn cut_to(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a store with plan > sub, other, bobs (bob's, assigned to alice) and a
    /// note nt; the user is alice
    fn editor_store() -> (tempfile::TempDir, Store, Config) {
        let dir = tempfile::tempdir().unwrap();
        let items = dir.path().join("items");
        fs::create_dir_all(items.join("plan")).unwrap();
        let write = |path: &str, header: &str, title: &str| {
            fs::write(items.join(path), format!("---\n{}\ncreated: 2026-12-20T10:00:00+01:00\n---\n# {}\n", header, title)).unwrap()
        };
        write("plan.md", "id: plan\nstatus: task\nowner: alice", "Plan");
        write("plan/sub.md", "id: sub\nstatus: task\nowner: alice", "Sub");
        write("other.md", "id: other\nstatus: task\nowner: alice", "Other");
        write("bobs.md", "id: bobs\nstatus: task\nassignee: alice\nowner: bob", "Bobs");
        write("nt.md", "id: nt", "A note");
        fs::write(dir.path().join("config.hjson"), "{ fields: { hours: { type: \"number\" } } }").unwrap();
        let store = Store::new(dir.path()).unwrap();
        let config = Config { user: Some("alice".into()), ..Default::default() };
        (dir, store, config)
    }

    /// `id` as the editor would give it back after `change`
    fn edit_text(store: &mut Store, config: &Config, id: &str, change: impl Fn(&str) -> String) -> Result<String, Box<dyn Error>> {
        let text = store.get_item(id).unwrap().to_markdown();
        let edited = change(&text);
        super::apply_edited(config, store, id, &(text, edited))
    }

    /// a header line added before the closing ---
    fn with(line: &str) -> impl Fn(&str) -> String + '_ {
        move |t: &str| t.replacen("\n---\n", &format!("\n{}\n---\n", line), 1)
    }

    fn err(r: Result<String, Box<dyn Error>>) -> String {
        r.expect_err("the editor change is refused").to_string()
    }

    #[test]
    fn an_unclosed_header_in_the_editor_is_refused() {
        let (_d, mut store, config) = editor_store();
        let before = store.get_item("other").unwrap().to_markdown();
        let open = |t: &str| t.replacen("\n---\n# Other", "\n-- -\n# Other changed", 1);
        assert_eq!(err(edit_text(&mut store, &config, "other", open)), "The header is not closed: end it with a line of only ---.");
        assert_eq!(store.get_item("other").unwrap().to_markdown(), before, "nothing changed");
        let spaced = |t: &str| t.replacen("\n---\n# Other", "\n--- \n# Other changed", 1);
        edit_text(&mut store, &config, "other", spaced).unwrap();
        let other = store.get_item("other").unwrap();
        assert_eq!(other.status(), Some(Status::Task), "a --- with a trailing space closes the header");
        assert_eq!(other.content(), "# Other changed\n");
    }

    #[test]
    fn a_refusal_shows_as_a_header_comment_and_goes_again() {
        let text = "---\nid: x\n---\n# X\n";
        let noted = super::add_note(text, "owner: no\nreally");
        assert_eq!(noted, "---\n# cake: owner: no really\nid: x\n---\n# X\n");
        assert_eq!(super::strip_notes(&noted), text);
        assert_eq!(super::strip_notes(&super::add_note(&noted, "again")), text, "one note at a time");
        assert_eq!(super::add_note("# X\n", "e"), "# X\n", "without a header the note would be the title");
        assert_eq!(super::strip_notes("# cake: a title\n"), "# cake: a title\n");
    }

    #[test]
    fn the_status_in_the_editor_goes_through_done_and_review() {
        let (_d, mut store, config) = editor_store();
        let done = |t: &str| t.replacen("status: task", "status: done", 1);
        assert!(err(edit_text(&mut store, &config, "plan", done)).contains("tasks in it are open: sub"));
        assert!(err(edit_text(&mut store, &config, "nt", with("status: done"))).contains("is a note and cannot be done"));
        edit_text(&mut store, &config, "bobs", done).unwrap();
        assert_eq!(store.get_item("bobs").unwrap().status(), Some(Status::Review));
        edit_text(&mut store, &config, "other", done).unwrap();
        let other = store.get_item("other").unwrap();
        assert_eq!(other.status(), Some(Status::Done));
        assert!(other.closed().is_some());
        edit_text(&mut store, &config, "sub", |t| t.replacen("status: task", "status: note", 1)).unwrap();
        assert_eq!(store.get_item("sub").unwrap().status(), None);
    }

    #[test]
    fn closed_is_not_written_in_the_editor() {
        let (_d, mut store, config) = editor_store();
        assert!(err(edit_text(&mut store, &config, "other", with("closed: 2026-12-20T12:00:00+01:00"))).contains("closed: set by cake done and cake drop"));
        assert_eq!(store.get_item("other").unwrap().status(), Some(Status::Task));
    }

    #[test]
    fn parent_and_blockers_in_the_editor_are_checked() {
        let (_d, mut store, config) = editor_store();
        assert!(err(edit_text(&mut store, &config, "plan", with("parent: sub"))).contains("that would be a cycle"));
        assert!(err(edit_text(&mut store, &config, "other", with("parent: nothere"))).contains("nothere"));
        assert!(err(edit_text(&mut store, &config, "other", with("blocked_by: [other]"))).contains("cannot wait for itself"));
        assert!(err(edit_text(&mut store, &config, "other", with("blocked_by: [nothere]"))).contains("blocked_by: nothere not found"));
        assert!(err(edit_text(&mut store, &config, "sub", with("blocked_by: [plan]"))).contains("blocked_by: plan is above sub"));
        edit_text(&mut store, &config, "other", with("parent: plan")).unwrap();
        assert!(store.get_item("plan").unwrap().children().contains(&"other".to_string()));
        edit_text(&mut store, &config, "other", with("blocked_by: [bobs]")).unwrap();
        assert_eq!(store.get_item("other").unwrap().blocked_by(), &vec!["bobs".to_string()]);
    }

    #[test]
    fn names_dates_and_typed_fields_in_the_editor_are_read_like_their_flags() {
        let (_d, mut store, config) = editor_store();
        edit_text(&mut store, &config, "other", with("assignee: me\ndue: 2026-12-24")).unwrap();
        let other = store.get_item("other").unwrap();
        assert_eq!(other.assignee().map(String::as_str), Some("alice"));
        assert_eq!(other.due().map(String::as_str), Some("2026-12-24"));
        assert!(err(edit_text(&mut store, &config, "other", |t| t.replacen("due: 2026-12-24", "due: whenever", 1))).contains("due: 'whenever' is no date"));
        assert!(err(edit_text(&mut store, &config, "other", with("deadline: never"))).contains("deadline: 'never' is no date"));
        assert!(err(edit_text(&mut store, &config, "other", with("hours: lots"))).contains("'hours' is a number"));
        edit_text(&mut store, &config, "other", with("hours: 3")).unwrap();
    }

    #[test]
    fn only_your_own_time_is_corrected_in_the_editor() {
        let (_d, mut store, config) = editor_store();
        let closed = "[2026-12-20T10:00:00+01:00/2026-12-20T11:00:00+01:00]";
        assert!(err(edit_text(&mut store, &config, "other", with(&format!("time: {{bob: {}}}", closed)))).contains("the time of bob is theirs"));
        assert!(err(edit_text(&mut store, &config, "other", with("time: {alice: [2026-12-20T10:00:00+01:00/]}"))).contains("a timer is started with cake start"));
        edit_text(&mut store, &config, "other", with(&format!("time: {{alice/claude-code: {}}}", closed))).unwrap();
        assert_eq!(store.get_item("other").unwrap().tracked_seconds(), 3600);
    }

    #[test]
    fn union_counts_overlaps_once() {
        assert_eq!(super::union_seconds(vec![(0, 10), (5, 15), (20, 30)]), 25);
        assert_eq!(super::union_seconds(vec![(20, 30), (0, 40)]), 40);
        assert_eq!(super::union_seconds(vec![]), 0);
    }
}
