mod alias;
mod cli;
mod commands;
mod config;
mod dash;
mod error;
mod fields;
mod form;
mod gantt;
mod git;
mod history;
mod insights;
mod item;
mod log;
mod markdown;
mod migrate;
mod out;
mod selector;
mod stats;
mod store;
mod stores;
mod style;
#[cfg(test)]
mod test_support;
mod theme;
mod util;
mod view;

use crate::store::Store;
use clap::CommandFactory;
use cli::{Cli, Commands, LogAction};
use config::Config;
use item::Status;
use selector::Selector;
use std::env::current_dir;
use std::error::Error;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use ratatui::crossterm::style::Stylize;

pub use out::print_error;

/// the default goal of the dir we run in, when it links to `root`; a goal
/// that is gone: the top level, with a warning
fn default_parent(root: &std::path::Path, store: &Store) -> Option<String> {
    let cwd = current_dir().ok()?;
    let (linked, parent) = stores::link_of(&stores::load().ok()?, &cwd)?;
    let same = |a: &std::path::Path| std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    if same(&linked) != same(root) {
        return None;
    }
    let parent = parent?;
    out::debug(&format!("scope: goal {} (this dir is linked to it in stores.json)", parent));
    if store.get_item(&parent).is_none() {
        eprintln!("the goal {} of this dir is gone: added at the top level (cake --store … init --parent <id> to fix)", parent);
        return None;
    }
    Some(parent)
}

/// -m value, "-" reads stdin; empty content is refused, e.g. from a pipe
/// whose writer died
fn read_message(message: &Option<String>) -> Result<Option<String>, Box<dyn Error>> {
    let text = match message.as_deref() {
        Some("-") => std::io::read_to_string(std::io::stdin())?,
        Some(m) => m.to_string(),
        None => return Ok(None),
    };
    if text.trim().is_empty() {
        return Err(error::invalid("Empty content, nothing written."));
    }
    Ok(Some(text))
}

/// one-line commit subject from the command line, at most 72 chars plus the agent tag
fn commit_message(args: &[String], agent: Option<String>) -> String {
    let line = format!("cake {}", args.join(" ").split_whitespace().collect::<Vec<_>>().join(" "));
    let mut message: String = line.chars().take(72).collect();
    if message.len() < line.len() {
        message.push('…');
    }
    if let Some(agent) = agent {
        message += &format!(" [{}]", agent);
    }
    message
}

/// one cake call: flags and config, parse, the store, then either the
/// dashboard or form, or one command under the store lock
pub fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let config = bootstrap(&args)?;
    let cli = parse(&args, &config)?;
    let ctx = Ctx { root: store_root(&cli, &args)?, config: &config, args: &args, global: cli.global, store_flag: cli.store.is_some() };
    if route_interactive(&cli, &ctx)? {
        return Ok(());
    }
    let inputs = read_inputs(&cli, &ctx)?;
    let mut command = cli.command;
    with_lock(&ctx.root, command.as_ref().is_some_and(Commands::locks_exclusive), || {
        // before loading: conflicted items may not parse
        if let Some(Commands::Sync { publish, cont, abort }) = &command {
            let report = commands::sync(&config, &ctx.root, publish, *cont, *abort)?;
            if out::json() {
                out::print_report(&Store::new_except(&ctx.root, &[])?, report);
            }
            return Ok(());
        }
        let mut store = load_store(&ctx, command.as_mut())?;
        if let Some(report) = dispatch(&ctx, &mut store, command.as_ref(), inputs)? {
            commit(&ctx, &mut store, command.as_ref(), &report)?;
            if out::json() {
                out::print_report(&store, report);
            }
        }
        Ok(())
    })
}

/// what every step needs: the store root, config and command line
struct Ctx<'a> {
    root: PathBuf,
    config: &'a Config,
    args: &'a [String],
    /// -g
    global: bool,
    /// --store given (or CAKE_STORE)
    store_flag: bool,
}

/// editor and stdin contents, read before the lock
#[derive(Default)]
struct Inputs {
    message: Option<String>,
    comment: Option<String>,
    /// (before, after) from the editor
    edited: Option<(String, String)>,
}

/// output flags before parsing (errors and debug lines come first), the
/// config and what is set up from it
fn bootstrap(args: &[String]) -> Result<Config, Box<dyn Error>> {
    out::set_json(args.iter().any(|a| a == "--json"));
    out::set_debug(args.iter().any(|a| a == "--debug" || (a.len() > 1 && a.starts_with('-') && a[1..].chars().all(|c| c == 'd'))));
    out::debug(&format!("args: {:?}", args));
    let config = Config::new()?;
    out::debug(&format!("config: {}", util::config_file()?.display()));
    style::init(&config.style);
    theme::init()?;
    stats::init(config.stats.clone());
    store::init_weights(config.score.clone());
    Ok(config)
}

/// aliases (a `!` alias runs and exits here), then clap
fn parse(args: &[String], config: &Config) -> Result<Cli, Box<dyn Error>> {
    let mut aliases = config.aliases(&alias::guess_root(args)?)?;
    // agents and the form get the documented built-ins
    if config.agent().is_some() || std::env::var_os(form::PLAIN_ENV).is_some() {
        alias::without_builtins(&mut aliases);
    }
    if let Some((line, rest)) = alias::shell(args, &aliases) {
        alias::run_shell(&line, &rest)?;
    }
    cli::parse(args, &aliases)
}

/// the store of this call: --store, CAKE_STORE, -g or found from the
/// current dir; moved to the current layout and listed in stores.json
fn store_root(cli: &Cli, args: &[String]) -> Result<PathBuf, Box<dyn Error>> {
    let from_env = std::env::var_os("CAKE_STORE").is_some_and(|s| !s.is_empty())
        && !args.iter().any(|a| a == "--store" || a.starts_with("--store="));
    let (root, how) = match &cli.store {
        Some(p) if from_env => (util::store_dir(p), "from CAKE_STORE".to_string()),
        Some(p) => (util::store_dir(p), "from --store".to_string()),
        None if cli.global => (util::global_store()?, "global (-g)".to_string()),
        None => util::find_store_how(&current_dir()?)?,
    };
    util::upgrade_layout(&root)?;
    out::debug(&format!("store: {} ({})", root.display(), how));
    let store_config = root.join("config.hjson");
    out::debug(&format!(
        "store config: {}{}",
        store_config.display(),
        if store_config.is_file() { "" } else { " (none, defaults)" }
    ));
    // stores join the list on first use, the global one stays `global`
    if root.join("items").is_dir() && root != util::global_store()? {
        let name = root.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
        stores::register(&root, name.as_deref().unwrap_or("store"), &[])?;
    }
    Ok(root)
}

/// bare cake in a terminal: the dashboard; `cake form`: the form. Both run
/// without the lock, the form runs every change as its own cake call.
/// true when one of them ran
fn route_interactive(cli: &Cli, ctx: &Ctx) -> Result<bool, Box<dyn Error>> {
    let (root, config) = (&ctx.root, ctx.config);
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal() && !out::json();
    match &cli.command {
        None if interactive => dash::run(root, &config.user(root))?,
        Some(Commands::Form { modules, at }) => {
            if !interactive {
                return Err(error::invalid("the form needs a terminal and no --json."));
            }
            // named modules end with the last one; the configured run ends
            // in the ALL tree
            let (modules, last_tab) = if modules.is_empty() { (config.form.clone(), true) } else { (modules.clone(), false) };
            let aliases = config.aliases(root)?;
            let agent_commands = ["triage", "work"].iter().filter(|c| aliases.contains_key(**c)).map(|c| c.to_string()).collect();
            let options = form::Options { modules, all: cli.global, width: config.form_width, keys: config.keys.clone(), tree_depth: config.tree_depth, sort_who: config.sort_who.clone(), agent_commands, last_tab, at: at.clone() };
            form::run(root, &config.user(root), options)?
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// editors and stdin are read before taking the lock, so other commands are
/// not blocked meanwhile and `cake show x --json | … | cake edit x -m -` works
fn read_inputs(cli: &Cli, ctx: &Ctx) -> Result<Inputs, Box<dyn Error>> {
    let mut inputs = Inputs::default();
    match &cli.command {
        Some(Commands::Add { message: m, .. }) => {
            inputs.message = read_message(m)?;
            if inputs.message.is_none() && std::io::stdin().is_terminal() && !out::json() {
                inputs.message = Some(util::input_from_external_editor(&ctx.config.editor, None)?);
            }
        }
        Some(Commands::Edit {
            ids,
            message: None,
            prio: None,
            due: None,
            deadline: None,
            commit: None,
            est: None,
            assignee: None,
            owner: None,
            tag: None,
            blocked_by: None,
            parent: None,
            comment: None,
            set_fields,
            add_fields,
            unset_fields,
        }) if ids.len() == 1 && set_fields.is_empty() && add_fields.is_empty() && unset_fields.is_empty() => {
            inputs.edited = Some(commands::edit_in_editor(ctx.config, &ctx.root, &ids[0])?)
        }
        // stdin may come from another cake command that needs the lock
        Some(Commands::Edit { message: m, comment: c, .. }) => {
            inputs.message = read_message(m)?;
            inputs.comment = read_message(c)?;
        }
        Some(Commands::Set { message: m, .. }) => inputs.message = read_message(m)?,
        _ => (),
    }
    Ok(inputs)
}

/// runs `f` holding the store lock: shared for reads, exclusive for writes
fn with_lock<T>(root: &Path, exclusive: bool, f: impl FnOnce() -> Result<T, Box<dyn Error>>) -> Result<T, Box<dyn Error>> {
    let mut lock = util::lock_file(root)?;
    let _guard = match lock.as_mut() {
        Some(l) => Some(util::lock(l, exclusive)?),
        None => None,
    };
    f()
}

/// the store's items, the command's id prefixes resolved; during an
/// unresolved merge reads skip conflicted items and writes are refused
fn load_store(ctx: &Ctx, command: Option<&mut Commands>) -> Result<Store, Box<dyn Error>> {
    let (root, config) = (&ctx.root, ctx.config);
    let mut conflicted = vec![];
    if !config.disable_git && git::is_store_repo(root) && git::merge_in_progress(root)? {
        conflicted = git::conflicted_files(root)?;
        let msg = format!(
            "store has an unresolved merge, conflicted: {}. Resolve, then `cake sync --continue` (or `--abort`).",
            conflicted.join(", ")
        );
        if command.as_ref().is_some_and(|c| c.writes()) {
            return Err(error::conflict(msg));
        }
        eprintln!("{}", msg.yellow());
    }
    let skip: Vec<PathBuf> = conflicted.iter().map(|f| root.join(f)).collect();
    let mut store = Store::new_except(root, &skip)?;
    if let Some(command) = command {
        command.resolve_ids(&store, &config.user(root))?;
        // an archived id named, or the archive asked for
        if store.archive_hit() || matches!(command, Commands::List { archive: true, .. }) {
            store.include_archive();
        }
    }
    Ok(store)
}

/// runs the command; None: it printed its own output, nothing to save
fn dispatch(ctx: &Ctx, store: &mut Store, command: Option<&Commands>, inputs: Inputs) -> Result<Option<commands::Report>, Box<dyn Error>> {
    let (root, config, args) = (&ctx.root, ctx.config, ctx.args);
    let Inputs { message, comment, edited } = inputs;
    let report = match command {
        Some(Commands::Add {
            ids,
            children,
            parents,
            tags,
            task,
            note,
            assignee,
            owner,
            due,
            deadline,
            prio,
            est,
            blocked_by,
            ..
        }) => {
            // -p - : the top level; no -p: the goal of the linked dir
            let parents = match parents.as_deref() {
                Some("-") => None,
                Some(_) => parents.clone(),
                None if ctx.global => None,
                None => default_parent(root, store),
            };
            let report = commands::add(
            config,
            store,
            Selector::new(
                ids, children, &parents, tags, &None, &None, &false, &false, &0, &false,
            )?,
            message,
            commands::AddOptions {
                status: if *task {
                    Some(Status::Task)
                } else if *note {
                    None
                } else {
                    Some(Status::Inbox)
                },
                assignee: assignee.as_deref().map(|w| config.who(root, w)).transpose()?.flatten(),
                owner: owner.as_deref().map(|w| config.who(root, w)).transpose()?.flatten(),
                user: config.user(root),
                due: due.to_owned(),
                deadline: deadline.to_owned(),
                priority: *prio,
                estimate: est.to_owned(),
                blocked_by: util::split_list(blocked_by.as_deref().unwrap_or_default()),
            },
        )?;
            if let (Some(p), commands::Report::Items(ids)) = (&parents, &report) {
                if !out::json() {
                    eprintln!("{} → {}", ids.join(", "), p);
                }
            }
            report
        }
        Some(Commands::Edit { ids, prio, due, deadline, est, assignee, owner, tag, blocked_by, parent, set_fields, add_fields, unset_fields, .. }) => {
            let defs = Config::store(root)?.fields;
            let pair = |kv: &String| -> Result<(String, serde_yaml_ng::Value), Box<dyn Error>> {
                let (k, v) = kv.split_once('=').ok_or_else(|| error::invalid(format!("'{}': use KEY=VALUE", kv)))?;
                let k = k.trim().to_string();
                let v = fields::typed(&defs, &k, v.trim()).map_err(error::invalid)?;
                Ok((k, v))
            };
            let sets = set_fields.iter().map(pair).collect::<Result<Vec<_>, _>>()?;
            let adds = add_fields.iter().map(pair).collect::<Result<Vec<_>, _>>()?;
            let fields = edited.is_some()
                || message.is_some()
                || est.is_some()
                || prio.is_some()
                || due.is_some()
                || deadline.is_some()
                || assignee.is_some()
                || owner.is_some();
            let assignee = assignee.as_deref().map(|w| config.who(root, w)).transpose()?;
            let owner = owner.as_deref().map(|w| config.who(root, w)).transpose()?;
            for id in ids {
                store.get_item(id).ok_or_else(|| error::not_found(id))?;
                if fields {
                    commands::edit(
                        config,
                        store,
                        id,
                        commands::EditOptions {
                            edited: edited.clone(),
                            body: message.clone(),
                            priority: *prio,
                            due: due.to_owned(),
                            deadline: deadline.to_owned(),
                            estimate: est.to_owned(),
                            assignee: assignee.clone(),
                            owner: owner.clone(),
                        },
                    )?;
                }
                {
                    let item = store.get_item_mut(id).unwrap();
                    for (k, v) in &sets {
                        item.set_field(k, v.clone()).map_err(error::invalid)?;
                    }
                    for (k, v) in &adds {
                        let list = fields::is_list(&defs, k, item.field(k));
                        item.add_field(k, v.clone(), list).map_err(error::invalid)?;
                    }
                    for k in unset_fields {
                        item.unset_field(k).map_err(error::invalid)?;
                    }
                }
                if let Some(t) = tag {
                    let (add, remove) = util::split_marked(t);
                    store.get_item_mut(id).unwrap().append_tags(add).remove_tags(remove);
                }
                if let Some(b) = blocked_by {
                    let (add, rm) = util::split_marked(b);
                    if !add.is_empty() {
                        store.block(id, &add)?;
                    }
                    if !rm.is_empty() {
                        store.unblock(id, &rm)?;
                    }
                }
                if let Some(p) = parent {
                    store.move_item(id, (p != "-").then_some(p.as_str()))?;
                }
                if let Some(c) = &comment {
                    commands::comment(store, id, &config.author(root), c)?;
                }
            }
            commands::Report::Items(ids.clone())
        }
        Some(Commands::Remove { selector }) => {
            commands::remove(store, selector.selector(&selector.ids, root, config)?)?
        }
        Some(Commands::Start { selector }) => {
            if config.agent().is_some() {
                if let Some(msg) = commands::reviews_full(store, &Config::store(root)?) {
                    return Err(error::coded("waiting_for_review", msg));
                }
            }
            commands::start(store, selector.selector(&selector.ids, root, config)?)?
        }
        Some(Commands::Stop { selector }) => {
            commands::stop(config, store, selector.selector(&selector.ids, root, config)?)?
        }
        Some(Commands::Mv { id, parent: Some(parent), .. }) => commands::mv(store, id, parent)?,
        Some(Commands::Mv { id, to_store: Some(target), .. }) => commands::mv_to_store(
            config,
            store,
            id,
            &stores::resolve(&stores::load()?, target)?,
            &commit_message(&args[1..], config.agent()),
        )?,
        Some(Commands::Mv { .. }) => unreachable!("clap requires a parent or --to-store"),
        Some(Commands::Rename { id, new }) => {
            let report = commands::rename(store, id, new)?;
            if let Err(e) = stores::rename_parent(root, id, new) {
                eprintln!("stores.json: links to {} keep the old id: {}", id, e);
            }
            report
        }
        Some(Commands::Archive { older, dry_run }) => commands::archive(store, older, *dry_run)?,
        Some(Commands::Set { to, selector, .. }) => {
            let selector = selector.selector(&selector.ids, root, config)?;
            let name = if to == "drop" { "dropped" } else { to.as_str() };
            match Status::parse(name).map_err(error::invalid)? {
                None => commands::to_note(store, selector)?,
                Some(Status::Task) => {
                    let report = commands::set_status(store, selector, Status::Task, message)?;
                    commands::default_owner(store, &report, &config.user(root));
                    report
                }
                Some(st) => commands::set_status(store, selector, st, message)?,
            }
        }
        Some(Commands::List { selector, long, all, archive, wide }) => {
            let all = &(*all || *archive);
            let mut selector = selector.selector(&selector.ids, root, config)?;
            if let Some(a) = selector.along.as_ref().filter(|a| !a.is_empty() && store.get_item(a).is_none()) {
                return Err(error::coded("not_found", format!("{} is no item id.", a)));
            }
            // a dir linked to a goal sees that goal's subtree
            let scope = if *wide || ctx.global || !selector.ids.is_empty() || !selector.parents.is_empty() || selector.along.is_some() {
                None
            } else {
                default_parent(root, store)
            };
            if selector.ready {
                // an agent sees its own tasks and those for any agent, and
                // none while the reviews are full
                if let Some(agent) = config.agent() {
                    if selector.assignee.is_empty() {
                        selector.assignee = vec![agent, "ai".into()];
                    }
                }
                if let Some(msg) = config.agent().and(commands::reviews_full(store, &Config::store(root)?)) {
                    say!("{}", msg);
                    out::print_report(store, commands::Report::Brief(vec![]));
                    return Ok(None);
                }
            } else if selector.along.is_none() && selector.only.is_none() {
                selector.rchildren = true;
            }
            commands::list(config, store, selector, *long, *all, scope.as_deref())?
        }
        Some(Commands::Status {}) => commands::status(config, store)?,
        Some(Commands::Stats { period, all }) => commands::stats(config, store, period, *all)?,
        Some(Commands::Show { target, diff: None }) => commands::show(config, store, target)?,
        Some(Commands::Show { target, diff: Some(since) }) => {
            if store.get_item(target).is_none() {
                return Err(error::coded("not_found", format!("{} is no item id.", target)));
            }
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let since = if since.is_empty() {
                history::Since::Who(history::Who::caller(config, root))
            } else if let Ok(day) = util::parse_date(since) {
                if day > today {
                    return Err(error::invalid(format!("--diff {}: {} lies in the future", since, day)));
                }
                history::Since::Date(day)
            } else {
                history::Since::Who(history::Who::parse(config, root, since))
            };
            let path = store.item_json(target).and_then(|j| j["path"].as_str().map(String::from)).unwrap_or_default();
            let rel = Path::new(&path).strip_prefix(root).map(|p| p.to_string_lossy().to_string()).unwrap_or(path);
            if !git::is_store_repo(root) {
                return Err(error::invalid("--diff needs the store's git history; this store has none."));
            }
            let diff = history::diff(root, &rel, &since)?;
            say!("{}", if diff.is_empty() { "no change since then" } else { diff.as_str() });
            let mut item = store.item_json(target).unwrap_or_default();
            if let Some(m) = item.as_object_mut() {
                m.insert("diff".into(), diff.into());
            }
            commands::Report::Value(serde_json::json!({ "items": [item] }))
        }
        Some(Commands::Init { parent }) => commands::init(config, ctx.global, ctx.store_flag.then_some(root.as_path()), parent.as_deref(), store)?,
        Some(Commands::Config { which: None }) => commands::config(config)?,
        Some(Commands::Config { which: Some(_) }) => {
            if out::json() {
                return Err(error::invalid("cake config opens an editor, it has no --json output."));
            }
            let file = root.join("config.hjson");
            if !file.is_file() {
                std::fs::write(&file, config::STORE_TEMPLATE)?;
            }
            commands::edit_file(config, &file)?;
            if !config.disable_git && git::is_store_repo(root) {
                git::commit(root, &[file], &commit_message(&args[1..], config.agent()))?;
            }
            commands::Report::None
        }
        Some(Commands::Sync { .. }) => unreachable!("handled before loading the store"),
        Some(Commands::Form { .. }) => unreachable!("handled before the lock"),
        Some(Commands::Migrate { apply, only }) => crate::migrate::run(store, &config.user(root), *apply, only.as_deref())?,
        Some(Commands::Log { action: LogAction::Add { start, end, who, kind, session, item } }) => {
            let at = |t: &str| t.parse::<i64>().or_else(|_| util::parse_timestamp(t)).map_err(|_| error::invalid(format!("'{}' is no time (unix seconds or RFC 3339)", t)));
            let (s, e) = (at(start)?, at(end)?);
            if e < s {
                return Err(error::invalid("--end is before --start"));
            }
            let mut l = log::Line::new(s, e, who.as_deref().unwrap_or(&config.user(root)), kind);
            l.session = session.clone();
            l.item = item.clone();
            log::append(root, &[l])?;
            commands::Report::None
        }
        None => {
            if !out::json() {
                Cli::command().print_help()?;
            }
            commands::Report::None
        }
    };

    Ok(Some(report))
}

/// --commit hashes, settle, the agent session, save and the git commit
fn commit(ctx: &Ctx, store: &mut Store, command: Option<&Commands>, report: &commands::Report) -> Result<(), Box<dyn Error>> {
    let (root, config, args) = (&ctx.root, ctx.config, ctx.args);
    // --commit on set and edit: the hashes go to every changed item
    let commit = match command {
        Some(Commands::Set { commit, .. }) | Some(Commands::Edit { commit, .. }) => commit.clone(),
        _ => None,
    };
    if let (Some(c), commands::Report::Items(ids) | commands::Report::Brief(ids)) = (commit, report) {
        let hashes = util::split_list(&c);
        for id in ids {
            if let Some(i) = store.get_item_mut(id) {
                i.add_commits(&hashes);
            }
        }
    }
    if command.is_some_and(Commands::writes) {
        store.settle();
    }
    if let Some(session) = config.session() {
        store.add_session(&session);
    }
    let mut changed = store.save()?;
    // the session log rides along with the next commit of items: a commit
    // per hook call (every answer) would flood the history
    let log_dir = root.join("log");
    if !changed.is_empty() && log_dir.is_dir() {
        changed.push(log_dir);
    }
    if !config.disable_git && git::is_store_repo(root) {
        let message = commit_message(&args[1..], config.agent());
        out::debug(&format!("git commit {:?}: {}", changed, message));
        git::commit(root, &changed, &message)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_message_is_one_short_line_with_agent_tag() {
        let args: Vec<String> = ["add", "-m", "# Title\n\nlong body"].iter().map(|s| s.to_string()).collect();
        assert_eq!(commit_message(&args, None), "cake add -m # Title long body");
        let long = vec!["x".repeat(100)];
        let m = commit_message(&long, Some("claude-code".into()));
        assert!(m.ends_with("… [claude-code]") && m.chars().count() == 72 + 1 + 14, "{}", m);
    }
}
