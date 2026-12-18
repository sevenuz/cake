//! `cake form`: a guided pass over what needs you, made of modules run in
//! the configured order or one by one. Every change is saved and committed
//! at once under the store's lock, so agents keep working while you think.

mod card;
mod change;
mod keys;
mod list;
mod module;
mod screen;
mod tree;

use card::*;
use change::*;
pub use module::Module;
use screen::*;

use keys::{Act, Buf, Keymap, Text as TextKey};

use crate::item::Item;
use crate::store::Store;
use crate::tui::fields::{fields, news_what, status_of};
use crate::config::Config;
use crate::tui::{bold, dim};
use crate::{error, markdown, style, theme};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap};
use ratatui::DefaultTerminal;
use std::error::Error;
use std::path::{Path, PathBuf};

/// set for the form's own cake calls: built-ins without alias overrides
pub const PLAIN_ENV: &str = "CAKE_PLAIN";

/// one store as the form uses it: read whole, written through
/// `crate::actions`
struct Cake<'a> {
    root: &'a Path,
    config: &'a Config,
}

impl Cake<'_> {
    /// one change of item `id`, saved and committed at once
    fn apply(&self, id: &str, change: &Change, sort_who: Option<&str>) -> Result<String, Box<dyn Error>> {
        crate::actions::apply(self.config, self.root, id, change, sort_who)
    }

    /// a new item `# text` (under `parent`): its id
    fn add(&self, body: &str, parent: Option<&str>) -> Result<String, Box<dyn Error>> {
        crate::actions::add(self.config, self.root, body, parent)
    }

    /// the store as `cake ls -A` lists it: every item, in its order; during
    /// a merge without the conflicted items
    fn read(&self) -> Result<list::Snapshot, Box<dyn Error>> {
        let _lock = crate::util::lock(self.root, false)?;
        let mut skip = vec![];
        if self.config.git_store(self.root) && crate::git::merge_in_progress(self.root)? {
            skip = crate::git::conflicted_files(self.root)?.iter().map(|f| self.root.join(f)).collect();
        }
        let mut store = Store::new_except(self.root, &skip)?;
        // items dropped in this run stay on the screen
        store.include_archive();
        let order = crate::commands::ordered(&store, true);
        Ok(list::Snapshot { store, order })
    }
}

/// an item of a store
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct ItemKey {
    root: PathBuf,
    id: String,
}

impl ItemKey {
    fn new(root: &Path, id: &str) -> ItemKey {
        ItemKey { root: root.to_path_buf(), id: id.to_string() }
    }
}

/// what the config sets for the whole run
struct FormConfig {
    /// widest column (config form_width)
    max_width: u16,
    /// parents shown above an item (config tree_depth)
    tree_depth: usize,
    /// who a task from the inbox module gets (config sort_who)
    sort_who: String,
}

struct Ui {
    term: DefaultTerminal,
    keys: Keymap,
    cfg: FormConfig,
    run: RunState,
}

impl Ui {
    /// the keys first: a bad binding fails before the terminal changes
    fn new(o: &Options) -> Result<Ui, Box<dyn Error>> {
        let keys = Keymap::new(&o.keys)?;
        let cfg = FormConfig { max_width: o.width, tree_depth: o.tree_depth, sort_who: o.sort_who.clone() };
        Ok(Ui { term: ratatui::init(), keys, cfg, run: RunState::default() })
    }
}

/// what this run has seen and decided so far
#[derive(Default)]
struct RunState {
    /// the modules of this run, `step` the current one
    names: Vec<Module>,
    /// how many items each module had at the start
    counts: Vec<usize>,
    step: usize,
    handled: usize,
    total: usize,
    /// the ALL tab's view: 0 open work, 1 with notes, 2 with closed items
    all_filter: u8,
    /// tags hidden in the tree (#)
    hide_tags: bool,
    /// the tree's first cursor row, once
    at: Option<String>,
    /// what dump added this run: (id, text), kept across modules
    dumped: Vec<(String, String)>,
    /// only items with this tag (`:filter doc`), in every tree
    tag_filter: Option<String>,
    /// per step: nothing left to decide (a check in the header)
    done: Vec<bool>,
    /// items changed this run per store and module: they stay in that module
    changed: std::collections::HashMap<(PathBuf, Module), std::collections::HashSet<String>>,
    /// each store as last read, with the disk stamp it was read at
    cache: std::collections::HashMap<PathBuf, (crate::tui::Stamp, std::rc::Rc<list::Snapshot>)>,
    /// how far the card text could scroll at the last draw
    box_max: u16,
    /// what this run decided, shown on the last tab
    summary: String,
    /// the module running now, the second key of `changed`
    module: Module,
    /// how changed items were before, for undo
    before: std::collections::HashMap<ItemKey, Before>,
    /// what a change gave per item (an answer, "sent back"), shown in the tree
    results: std::collections::HashMap<ItemKey, String>,
    /// per store: the place each item was first seen at this run; rows
    /// keep it, so a change never moves a row
    order: std::collections::HashMap<PathBuf, std::collections::HashMap<String, usize>>,
}

impl Ui {
    fn draw(&mut self, screen: &Screen) -> Result<(), Box<dyn Error>> {
        let size = self.term.size()?;
        let (r, max) = (&self.run, self.cfg.max_width);
        let col_w = column_width(size.width, max);
        let header_lines = header(&r.names, &r.counts, &r.done, r.step, r.handled, r.total, col_w.saturating_sub(4));
        let step = r.step;
        let mut box_max = 0;
        self.term.draw(|f| box_max = paint_max(f, &header_lines, screen, step, max))?;
        self.run.box_max = box_max;
        Ok(())
    }

    /// one frame with a spinner, then the call
    fn save<T>(&mut self, screen: &mut Screen, call: impl FnOnce() -> T) -> Result<T, Box<dyn Error>> {
        screen.note = Some((format!("{} saving", style::g().spinner[0]), false));
        self.draw(screen)?;
        let result = call();
        screen.note = None;
        Ok(result)
    }

    /// a line of text in a box over the screen (feedback); None on esc
    fn overlay(&mut self, screen: &mut Screen, title: &str) -> Result<Option<String>, Box<dyn Error>> {
        let keys_before = std::mem::replace(&mut screen.keys, keys(&[("<cr>", "save"), ("<esc> jk", "cancel")]));
        let mut buf = Buf::default();
        let result = loop {
            screen.overlay = Some((title.to_string(), buf.text(), buf.at));
            self.draw(screen)?;
            match self.keys.text()? {
                TextKey::Submit => break Some(buf.text().trim().to_string()),
                TextKey::Escape => break None,
                k => buf.apply(&k),
            }
        };
        screen.overlay = None;
        screen.keys = keys_before;
        Ok(result)
    }

    /// a line of text inside the card, `hint` dim while it is empty; None on esc
    fn input(&mut self, screen: &mut Screen, prompt: &str, hint: &str) -> Result<Option<String>, Box<dyn Error>> {
        let keys_before = std::mem::replace(&mut screen.keys, keys(&[("<cr>", "save"), ("<esc> jk", "cancel")]));
        let mut buf = Buf::default();
        // one line like vim: the prompt, then the text, the real cursor after it
        let lead = if prompt == ":" { ":".to_string() } else { format!("{} ", prompt) };
        let result = loop {
            let mut line = vec![Span::styled(lead.clone(), Style::default().fg(theme::t().hint)), Span::raw(buf.text())];
            if buf.is_empty() && !hint.is_empty() {
                line.push(Span::styled(hint.to_string(), dim()));
            }
            if prompt == ":" {
                screen.cmdline = Some((Line::from(line), lead.chars().count() + buf.at));
            } else {
                screen.input = vec![Line::default(), Line::from(line)];
                screen.cursor = Some(lead.chars().count() + buf.at);
            }
            self.draw(screen)?;
            match self.keys.text()? {
                TextKey::Submit => break Some(buf.text().trim().to_string()),
                TextKey::Escape => break None,
                k => buf.apply(&k),
            }
        };
        screen.input.clear();
        screen.cursor = None;
        screen.cmdline = None;
        screen.keys = keys_before;
        Ok(result)
    }
}

/// a: a new item into the store's inbox (with `parent`: under that row);
/// the new id, None when cancelled or failed (then a note says why)
fn add_item(ui: &mut Ui, screen: &mut Screen, cake: &Cake, store: &str, parent: Option<&str>) -> Result<Option<String>, Box<dyn Error>> {
    let title = match parent {
        Some(p) => format!("new item under {}", p),
        None => format!("new item · inbox of {}", store),
    };
    let Some(text) = ui.overlay(screen, &title)?.filter(|t| !t.is_empty()) else { return Ok(None) };
    let body = format!("# {}", text);
    match ui.save(screen, || cake.add(&body, parent))? {
        Ok(id) => {
            screen.note = Some((format!("{} added {}", style::g().check, id), false));
            Ok(Some(id))
        }
        Err(e) => {
            screen.note = Some((e.to_string(), true));
            Ok(None)
        }
    }
}

/// how a module ended
#[derive(Clone, Copy, PartialEq)]
enum Leave {
    /// everything seen: go on
    Done,
    /// nothing to show: pass it in the direction of travel
    Empty,
    Next,
    Prev,
    Quit,
}

impl Leave {
    /// how a module left after one more store left with `then`: done in
    /// one store is done, empty keeps what was, a move ends the module
    fn merge(self, then: Leave) -> Leave {
        match then {
            Leave::Done => Leave::Done,
            Leave::Empty => self,
            other => other,
        }
    }

    /// the user moved: h, l or quit
    fn moved(self) -> bool {
        matches!(self, Leave::Next | Leave::Prev | Leave::Quit)
    }
}

/// where the form goes after a module left
#[derive(Debug, PartialEq)]
enum Step {
    /// to module `n`, `back`: travelling backwards
    Go { n: usize, back: bool },
    /// the whole tree as the last tab, instead of closing by accident
    LastTab,
    /// the form closes
    End,
}

/// the step after module `n` of `len` left with `leave`; `back`: the
/// user travelled backwards; `last_tab`: the run ends in the tree
fn next_step(n: usize, len: usize, leave: Leave, back: bool, last_tab: bool) -> Step {
    let last = n + 1 == len;
    match leave {
        Leave::Quit => Step::End,
        Leave::Next | Leave::Done if last && !last_tab => Step::End,
        Leave::Next | Leave::Done | Leave::Empty if last => Step::LastTab,
        Leave::Prev => Step::Go { n: n.saturating_sub(1), back: true },
        Leave::Next => Step::Go { n: n + 1, back: false },
        // nothing here: keep the direction of travel
        Leave::Empty if back && n > 0 => Step::Go { n: n - 1, back: true },
        Leave::Empty | Leave::Done => Step::Go { n: n + 1, back: false },
    }
}

/// "inbox 2, answer 1": the modules with something decided
fn summary(modules: &[Module], counts: &[usize]) -> Vec<String> {
    modules.iter().zip(counts).filter(|(_, c)| **c > 0).map(|(m, c)| format!("{} {}", m.name(), c)).collect()
}

/// when the form last ran in a store (for news), in the local state dir
fn last_run_file(root: &Path) -> Option<PathBuf> {
    let dir = match crate::util::xdg("XDG_STATE_HOME") {
        Some(base) => base.join("cake"),
        None => {
            let base = directories::BaseDirs::new()?;
            base.state_dir().unwrap_or(base.data_local_dir()).join("cake")
        }
    };
    std::fs::create_dir_all(&dir).ok()?;
    let abs = std::fs::canonicalize(root).unwrap_or(root.to_path_buf());
    Some(dir.join(format!("form{}", abs.to_string_lossy().replace('/', "%"))))
}

fn last_run(root: &Path) -> i64 {
    last_run_file(root).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// a screen without items (empty module, the end): waits for a
/// module move or quit
fn still(ui: &mut Ui, title: &str, lines: Vec<Line<'static>>, fb: (&Cake, &str)) -> Result<Leave, Box<dyn Error>> {
    let k = |a: Act| ui.keys.keys_of(a);
    let parts = [
        (format!("{}/{}", k(Act::PrevModule), k(Act::NextModule)), "module".to_string()),
        (k(Act::Add), "new".to_string()),
        ("q".to_string(), "quit".to_string()),
        (k(Act::Help), "keys".to_string()),
    ];
    let parts: Vec<(&str, &str)> = parts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut help = false;
    let mut note = None;
    loop {
        // the same layout as the tree modules: title line on top, box below
        let mut screen = Screen {
            tree: vec![Line::from(Span::styled(title.to_string(), bold().fg(step_color(ui.run.step))))],
            tree_focus: Some(0),
            card: lines.clone(),
            keys: keys(&parts),
            help: if help { ui.keys.help() } else { vec![] },
            note: note.take(),
            ..Default::default()
        };
        ui.draw(&screen)?;
        help = false;
        match ui.keys.act()? {
            Act::Add | Act::AddChild => {
                add_item(ui, &mut screen, fb.0, fb.1, None)?;
                note = screen.note.take();
            }
            Act::PrevModule => return Ok(Leave::Prev),
            Act::NextModule => return Ok(Leave::Next),
            Act::Quit => return Ok(Leave::Quit),
            Act::Command => match ui.input(&mut screen, ":", "q")?.as_deref() {
                None | Some("") => (),
                Some("q" | "q!" | "wq" | "x") => return Ok(Leave::Quit),
                Some(other) => note = Some((format!("unknown command :{}, here only :q", other), true)),
            },
            Act::Help => help = true,
            _ => (),
        }
    }
}

/// the last tab: every open item of `root` as one tree, details below;
/// h goes back, q quits
fn last_tab(ui: &mut Ui, config: &Config, root: &Path, user: &str, store: &str) -> Result<Leave, Box<dyn Error>> {
    ui.run.step = ui.run.names.len() - 1;
    let cake = Cake { root, config };
    let leave = loop {
        let (_, l) = list::run(ui, &cake, root, Module::All, user, store, 0)?;
        match l {
            Leave::Prev | Leave::Quit => break l,
            Leave::Empty => {
                let text = format!("Nothing open in this store; {}.", ui.run.summary);
                break still(ui, "end of the form", vec![Line::from(text)], (&cake, store))?;
            }
            _ => (),
        }
    };
    Ok(leave)
}

/// dump: one new item per line into the inbox of `root`; `hint` (dim)
/// above the added ones, e.g. what waits for agents
fn dump(ui: &mut Ui, here: &Cake, store: &str, hint: &[String]) -> Result<usize, Box<dyn Error>> {
    let before = ui.run.dumped.len();
    let mut note = None;
    loop {
        // the same layout as the tree modules: added items as the tree,
        // the box below takes the text
        let mut tree = vec![Line::from(Span::styled(format!("{} · {}", Module::Dump.title(), store), bold().fg(step_color(ui.run.step))))];
        tree.extend(hint.iter().map(|h| Line::from(Span::styled(h.clone(), dim()))));
        for (_, a) in &ui.run.dumped {
            tree.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!("{} ", style::g().check), Style::default().fg(theme::t().ok)),
                Span::raw(a.clone()),
            ]));
        }
        let focus = tree.len() - 1;
        let mut screen = Screen {
            tree,
            tree_focus: Some(focus),
            card_title: "into the inbox".into(),
            card: vec![Line::from(Span::styled("one idea per line", dim()))],
            keys: keys(&[("<cr>", "add"), ("<esc>", "next")]),
            note: note.take(),
            ..Default::default()
        };
        match ui.input(&mut screen, "idea:", "")? {
            Some(text) if !text.is_empty() => match ui.save(&mut screen, || here.add(&text, None))? {
                Ok(id) => ui.run.dumped.push((id, text)),
                Err(e) => note = Some((e.to_string(), true)),
            },
            _ => return Ok(ui.run.dumped.len() - before),
        }
    }
}

pub struct Options {
    /// modules in order
    pub modules: Vec<String>,
    /// all known stores, not only `root`
    pub all: bool,
    /// widest column, 0 none
    pub width: u16,
    /// config `keys`: action -> keys in vim notation
    pub keys: std::collections::BTreeMap<String, String>,
    /// parents shown above an item
    pub tree_depth: usize,
    /// who a task from the inbox module gets: me, ai, a name, - nobody
    pub sort_who: String,
    /// own commands that start agents (aliases triage, work), for the hint
    /// when nothing waits
    pub agent_commands: Vec<String>,
    /// the ALL tree after the last module (the configured run); modules
    /// named on the command line end with the last one
    pub last_tab: bool,
    /// the row the tree starts on (`cake form all --at <id>`)
    pub at: Option<String>,
}

/// one module in every store of the run, `here` first: (items decided,
/// how it left); dump goes to `here`
fn run_module(ui: &mut Ui, m: Module, here: &Cake, user: &str, stores: &[(String, PathBuf)], since: &[i64], hint: &[String]) -> Result<(usize, Leave), Box<dyn Error>> {
    if m == Module::Dump {
        return Ok((dump(ui, here, &stores[0].0, hint)?, Leave::Done));
    }
    let (mut count, mut leave) = (0, Leave::Empty);
    for ((name, sroot), since) in stores.iter().zip(since) {
        let (c, l) = list::run(ui, &Cake { root: sroot, config: here.config }, sroot, m, user, name, *since)?;
        count += c;
        leave = leave.merge(l);
        if l.moved() {
            break;
        }
    }
    Ok((count, leave))
}

/// runs the modules on `root` (with `all`: every known store); dump goes
/// to `root`
pub fn run(root: &Path, config: &Config, user: &str, o: Options) -> Result<(), Box<dyn Error>> {
    let mut modules: Vec<Module> = vec![];
    for m in &o.modules {
        let known = || Module::KNOWN.iter().map(|m| m.name()).collect::<Vec<_>>().join(", ");
        modules.push(Module::parse(m).ok_or_else(|| error::invalid(format!("unknown form module '{}', use {}", m, known())))?);
    }
    let stores = crate::stores::here_first(root, o.all);
    let since: Vec<i64> = stores.iter().map(|(_, r)| last_run(r)).collect();
    // count first: per module for the header, all for the progress bar
    let mut per_module = vec![0usize; modules.len()];
    for ((_, root), since) in stores.iter().zip(&since) {
        // each store read once for all modules
        let snap = Cake { root, config }.read()?;
        for (n, m) in modules.iter().enumerate() {
            if m.tree() {
                per_module[n] += list::count(&snap, *m, user, *since);
            }
        }
    }
    // a module for a state no store uses, unless something is in it
    let flows: Vec<_> = stores.iter().map(|(_, r)| crate::config::Config::store(r).map(|c| c.flow)).collect::<Result<_, _>>()?;
    let state = |m: &Module| match m {
        Module::Inbox => Some("inbox"),
        Module::Review => Some("review"),
        _ => None,
    };
    let keep: Vec<bool> = modules.iter().zip(&per_module).map(|(m, n)| *n > 0 || state(m).is_none_or(|s| flows.iter().any(|f| f.uses(s)))).collect();
    let mut kept = keep.iter();
    modules.retain(|_| kept.next() == Some(&true));
    let mut kept = keep.iter();
    per_module.retain(|_| kept.next() == Some(&true));
    // the progress counts what needs a decision; news is only read
    let total = modules.iter().zip(&per_module).filter(|(m, _)| **m != Module::News).map(|(_, c)| c).sum();
    let waiting: usize = per_module.iter().sum();
    // nothing to decide: the form opens anyway, at dump, with a hint on
    // what waits for agents; the modules and the last tab stay reachable
    let mut hint = vec![];
    let only_tree = modules.iter().all(|m| *m == Module::All);
    if waiting == 0 && !only_tree && !modules.contains(&Module::Dump) {
        let mut others = 0;
        for (_, r) in &stores {
            let store = crate::store::Store::new_except(r, &[])?;
            let sc = crate::config::Config::store(r)?;
            others += store.get().iter().filter(|(id, i)| store.is_ready_for(id, user, user, &sc) && i.assignee().is_some_and(|a| a != user)).count();
        }
        hint.push("Nothing waits for you.".to_string());
        if others > 0 {
            let mut how = vec!["ask an agent".to_string()];
            let cmds: Vec<String> = o.agent_commands.iter().map(|c| format!("`cake {}`", c)).collect();
            if !cmds.is_empty() {
                how.push(format!("run {}", cmds.join(" / ")));
            }
            hint.push(format!("{} task(s) ready for agents: {}.", others, how.join(", or ")));
        }
        modules.insert(0, Module::Dump);
        per_module.insert(0, 0);
    }
    let mut ui = Ui::new(&o)?;
    ui.run.names = modules.iter().copied().filter(|m| *m != Module::All).chain((o.last_tab || only_tree).then_some(Module::All)).collect();
    (ui.run.counts, ui.run.total, ui.run.done) = (per_module, total, vec![false; modules.len() + 1]);
    let mut counts = vec![0usize; modules.len()];
    let result = (|| -> Result<(), Box<dyn Error>> {
        // h/l move between modules; empty modules are passed in the
        // direction of travel
        // `cake form all`: straight to the tree
        if only_tree {
            ui.run.summary = String::new();
            ui.run.total = 0;
            ui.run.at = o.at.clone();
            last_tab(&mut ui, config, root, user, &stores[0].0)?;
            return Ok(());
        }
        let (mut n, mut back, mut walked) = (0usize, false, false);
        while n < modules.len() {
            let m = modules[n];
            ui.run.step = n;
            let (c, leave) = run_module(&mut ui, m, &Cake { root, config }, user, &stores, &since, &hint)?;
            counts[n] += c;
            // an empty module is passed when the flow gets there by itself,
            // but shows when the user walks there with h/l
            let leave = if leave == Leave::Empty && walked {
                still(&mut ui, &format!("{} · nothing here", m.name()), vec![Line::from(Span::styled("Nothing waits here right now.", dim()))], (&Cake { root, config }, &stores[0].0))?
            } else {
                leave
            };
            let mut step = next_step(n, modules.len(), leave, back, o.last_tab);
            if step == Step::LastTab {
                let decided = summary(&modules, &counts);
                ui.run.summary = if decided.is_empty() { "nothing decided".to_string() } else { format!("decided: {}", decided.join(", ")) };
                match last_tab(&mut ui, config, root, user, &stores[0].0)? {
                    // the last module again
                    l if !l.moved() || l == Leave::Next => continue,
                    l => {
                        walked = l == Leave::Prev;
                        step = next_step(n, modules.len(), l, back, o.last_tab);
                    }
                }
            } else {
                walked = matches!(leave, Leave::Prev | Leave::Next);
            }
            match step {
                Step::Go { n: to, back: b } => (n, back) = (to, b),
                Step::End | Step::LastTab => return Ok(()),
            }
        }
        Ok(())
    })();
    let summary = summary(&modules, &counts);
    let summary = if summary.is_empty() { "nothing waiting".to_string() } else { summary.join(", ") };
    ratatui::restore();
    // time with the form open goes to the session log of this store
    for (start, end) in crate::log::stretches(&ui.keys.active, None) {
        let _ = crate::actions::log_form_time(config, root, start, end);
    }
    for (_, r) in &stores {
        if let Some(f) = last_run_file(r) {
            let _ = std::fs::write(f, crate::util::timestamp().to_string());
        }
    }
    result?;
    println!("{}", summary);
    Ok(())
}

/// writes every screen as text into $CAKE_SCREENS:
/// CAKE_SCREENS=dir CAKE_STYLE=ascii cargo test --lib dump_screens -- --ignored
#[cfg(test)]
mod screens {
    use super::*;

    pub(in crate::form) fn dump(name: &str, width: u16, screen: &Screen, step: usize) {
        let Ok(dir) = std::env::var("CAKE_SCREENS") else { return };
        let names = Module::DEFAULT;
        let col = column_width(width, 100);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 26)).unwrap();
        term.draw(|f| paint(f, &header(&names, &[1, 4, 1, 1, 2, 0], &[], step, 3, 9, col.saturating_sub(4)), screen, step, 100)).unwrap();
        let buf = term.backend().buffer().clone();
        let mut lines: Vec<String> = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string())
            .collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let style = std::env::var("CAKE_STYLE").unwrap_or("unicode".into());
        std::fs::write(format!("{}/{}-{}-{}.txt", dir, name, width, style), lines.join("\n")).unwrap();
    }

    #[test]
    #[ignore]
    fn dump_screens() {
        style::init(&std::env::var("CAKE_STYLE").unwrap_or("unicode".into()));
        let keymap = Keymap::new(&Default::default()).unwrap();
        for width in [60u16, 100] {
            // help overlay
            let screen = Screen { help: keymap.help(), ..Default::default() };
            dump("help", width, &screen, 2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_merge_into_how_a_module_left() {
        assert!(Leave::Empty.merge(Leave::Done) == Leave::Done);
        assert!(Leave::Done.merge(Leave::Empty) == Leave::Done, "done in one store is done");
        assert!(Leave::Empty.merge(Leave::Empty) == Leave::Empty);
        assert!(Leave::Done.merge(Leave::Prev) == Leave::Prev && Leave::Prev.moved());
    }

    #[test]
    fn steps_follow_the_direction_of_travel() {
        let go = |n, back| Step::Go { n, back };
        assert_eq!(next_step(1, 4, Leave::Done, false, true), go(2, false));
        assert_eq!(next_step(1, 4, Leave::Prev, false, true), go(0, true));
        assert_eq!(next_step(2, 4, Leave::Empty, true, true), go(1, true), "an empty module is passed backwards");
        assert_eq!(next_step(0, 4, Leave::Empty, true, true), go(1, false), "at the first one: forward again");
        assert_eq!(next_step(0, 4, Leave::Prev, false, true), go(0, true));
        assert_eq!(next_step(3, 4, Leave::Next, false, true), Step::LastTab);
        assert_eq!(next_step(3, 4, Leave::Empty, false, true), Step::LastTab);
        assert_eq!(next_step(3, 4, Leave::Done, false, false), Step::End, "named modules end with the last one");
        assert_eq!(next_step(3, 4, Leave::Empty, false, false), Step::LastTab);
        assert_eq!(next_step(1, 4, Leave::Quit, false, true), Step::End);
    }

    #[test]
    fn the_summary_names_modules_with_decisions() {
        assert_eq!(summary(&[Module::Inbox, Module::Answer, Module::Mine], &[2, 0, 1]), ["inbox 2", "mine 1"]);
    }
}
