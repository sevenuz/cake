//! the tree modules: the tree fills the screen; the module's items are
//! editable, parents give context. Every key saves at once; items changed
//! this run keep a check until the form quits, and `u` puts an item back
//! to how it was.

use super::tree::Tree;
use super::*;
use std::collections::HashSet;

/// an item of the ALL tab at filter `level`: 0 open work (inbox, task,
/// doing, review), 1 also notes, 2 also done and dropped
fn in_all(i: &Value, level: u8) -> bool {
    match str_of(i, "status") {
        "inbox" | "task" | "doing" | "review" => true,
        "done" | "dropped" => level >= 2,
        _ => level >= 1,
    }
}

fn closed(i: &Value) -> bool {
    matches!(str_of(i, "status"), "done" | "dropped")
}

/// is `i` one of the module's items
pub(super) fn matches(kind: Module, i: &Value, all: &[Value], user: &str, since: i64) -> bool {
    let status = str_of(i, "status");
    let open = |id: &str| find(all, id).is_some_and(|x| matches!(str_of(x, "status"), "inbox" | "task" | "doing" | "review"));
    let blocks_open = i["blocks"].as_array().is_some_and(|b| b.iter().any(|b| open(b.as_str().unwrap_or(""))));
    match kind {
        // read only: what agents did; finished work is in review instead
        Module::News => status != "review" && news_what(i, user, since).is_some(),
        Module::Inbox => status == "inbox" || (status == "task" && i["assignee"].is_null()),
        // a task for you that someone else's work waits on
        Module::Answer => status == "task" && str_of(i, "assignee") == user && blocks_open,
        Module::Review => status == "review" && (str_of(i, "owner") == user || i["owner"].is_null()),
        Module::Mine => str_of(i, "assignee") == user && matches!(status, "task" | "doing") && !blocks_open,
        Module::All => !closed(i),
        Module::Dump => false,
    }
}

/// all items with closed ones only when changed this run; `cake ls` runs
/// again only when the store changed on disk (own saves, agents, sync)
fn load(ui: &mut Ui, cake: &Cake, root: &Path, changed: &HashSet<String>, with_closed: bool) -> Result<Vec<Value>, Box<dyn Error>> {
    let stamp = crate::tui::disk_stamp(&root.join("items"));
    let fresh = match ui.run.cache.get(root) {
        Some((s, items)) if *s == stamp => items.clone(),
        _ => {
            let items = cake.call(&["ls", "-l", "-A"])?;
            ui.run.cache.insert(root.to_path_buf(), (stamp, items.clone()));
            items
        }
    };
    Ok(fresh.into_iter().filter(|i| with_closed || !closed(i) || changed.contains(str_of(i, "id"))).collect())
}

pub(super) fn count(cake: &Cake, kind: Module, user: &str, since: i64) -> Result<usize, Box<dyn Error>> {
    let all = cake.call(&["ls", "-l"])?;
    Ok(all.iter().filter(|i| matches(kind, i, &all, user, since)).count())
}

/// who `w` cycles through: you, ai, agents and people of the store config
fn who_cycle(root: &Path, user: &str) -> Vec<String> {
    let sc = crate::config::Config::store(root).unwrap_or_default();
    let mut list = vec![user.to_string(), "ai".to_string()];
    for a in sc.agents.iter().chain(&sc.people) {
        if !list.contains(a) {
            list.push(a.clone());
        }
    }
    list
}

/// what a key does to the hovered item
#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Done,
    Drop,
    Task,
    Note,
    /// start or stop the timer
    Timer,
    /// news: back to the user
    Hold,
    /// the next in the who cycle
    Who,
    /// the next priority
    Prio,
}

/// a group of the key line
enum Key {
    /// keys that change the hovered item: (key, what, then the next item)
    Item(&'static [(Act, Do, bool)]),
    /// a key of the card (own words, not ok)
    Card(Act),
    /// keys handled elsewhere, shown as they are
    Hint(&'static str),
    /// ALL: the filter, its label the next level
    Filter,
}

/// per module the item keys in key line order with their label: what
/// works where is defined here only, for the handler and the key line
fn item_keys(module: Module) -> &'static [(Key, &'static str)] {
    const WHO: (Key, &str) = (Key::Item(&[(Act::Who, Do::Who, false)]), "who");
    const PRIO: (Key, &str) = (Key::Item(&[(Act::Prio, Do::Prio, false)]), "prio");
    const DUE: (Key, &str) = (Key::Hint(":due"), "");
    match module {
        Module::Inbox => &[(Key::Item(&[(Act::Task, Do::Task, false), (Act::Note, Do::Note, true), (Act::Drop, Do::Drop, true)]), "task note drop"), WHO, PRIO, DUE],
        Module::News => &[(Key::Hint("read only:"), ""), (Key::Item(&[(Act::Timer, Do::Hold, true)]), "stop agent"), (Key::Item(&[(Act::Drop, Do::Drop, true)]), "drop")],
        Module::All => &[
            (Key::Filter, ""),
            // ALL: park a task right where it is
            (Key::Item(&[(Act::Complete, Do::Done, true), (Act::Drop, Do::Drop, true), (Act::Note, Do::Note, false), (Act::Task, Do::Task, false)]), "done drop note task"),
            WHO,
            PRIO,
            DUE,
        ],
        Module::Mine => &[(Key::Item(&[(Act::Timer, Do::Timer, false), (Act::Complete, Do::Done, true), (Act::Drop, Do::Drop, true)]), "start done drop"), WHO, PRIO],
        Module::Answer => &[(Key::Hint("1-9"), "pick"), (Key::Card(Act::Insert), "own words")],
        Module::Review => &[(Key::Item(&[(Act::Complete, Do::Done, true)]), "ok"), (Key::Item(&[(Act::Drop, Do::Drop, true)]), "drop"), (Key::Card(Act::Insert), "not ok")],
        Module::Dump => &[],
    }
}

/// the change `act` makes to `item` in `module` and whether the cursor
/// then moves on; None when the key does nothing to items there
fn action(module: Module, act: Act, item: &Value, whos: &[String]) -> Option<(Change, bool)> {
    let (_, what, next) = item_keys(module).iter().find_map(|(k, _)| match k {
        Key::Item(acts) => acts.iter().find(|(a, _, _)| *a == act),
        _ => None,
    })?;
    let change = match what {
        Do::Done => Change::Status("done"),
        Do::Drop => Change::Status("dropped"),
        Do::Task => Change::Status("task"),
        Do::Note => Change::Status("note"),
        Do::Timer => Change::Timer(str_of(item, "status") != "doing"),
        Do::Hold => Change::Hold,
        Do::Who => {
            let at = item["assignee"].as_str().and_then(|w| whos.iter().position(|x| x == w));
            Change::Who(Some(whos[at.map_or(0, |a| (a + 1) % whos.len())].clone()))
        }
        Do::Prio => Change::Prio(match item["priority"].as_u64() {
            None => Some(1),
            Some(p) if p >= 3 => None,
            Some(p) => Some(p + 1),
        }),
    };
    Some((change, *next))
}

/// the key line of a module: the box's keys, or the tree's with the
/// module's item keys; `? keys` always last, kept when the line is cut
fn legend(keymap: &Keymap, module: Module, in_box: bool, with_options: bool, all_filter: u8) -> Vec<(String, String)> {
    let ks = |a: Act| keymap.keys_of(a);
    let mut parts: Vec<(String, String)> = if in_box && with_options {
        vec![("j/k 1-9".into(), "choose".into()), (ks(Act::Confirm), "save".into()), (ks(Act::Insert), "own words".into())]
    } else if in_box {
        vec![("j/k".into(), "scroll".into())]
    } else {
        item_keys(module)
            .iter()
            .map(|(k, label)| match k {
                Key::Item(acts) => (acts.iter().map(|(a, _, _)| ks(*a)).collect::<Vec<_>>().join("/"), label.to_string()),
                Key::Card(a) => (ks(*a), label.to_string()),
                Key::Hint(text) => (text.to_string(), label.to_string()),
                Key::Filter => (ks(Act::Filter), ["more", "closed too", "focus"][all_filter as usize % 3].into()),
            })
            .collect()
    };
    if !in_box {
        parts.insert(0, (format!("{}/{}", ks(Act::Next), ks(Act::Previous)), "next prev".into()));
        parts.push((ks(Act::Open), "open".into()));
        parts.push((format!("{}/{}", ks(Act::Add), ks(Act::AddChild)), "new".into()));
    }
    parts.extend([
        (ks(Act::Focus), if in_box { "tree".into() } else { "details".into() }),
        (ks(Act::Editor), "edit".into()),
        (format!("{}/{}", ks(Act::PrevModule), ks(Act::NextModule)), "module".into()),
        (ks(Act::Quit), "quit".into()),
        (ks(Act::Help), "keys".into()),
    ]);
    parts
}

/// a `:` field command as a change: due, deadline, who, prio, est, tag,
/// parent, id, move; the error says what is wrong or what works here
fn parse_command(module: Module, line: &str, root: &Path, user: &str, stores: &[String]) -> Result<Change, String> {
    let (cmd, arg) = line.split_once(' ').map_or((line, ""), |(c, a)| (c, a.trim()));
    let date = |a: &str| match a {
        "" | "-" => Ok(None),
        a => crate::util::parse_date(a).map(Some),
    };
    let ours = module.commands().contains(&cmd);
    let unknown = || format!("unknown command :{} in {}; here: {}", cmd, module.name(), module.command_hint());
    if !ours {
        return Err(unknown());
    }
    match cmd {
        "due" => date(arg).map(Change::Due),
        "deadline" => date(arg).map(Change::Deadline),
        "who" => match crate::config::Config::default().who(root, if arg.is_empty() { "-" } else { arg }) {
            Ok(w) => Ok(Change::Who(if arg == "me" { Some(user.to_string()) } else { w })),
            Err(e) => Err(e.to_string()),
        },
        "prio" => match arg.parse::<u64>() {
            Ok(p) if (1..=3).contains(&p) => Ok(Change::Prio(Some(p))),
            _ if arg.is_empty() || arg == "-" || arg == "0" => Ok(Change::Prio(None)),
            _ => Err("prio is 1, 2, 3 or - for none".into()),
        },
        "est" => Ok(Change::Est(if arg.is_empty() { "-".into() } else { arg.to_string() })),
        "tag" if !arg.is_empty() => Ok(Change::Tags(arg.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| t.trim_start_matches('#')).collect::<Vec<_>>().join(","))),
        "tag" => Err("tag doc · tag ~doc".into()),
        "parent" if !arg.is_empty() => Ok(Change::Parent(arg.to_string())),
        "parent" => Err("parent <id> · parent - (top level)".into()),
        "id" if !arg.is_empty() => Ok(Change::Rename(arg.to_string())),
        "id" => Err("id <new>: topic first, 1–3 words, e.g. id merge-driver".into()),
        "move" if stores.iter().any(|s| s == arg) => Ok(Change::Move(arg.to_string())),
        "move" => Err(format!("no store '{}': {}", arg, stores.join(", "))),
        _ => Err(unknown()),
    }
}

/// the state of one module run
struct State {
    cur_id: String,
    /// added this run (a, A): shown as open items of the module
    added: HashSet<String>,
    opened: HashSet<String>,
    /// the detail box has the focus
    in_box: bool,
    /// the option marked in the box (answer, review)
    sel: usize,
    /// lines the box text is scrolled
    scroll: u16,
    help: bool,
    /// center the view on the cursor at the next paint (zz)
    center: bool,
    note: Option<(String, bool)>,
    /// items decided in this run of the module
    decided: usize,
}

/// what stays the same while a module runs in one store
struct Ctx<'a> {
    cake: &'a Cake<'a>,
    root: &'a Path,
    kind: Module,
    user: &'a str,
    /// the store's name
    store: &'a str,
    since: i64,
    /// who a task from the inbox gets (None: nobody)
    sort_who: Option<String>,
    /// the other stores, for :move
    stores: Vec<String>,
    /// who `w` cycles through
    whos: Vec<String>,
}

/// one pass of the module loop: the tree, its rows and the hovered item
struct Shown<'a> {
    tree: Tree<'a>,
    all: &'a [Value],
    rows: Vec<super::tree::Row>,
    cur: usize,
    item: Value,
    editable: bool,
    /// answer, review: the card has options for the hovered item
    with_options: bool,
    n_opts: usize,
    reopen: bool,
    /// nothing left to decide in the module
    all_done: bool,
    /// the ALL filter level
    level: u8,
}

impl Shown<'_> {
    fn id_at(&self, n: usize) -> String {
        self.rows[n].id.clone()
    }

    /// the next or previous open module item, `from` when there is none
    fn step(&self, from: usize, down: bool) -> usize {
        let mut n = from;
        loop {
            n = if down { n + 1 } else { n.wrapping_sub(1) };
            match self.rows.get(n) {
                Some(r) if r.editable && !r.changed => return n,
                Some(_) => (),
                None => return from,
            }
        }
    }
}

/// how loading the rows went
enum Rows<'a> {
    Shown(Box<Shown<'a>>),
    /// the tag filter matched nothing: it is cleared, load again
    Again,
    /// nothing to show in this store
    Empty,
}

/// the items of the store this run shows, closed ones only when changed
/// this run or with the ALL filter at its last level, in the run's order
fn load_items(ui: &mut Ui, ctx: &Ctx, changed: &HashSet<String>, level: u8) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut all = load(ui, ctx.cake, ctx.root, changed, level >= 2)?;
    keep_order(ui.run.order.entry(ctx.root.to_path_buf()).or_default(), &mut all);
    Ok(all)
}

/// the module's items as tree rows and the cursor on its item; counts,
/// the total and the header's done mark follow what is shown
fn load_rows<'a>(ui: &mut Ui, ctx: &Ctx, st: &mut State, all: &'a [Value], changed: &HashSet<String>, level: u8) -> Rows<'a> {
    let (kind, user, since) = (ctx.kind, ctx.user, ctx.since);
    let tagged = |i: &Value| ui.run.tag_filter.as_ref().is_none_or(|t| i["tags"].as_array().is_some_and(|ts| ts.iter().any(|x| x.as_str() == Some(t))));
    let mut matched: Vec<String> = all
        .iter()
        .filter(|i| tagged(i) && if kind == Module::All { in_all(i, if ui.run.tag_filter.is_some() { level.max(1) } else { level }) } else { matches(kind, i, all, user, since) })
        .map(|i| str_of(i, "id").to_string())
        .collect();
    matched.extend(st.added.iter().filter(|id| !matched.contains(id)).cloned().collect::<Vec<_>>());
    // ALL shows the whole way up, the modules `tree_depth` parents
    let depth = if kind == Module::All { crate::store::MAX_DEPTH } else { ui.cfg.tree_depth };
    let mut tree = Tree::new(all, matched, depth);
    tree.changed = changed.clone();
    tree.opened = st.opened.clone();
    tree.accent = Some(kind.accent());
    if kind == Module::All {
        tree.mine = Some(user.to_owned());
    }
    tree.tags = !ui.run.hide_tags;
    if let Some(at) = ui.run.at.take() {
        st.cur_id = at.clone();
        st.opened.insert(at);
        st.center = true;
    }
    let rows = tree.rows();
    if rows.is_empty() && ui.run.tag_filter.is_some() {
        st.note = Some((format!("no #{} here", ui.run.tag_filter.take().unwrap()), true));
        return Rows::Again;
    }
    if rows.is_empty() {
        return Rows::Empty;
    }
    // the last open item decided: the module stays, the header marks it
    // done and the note line says how to go on
    // news is read only: nothing to decide, never "done"
    let all_done = !matches!(kind, Module::All | Module::News) && !rows.iter().any(|r| r.editable && !r.changed);
    // items that arrive during the run (a parent goes to review when its
    // last child closes) raise the module's count and the total
    let here = rows.iter().filter(|r| r.editable).count();
    if let Some(c) = ui.run.counts.get_mut(ui.run.step).filter(|c| here > **c && kind != Module::All) {
        if kind != Module::News {
            ui.run.total += here - *c;
        }
        *c = here;
    }
    if let Some(d) = ui.run.done.get_mut(ui.run.step) {
        *d = all_done;
    }
    if all_done && st.note.is_none() {
        st.note = Some((format!("{} all done here · {} next module", style::g().check, ui.keys.keys_of(Act::NextModule)), false));
    }
    // the cursor stays on its item; at first the first open module item
    let cur = rows
        .iter()
        .position(|r| r.id == st.cur_id)
        .or_else(|| rows.iter().position(|r| r.editable && !r.changed))
        .or_else(|| rows.iter().position(|r| r.editable))
        .unwrap_or(0);
    if rows[cur].id != st.cur_id {
        (st.sel, st.scroll) = (0, 0);
    }
    st.cur_id = rows[cur].id.clone();
    let item = tree.item(&st.cur_id).cloned().unwrap_or_default();
    let editable = rows[cur].editable;
    // answer, review: options for an open item; a review decided in
    // this run (ok, drop) can still be sent back as not ok yet
    let reopen = kind == Module::Review && changed.contains(&st.cur_id) && matches!(str_of(&item, "status"), "done" | "dropped");
    let with_options = editable && kind.cards() && (reopen || matches(kind, &item, all, user, since));
    let n_opts = if with_options { card_of(kind, &item, all).1.len() } else { 0 };
    Rows::Shown(Box::new(Shown { tree, all, rows, cur, item, editable, with_options, n_opts, reopen, all_done, level }))
}

/// the screen of one pass: the head line and the tree, the hovered
/// item's box, the key line
fn build_screen(ui: &Ui, ctx: &Ctx, st: &mut State, v: &Shown) -> Result<Screen, Box<dyn Error>> {
    let (kind, user, since) = (ctx.kind, ctx.user, ctx.since);
    let results: std::collections::HashMap<String, String> =
        ui.run.results.iter().filter(|(k, _)| k.root == ctx.root).map(|(k, v)| (k.id.clone(), v.clone())).collect();
    let view = View { kind, user, since, results: &results, reopen: v.reopen };
    let width = column_width(ui.term.size()?.width, ui.cfg.max_width);
    // the last column is the scrollbar's
    let lines = v.tree.lines(&v.rows, v.cur, width.saturating_sub(2), &|i, context| fields(i, user, since, kind == Module::News, context), st.in_box);
    let (card_title, card, choices) = view.detail(&v.item, v.all, v.editable, (st.in_box && v.with_options).then_some(st.sel), width);
    let parts = legend(&ui.keys, kind, st.in_box, v.with_options, ui.run.all_filter);
    let parts: Vec<(&str, &str)> = parts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let title = if kind == Module::All { ["open work, by score", "open work and notes", "everything, closed too"][v.level as usize % 3] } else { kind.title() };
    let mut head = vec![Span::styled(format!("{} · {}", title, ctx.store), bold().fg(kind.accent().1))];
    if let Some(t) = &ui.run.tag_filter {
        head.push(Span::styled(format!(" · #{}", t), Style::default().fg(theme::t().tag)));
    }
    if kind == Module::All && !ui.run.summary.is_empty() {
        head.push(Span::styled(format!(" · {}", ui.run.summary), dim()));
    }
    let mut tree_lines = vec![Line::from(head)];
    tree_lines.extend(lines);
    Ok(Screen {
        tree: tree_lines,
        tree_focus: Some(v.cur + 1),
        center: std::mem::take(&mut st.center),
        card_title,
        card,
        choices,
        card_active: st.in_box,
        scroll: st.scroll,
        keys: keys(&parts),
        note: st.note.take(),
        help: if st.help { ui.keys.help() } else { vec![] },
        ..Default::default()
    })
}

/// keys only the box has: options or scrolling; true when handled
fn box_key(ui: &Ui, st: &mut State, act: Act, v: &Shown) -> bool {
    let (with_options, n_opts) = (v.with_options, v.n_opts);
    match act {
        Act::Down if with_options => st.sel = (st.sel + 1).min(n_opts - 1),
        Act::Up if with_options => st.sel = st.sel.saturating_sub(1),
        Act::Top if with_options => st.sel = 0,
        Act::Bottom if with_options => st.sel = n_opts - 1,
        Act::Top => st.scroll = 0,
        Act::Bottom => st.scroll = ui.run.box_max,
        Act::Down => st.scroll = st.scroll.saturating_add(1),
        Act::Up => st.scroll = st.scroll.saturating_sub(1),
        Act::HalfDown => st.scroll = st.scroll.saturating_add(5),
        Act::HalfUp => st.scroll = st.scroll.saturating_sub(5),
        Act::Back => st.in_box = false,
        Act::Confirm if !with_options => (),
        _ => return false,
    }
    true
}

/// one key on the tree (or a box key the box left): moves, module moves,
/// changes; Some when the module ends
fn handle_act(ui: &mut Ui, ctx: &Ctx, st: &mut State, v: &Shown, screen: &mut Screen, act: Act) -> Result<Option<Leave>, Box<dyn Error>> {
    let kind = ctx.kind;
    let (cur, last, page) = (v.cur, v.rows.len() - 1, 10usize);
    let context = || Some((format!("context: not in {}, no actions here", kind.name()), true));
    let mut change = None;
    let mut then_next = false;
    match act {
        Act::Down => st.cur_id = v.id_at((cur + 1).min(last)),
        Act::Up => st.cur_id = v.id_at(cur.saturating_sub(1)),
        Act::Top => st.cur_id = v.id_at(0),
        Act::Bottom => st.cur_id = v.id_at(last),
        Act::HalfDown => st.cur_id = v.id_at((cur + page).min(last)),
        Act::HalfUp => st.cur_id = v.id_at(cur.saturating_sub(page)),
        // answer, review: n and p walk the questions
        Act::Next => st.cur_id = v.id_at(v.step(cur, true)),
        Act::Previous => st.cur_id = v.id_at(v.step(cur, false)),
        Act::Help => st.help = true,
        Act::Open => toggle(&mut st.opened, &st.cur_id),
        Act::Back => st.opened.clear(),
        Act::Focus => st.in_box = !st.in_box,
        Act::Confirm if !st.in_box => st.in_box = true,
        Act::Editor => {
            if let Err(e) = crate::tui::suspend(&mut ui.term, ctx.root, &["edit", &st.cur_id]) {
                st.note = Some((format!("editor: {}", e), true));
            }
        }
        Act::PrevModule => return Ok(Some(Leave::Prev)),
        Act::NextModule if kind == Module::All => st.note = Some(("the last tab: q closes the form".into(), false)),
        // all done: on like the flow goes, past empty modules
        Act::NextModule if v.all_done || kind == Module::News => return Ok(Some(Leave::Done)),
        Act::NextModule => return Ok(Some(Leave::Next)),
        Act::Quit => return Ok(Some(Leave::Quit)),
        // the last tab: nothing left to lose, q quits
        Act::Add | Act::AddChild => {
            let parent = (act == Act::AddChild).then(|| st.cur_id.clone());
            if let Some(id) = add_item(ui, screen, ctx.cake, ctx.store, parent.as_deref())? {
                // shown as an open item of this module, the cursor on it
                st.added.insert(id.clone());
                if let Some(p) = parent {
                    st.opened.insert(p);
                }
                st.cur_id = id;
            }
            st.note = screen.note.take();
        }
        Act::Undo => match ui.run.before.get(&ItemKey::new(ctx.root, &st.cur_id)) {
            Some(b) => change = Some(Change::Undo(b.clone())),
            None => st.note = Some(("nothing to undo here".into(), false)),
        },
        Act::Task | Act::Note | Act::Drop | Act::Who | Act::Prio | Act::Timer | Act::Complete | Act::Insert | Act::Choose(_) | Act::Confirm if !v.editable => st.note = context(),
        // the box: <cr> saves the marked option
        Act::Confirm => change = choose(ui, screen, kind, &v.item, v.all, st.sel)?,
        Act::Choose(n) if v.with_options => change = choose(ui, screen, kind, &v.item, v.all, n as usize - 1)?,
        Act::Insert if v.with_options => change = choose(ui, screen, kind, &v.item, v.all, v.n_opts - 1)?,
        Act::Filter if kind == Module::All => ui.run.all_filter = (ui.run.all_filter + 1) % 3,
        Act::Center => st.center = true,
        Act::Tags => ui.run.hide_tags = !ui.run.hide_tags,
        Act::Command => {
            let Some(line) = ui.input(screen, ":", &kind.command_hint())? else { return Ok(None) };
            let cmd = line.split_once(' ').map_or(line.as_str(), |(c, _)| c);
            let ours = kind.commands().contains(&cmd);
            match cmd {
                "" => (),
                "q" | "q!" | "wq" | "x" => return Ok(Some(Leave::Quit)),
                "w" => return Ok(Some(Leave::Done)),
                // a filter, not a change: works on any row
                "filter" => ui.run.tag_filter = Some(line[cmd.len()..].trim().trim_start_matches('#').to_string()).filter(|t| !t.is_empty()),
                _ if ours && !v.editable => st.note = context(),
                "all" if ours => all_below(ui, ctx, st, v, screen)?,
                _ => match parse_command(kind, &line, ctx.root, ctx.user, &ctx.stores) {
                    Ok(c) => change = Some(c),
                    Err(e) => st.note = Some((e, true)),
                },
            }
        }
        a => {
            if let Some((c, next)) = action(kind, a, &v.item, &ctx.whos) {
                (change, then_next) = (Some(c), next);
            }
        }
    }
    // a chosen option moves on
    if matches!(act, Act::Confirm | Act::Choose(_) | Act::Insert) && change.is_some() {
        then_next = true;
    }
    if let Some(c) = change {
        let ok = commit(ui, ctx, screen, st, &v.item, &c)?;
        if let (true, Change::Rename(new)) = (ok, &c) {
            st.cur_id = new.clone();
        }
        if ok && then_next {
            st.cur_id = v.id_at(v.step(cur, true));
            st.in_box = false;
        }
    }
    Ok(None)
}

/// :all in the inbox: this row's status and who for every inbox item below it
fn all_below(ui: &mut Ui, ctx: &Ctx, st: &mut State, v: &Shown, screen: &mut Screen) -> Result<(), Box<dyn Error>> {
    let all = v.all;
    let below: Vec<Value> = all
        .iter()
        .filter(|i| matches(ctx.kind, i, all, ctx.user, ctx.since) && str_of(i, "id") != st.cur_id && has_ancestor(all, i, &st.cur_id))
        .cloned()
        .collect();
    let status: &'static str = match str_of(&v.item, "status") {
        "task" => "task",
        "dropped" => "dropped",
        "" | "note" => "note",
        _ => "inbox",
    };
    for b in &below {
        commit(ui, ctx, screen, st, b, &Change::Status(status))?;
        if status == "task" {
            let w = Change::Who(v.item["assignee"].as_str().map(String::from));
            commit(ui, ctx, screen, st, b, &w)?;
        }
    }
    if st.note.is_none() {
        st.note = Some((format!("{} items below took this row's status", below.len()), false));
    }
    Ok(())
}

/// runs one module in one store; returns (items changed, how it left)
pub(super) fn run(ui: &mut Ui, cake: &Cake, root: &Path, kind: Module, user: &str, store: &str, since: i64) -> Result<(usize, Leave), Box<dyn Error>> {
    let sort_who = match ui.cfg.sort_who.as_str() {
        "-" => None,
        "me" => Some(user.to_string()),
        w => Some(w.to_string()),
    };
    let stores: Vec<String> = crate::stores::all()?.into_iter().map(|(n, _)| n).filter(|n| n != store).collect();
    let ctx = Ctx { cake, root, kind, user, store, since, sort_who, stores, whos: who_cycle(root, user) };
    ui.run.module = kind;
    let mut st = State { cur_id: String::new(), added: HashSet::new(), opened: HashSet::new(), in_box: false, sel: 0, scroll: 0, help: false, center: false, note: None, decided: 0 };
    loop {
        let changed = ui.run.changed.entry((root.to_path_buf(), kind)).or_default().clone();
        let level = if kind == Module::All { ui.run.all_filter } else { 0 };
        let all = load_items(ui, &ctx, &changed, level)?;
        let v = match load_rows(ui, &ctx, &mut st, &all, &changed, level) {
            Rows::Shown(v) => v,
            Rows::Again => continue,
            Rows::Empty => return Ok((st.decided, Leave::Empty)),
        };
        let mut screen = build_screen(ui, &ctx, &mut st, &v)?;
        ui.draw(&screen)?;
        st.scroll = st.scroll.min(ui.run.box_max);
        if st.help {
            st.help = false;
            let _ = ui.keys.act()?;
            continue;
        }
        let act = ui.keys.act()?;
        if st.in_box && box_key(ui, &mut st, act, &v) {
            continue;
        }
        if let Some(leave) = handle_act(ui, &ctx, &mut st, &v, &mut screen, act)? {
            return Ok((st.decided, leave));
        }
    }
}

/// sorts `all` by the place each item was first seen; new ones go last
/// in the order they come
fn keep_order(seen: &mut std::collections::HashMap<String, usize>, all: &mut [Value]) {
    for i in all.iter() {
        let n = seen.len();
        seen.entry(str_of(i, "id").to_string()).or_insert(n);
    }
    all.sort_by_key(|i| seen[str_of(i, "id")]);
}

fn toggle(set: &mut HashSet<String>, id: &str) {
    if !set.remove(id) {
        set.insert(id.to_string());
    }
}

fn has_ancestor(all: &[Value], i: &Value, id: &str) -> bool {
    let mut p = find(all, str_of(i, "parent"));
    for _ in 0..crate::store::MAX_DEPTH {
        match p {
            Some(x) if str_of(x, "id") == id => return true,
            Some(x) => p = find(all, str_of(x, "parent")),
            None => return false,
        }
    }
    false
}

/// option `pick` of the card as a change; the last one asks for text
fn choose(ui: &mut Ui, screen: &mut Screen, kind: Module, item: &Value, all: &[Value], pick: usize) -> Result<Option<Change>, Box<dyn Error>> {
    let (_, options) = card_of(kind, item, all);
    if pick >= options.len() {
        return Ok(None);
    }
    if pick == options.len() - 1 && kind != Module::Answer {
        // room for the doubts; empty is fine: then it is just to talk
        let Some(text) = ui.overlay(screen, "not ok yet #discuss")? else { return Ok(None) };
        return Ok(Some(Change::Talk(text)));
    }
    if pick == options.len() - 1 {
        let Some(text) = ui.input(screen, "your answer:", "")?.filter(|t| !t.is_empty()) else { return Ok(None) };
        return Ok(Some(Change::Answer(text)));
    }
    Ok(Some(match kind {
        Module::Answer => Change::Answer(answer_of(&options[pick])),
        _ if pick == 0 => Change::Status("done"),
        _ => Change::Status("dropped"),
    }))
}

/// applies one change, remembers the item as changed and how it was;
/// false (and a note) when it failed
fn commit(ui: &mut Ui, ctx: &Ctx, screen: &mut Screen, st: &mut State, item: &Value, change: &Change) -> Result<bool, Box<dyn Error>> {
    let (root, note, decided) = (ctx.root, &mut st.note, &mut st.decided);
    let id = str_of(item, "id").to_string();
    let key = ItemKey::new(root, &id);
    let result = match ui.save(screen, || apply(ctx.cake, item, change, ctx.user, ctx.sort_who.as_deref()))? {
        Ok(r) => r,
        Err(e) => {
            *note = Some((format!("{}: {}", id, e), true));
            return Ok(false);
        }
    };
    let changed = ui.run.changed.entry((root.to_path_buf(), ui.run.module)).or_default();
    if let Change::Rename(new) = change {
        // not a decision: the row keeps what was decided under its new id
        let to = ItemKey::new(root, new);
        if changed.remove(&id) {
            changed.insert(new.clone());
        }
        if let Some(b) = ui.run.before.remove(&key) {
            ui.run.before.insert(to.clone(), b);
        }
        if let Some(r) = ui.run.results.remove(&key) {
            ui.run.results.insert(to, r);
        }
        *note = Some((result, false));
    } else if let Change::Parent(_) = change {
        // not a decision either: the item still waits to be sorted
        *note = Some((result, false));
    } else if let Change::Undo(_) = change {
        changed.remove(&id);
        ui.run.before.remove(&key);
        ui.run.results.remove(&key);
        *decided = decided.saturating_sub(1);
        if ui.run.module.decides() {
            ui.run.handled = ui.run.handled.saturating_sub(1);
        }
    } else {
        if !ui.run.before.contains_key(&key) {
            changed.insert(id);
            ui.run.before.insert(key.clone(), before(item));
            *decided += 1;
            // news is read only: not in the progress
            if ui.run.module.decides() {
                ui.run.handled += 1;
            }
        }
        if !result.is_empty() {
            ui.run.results.insert(key, result);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn module_items() {
        let all = vec![
            json!({"id": "in", "status": "inbox"}),
            json!({"id": "t0", "status": "task"}),
            json!({"id": "q", "status": "task", "assignee": "jul", "blocks": ["w"]}),
            json!({"id": "w", "status": "task", "assignee": "ai", "blocked_by": ["q"]}),
            json!({"id": "m", "status": "doing", "assignee": "jul"}),
            json!({"id": "r", "status": "review", "owner": "jul"}),
            json!({"id": "n", "status": "task", "assignee": "ai", "by": "claude-code", "created": "2026-11-14T10:00:00Z"}),
        ];
        let ids = |k: Module| -> Vec<&str> { all.iter().filter(|i| matches(k, i, &all, "jul", 1)).map(|i| str_of(i, "id")).collect() };
        assert_eq!(ids(Module::Inbox), ["in", "t0"]);
        assert_eq!(ids(Module::Answer), ["q"]);
        assert_eq!(ids(Module::Mine), ["m"]);
        assert_eq!(ids(Module::Review), ["r"]);
        assert_eq!(ids(Module::News), ["n"]);
        let finished = vec![json!({"id": "f", "status": "review", "by": "claude-code", "created": "2026-11-14T10:00:00Z"})];
        assert!(!matches(Module::News, &finished[0], &finished, "jul", 1), "finished work is in review, not news");
    }

    #[test]
    fn all_filter_levels() {
        let ids = |level: u8| -> Vec<&str> {
            ["inbox", "task", "doing", "review", "", "done", "dropped"].into_iter().filter(|s| in_all(&json!({"status": if s.is_empty() { Value::Null } else { json!(s) }}), level)).collect()
        };
        assert_eq!(ids(0), ["inbox", "task", "doing", "review"]);
        assert_eq!(ids(1), ["inbox", "task", "doing", "review", ""]);
        assert_eq!(ids(2).len(), 7);
    }

    #[test]
    fn the_key_table_drives_actions_and_the_key_line() {
        style::init("unicode");
        let keymap = Keymap::new(&Default::default()).unwrap();
        let line = |m: Module| legend(&keymap, m, false, false, 0).iter().map(|(k, w)| format!("{} {}", k, w).trim_end().to_string()).collect::<Vec<_>>().join("  ");
        assert!(line(Module::Inbox).starts_with("n/p next prev  t/N/dd task note drop  w who  P prio  :due  o open"), "{}", line(Module::Inbox));
        assert!(line(Module::Review).contains("c ok  dd drop  i not ok"), "{}", line(Module::Review));
        assert!(line(Module::All).contains("f more  c/dd/N/t done drop note task"), "{}", line(Module::All));
        assert!(line(Module::News).contains("read only:  s stop agent"), "{}", line(Module::News));
        let item = json!({"id": "a", "status": "doing", "assignee": "jul", "priority": 3});
        let whos = vec!["jul".to_string(), "ai".to_string()];
        let act = |m: Module, a: Act| action(m, a, &item, &whos);
        assert!(matches!(act(Module::Inbox, Act::Note), Some((Change::Status("note"), true))));
        assert!(matches!(act(Module::All, Act::Note), Some((Change::Status("note"), false))), "ALL parks a task in place");
        assert!(act(Module::Answer, Act::Drop).is_none(), "answers are not dropped");
        assert!(matches!(act(Module::Mine, Act::Timer), Some((Change::Timer(false), false))), "doing: stop");
        assert!(matches!(act(Module::News, Act::Timer), Some((Change::Hold, true))));
        assert!(matches!(act(Module::Mine, Act::Who), Some((Change::Who(Some(w)), false)) if w == "ai"));
        assert!(matches!(act(Module::Inbox, Act::Prio), Some((Change::Prio(None), false))), "after 3: none");
        assert!(act(Module::Review, Act::Who).is_none());
    }

    #[test]
    fn commands_parse_into_changes() {
        let root = Path::new("/definitely/not/here");
        let parse = |m: Module, line: &str| parse_command(m, line, root, "jul", &["phd".to_string()]);
        assert!(matches!(parse(Module::Review, "prio 2"), Ok(Change::Prio(Some(2)))));
        assert!(matches!(parse(Module::Review, "prio -"), Ok(Change::Prio(None))));
        assert_eq!(parse(Module::Review, "prio 7").err().unwrap(), "prio is 1, 2, 3 or - for none");
        assert!(matches!(parse(Module::Review, "tag #doc ~x"), Ok(Change::Tags(t)) if t == "doc,~x"));
        assert!(matches!(parse(Module::Inbox, "move phd"), Ok(Change::Move(s)) if s == "phd"));
        assert!(parse(Module::Inbox, "move nowhere").unwrap_err().starts_with("no store 'nowhere'"));
        assert!(parse(Module::Review, "move phd").unwrap_err().starts_with("unknown command :move in review"), "move only in the inbox");
        assert!(matches!(parse(Module::Mine, "due -"), Ok(Change::Due(None))));
        assert!(matches!(parse(Module::Mine, "est"), Ok(Change::Est(e)) if e == "-"));
        assert!(parse(Module::Answer, "who ai").is_err(), "answer has no field commands");
    }

    #[test]
    fn rows_keep_the_first_seen_order() {
        let mut seen = std::collections::HashMap::new();
        let mut all = vec![json!({"id": "a"}), json!({"id": "b"}), json!({"id": "c"})];
        keep_order(&mut seen, &mut all);
        // after a change, ls sorts b last and a new item d comes first
        let mut all = vec![json!({"id": "d"}), json!({"id": "a"}), json!({"id": "c"}), json!({"id": "b"})];
        keep_order(&mut seen, &mut all);
        let ids: Vec<&str> = all.iter().map(|i| str_of(i, "id")).collect();
        assert_eq!(ids, ["a", "b", "c", "d"]);
    }

    #[test]
    #[ignore]
    fn dump_screens_modules() {
        style::init(&std::env::var("CAKE_STYLE").unwrap_or("unicode".into()));
        let item = |id: &str, parent: &str, title: &str, extra: Value| {
            let mut v = json!({"id": id, "title": title, "parent": if parent.is_empty() { Value::Null } else { json!(parent) }, "body": format!("# {}\n\n- why: a line of text\n- done when: it shows", title)});
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            v
        };
        let all = vec![
            item("cli", "", "cake CLI: fast capture", json!({})),
            item("sync", "cli", "Sync errors that say what failed", json!({"status": "task", "assignee": "ai"})),
            item("hint", "sync", "Hint per error type", json!({"status": "task", "assignee": "claude-code", "blocked_by": ["raw"]})),
            item("raw", "hint", "Show git's raw message too?", json!({"status": "task", "assignee": "jul", "blocks": ["hint"], "body": "# Show git's raw message too?\n\nGit's own text helps experts.\n\n- a) always\n- b) only with -d (recommended)"})),
            item("feat", "sync", "Name the failed git step", json!({"status": "review", "owner": "jul"})),
            item("pass", "", "renew passport", json!({"status": "inbox"})),
            item("land", "", "call landlord", json!({"status": "task", "assignee": "jul", "due": "2026-11-20"})),
        ];
        let results = std::collections::HashMap::new();
        for (kind, cur) in [(Module::Inbox, "pass"), (Module::Answer, "raw"), (Module::Review, "feat"), (Module::Mine, "land")] {
            let tree = Tree::new(&all, all.iter().filter(|i| matches(kind, i, &all, "jul", 0)).map(|i| str_of(i, "id").to_string()), 2);
            let rows = tree.rows();
            let at = rows.iter().position(|r| r.id == cur).unwrap();
            let view = View { kind, user: "jul", since: 0, results: &results, reopen: false };
            for width in [60u16, 100] {
                let inner = column_width(width, 100);
                let it = tree.item(cur).unwrap();
                let mut tree = Tree::new(&all, tree.matched.iter().cloned(), 2);
                tree.accent = Some(kind.accent());
                let lines = tree.lines(&rows, at, inner, &|i, c| fields(i, "jul", 0, kind == Module::News, c), false);
                let (card_title, card, choices) = view.detail(it, &all, true, None, inner);
                let mut tree_lines = vec![Line::from(Span::styled(format!("{} · cake", kind.title()), bold()))];
                tree_lines.extend(lines);
                let screen = Screen { tree: tree_lines, tree_focus: Some(at + 1), card_title, card, choices, keys: keys(&[("<tab>", "details"), ("e", "edit")]), ..Default::default() };
                super::super::screens::dump(kind.name(), width, &screen, 0);
            }
        }
    }
}
