mod actions;
mod agent;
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
mod out;
mod resolve;
mod selector;
mod session;
mod stats;
mod store;
mod stores;
mod style;
#[cfg(test)]
mod test_support;
mod theme;
mod tui;
mod util;
mod view;

use crate::store::Store;
use clap::CommandFactory;
use cli::{Cli, Commands, LogAction};
use config::Config;
use session::StoreSession;
use item::Status;
use std::error::Error;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

pub use out::print_error;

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
pub(crate) fn commit_message(args: &[String], agent: Option<String>) -> String {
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
    // git calls this during `cake sync`, which holds the lock
    if args.get(1).is_some_and(|a| a == git::merge::DRIVER) {
        // above 128 git stops the merge instead of reporting a conflict
        // in a file without markers
        std::process::exit(match git::merge::driver(&args[2..]) {
            Ok(clean) => i32::from(!clean),
            Err(e) => {
                eprintln!("{}", e);
                129
            }
        });
    }
    let pre = alias::Pre::parse(&args);
    let config = bootstrap(&args, &pre)?;
    let policy = agent::Policy::new(&config);
    let (root, how) = pre.root()?;
    let cli = parse(&args, &pre, &config, &policy, &root)?;
    let ctx = Ctx { root: open_root(root, &how)?, config: &config, policy: &policy, args: &args, global: cli.global, store_flag: cli.store.is_some() };
    if route_interactive(&cli, &ctx)? {
        return Ok(());
    }
    let mut inputs = read_inputs(&cli, &ctx)?;
    let mut command = cli.command;
    let (report, store) = loop {
        break match &mut command {
            // before loading: conflicted items may not parse
            Some(Commands::Sync { publish, cont, abort }) => {
                (commands::sync(&config, &ctx.root, publish, *cont, *abort)?, None)
            }
            command => {
                let mut session = StoreSession::open(&config, &ctx.root, command.as_ref().is_some_and(|c| c.writes()))?;
                resolve_ids(&mut session.store, command.as_mut())?;
                let report = match dispatch(&ctx, &mut session.store, command.as_ref(), inputs.clone()) {
                    Ok(report) => report,
                    // a refused editor save: edit again or discard; a
                    // conflict is not offered, the text would overwrite
                    // the other change
                    Err(e) => match (&inputs.edited, &inputs.editing) {
                        (Some(edited), Some(id)) if !error::is_conflict(e.as_ref()) => {
                            drop(session);
                            inputs.edited = Some(commands::edit_again(&config, id, edited, e.as_ref())?);
                            continue;
                        }
                        _ => return Err(e),
                    },
                };
                (report, Some(session.finish(&ctx.commit_message())?))
            }
        };
    };
    if out::json() {
        out::report(report, store.as_ref());
    }
    Ok(())
}

/// what every step needs: the store root, config and command line
struct Ctx<'a> {
    root: PathBuf,
    config: &'a Config,
    policy: &'a agent::Policy,
    args: &'a [String],
    /// -g
    global: bool,
    /// --store given (or CAKE_STORE)
    store_flag: bool,
}

impl Ctx<'_> {
    /// the commit subject of this call
    fn commit_message(&self) -> String {
        commit_message(&self.args[1..], self.config.agent())
    }
}

/// editor and stdin contents, read before the lock
#[derive(Default, Clone)]
struct Inputs {
    message: Option<String>,
    comment: Option<String>,
    /// (before, after) from the editor
    edited: Option<(String, String)>,
    /// the item open in the editor
    editing: Option<String>,
}

/// output flags before parsing (errors and debug lines come first), the
/// config and what is set up from it
fn bootstrap(args: &[String], pre: &alias::Pre) -> Result<Config, Box<dyn Error>> {
    out::set_json(pre.json);
    out::set_debug(pre.debug);
    out::debug(&format!("args: {:?}", args));
    let config = Config::new()?;
    out::debug(&format!("config: {}", util::config_file()?.display()));
    style::init(&config.style);
    theme::init()?;
    stats::init(config.stats.clone());
    store::init_weights(config.score.clone());
    Ok(config)
}

/// aliases of `root` (a `!` alias runs and exits here), then clap
fn parse(args: &[String], pre: &alias::Pre, config: &Config, policy: &agent::Policy, root: &Path) -> Result<Cli, Box<dyn Error>> {
    let mut aliases = config.aliases(root)?;
    if policy.builtin_only() {
        alias::without_builtins(&mut aliases);
    }
    if let Some((line, rest)) = alias::shell(args, pre, &aliases) {
        alias::run_shell(&line, &rest)?;
    }
    cli::parse(args, pre, &aliases)
}

/// the store of this call, moved to the current layout and listed in
/// stores.json
fn open_root(root: PathBuf, how: &str) -> Result<PathBuf, Box<dyn Error>> {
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
/// without the lock, the form takes it per change.
/// true when one of them ran
fn route_interactive(cli: &Cli, ctx: &Ctx) -> Result<bool, Box<dyn Error>> {
    let (root, config) = (&ctx.root, ctx.config);
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal() && !out::json();
    match &cli.command {
        None if interactive => dash::run(root, config)?,
        Some(Commands::Form { modules, at }) => {
            if !interactive {
                return Err(error::invalid("the form needs a terminal and no --json."));
            }
            // named modules end with the last one; the configured run ends
            // in the ALL tree
            let (modules, last_tab) = if modules.is_empty() { (config.form.clone(), true) } else { (modules.clone(), false) };
            let options = form::Options { modules, all: cli.global, width: config.form_width, keys: config.keys.clone(), tree_depth: config.tree_depth, sort_who: config.sort_who.clone(), agent_commands: config.agent_commands.clone(), last_tab, at: at.clone() };
            form::run(root, config, &config.user(root), options)?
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
                inputs.message = Some(util::input_from_external_editor(&ctx.config.editor, "editable.md", None)?);
            }
        }
        Some(c @ Commands::Edit { ids, message: m, comment: k, .. }) => {
            if ids.len() == 1 && c.edit_options().is_some_and(|o| o.is_empty()) {
                let (id, edited) = commands::edit_in_editor(ctx.config, &ctx.root, &ids[0])?;
                inputs.edited = Some(edited);
                inputs.editing = Some(id);
            } else {
                // stdin may come from another cake command that needs the lock
                inputs.message = read_message(m)?;
                inputs.comment = read_message(k)?;
            }
        }
        Some(Commands::Set { message: m, .. } | Commands::Archive { message: m, .. }) => inputs.message = read_message(m)?,
        _ => (),
    }
    Ok(inputs)
}

/// the command's id prefixes resolved; the archive loaded when an archived
/// id is named or asked for
fn resolve_ids(store: &mut Store, command: Option<&mut Commands>) -> Result<(), Box<dyn Error>> {
    if let Some(command) = command {
        command.resolve_ids(store)?;
        if store.archive_hit() || matches!(command, Commands::List { archive: true, .. } | Commands::Stats { .. } | Commands::Status {}) {
            store.include_archive();
        }
    }
    Ok(())
}

/// runs the command
fn dispatch(ctx: &Ctx, store: &mut Store, command: Option<&Commands>, inputs: Inputs) -> Result<commands::Report, Box<dyn Error>> {
    let (root, config) = (&ctx.root, ctx.config);
    let Inputs { message, comment, edited, .. } = inputs;
    let selector = |s: &cli::SelectorArgs| s.to_selector(root, config);
    Ok(match command {
        Some(Commands::Add { ids, children, parents, tags, task, note, assignee, owner, due, deadline, prio, est, blocked_by, .. }) => {
            let options = commands::AddOptions {
                id: ids.clone(),
                parent: parents.clone(),
                global: ctx.global,
                children: util::split_list(children.as_deref().unwrap_or_default()),
                // a/b selects either tag, it is no tag
                tags: util::split_marked(tags.as_deref().unwrap_or_default()).0.into_iter().filter(|t| !t.contains('/')).collect(),
                task: *task,
                note: *note,
                assignee: assignee.clone(),
                owner: owner.clone(),
                due: due.clone(),
                deadline: deadline.clone(),
                priority: *prio,
                estimate: est.clone(),
                blocked_by: util::split_list(blocked_by.as_deref().unwrap_or_default()),
            };
            commands::add(config, store, message, options)?
        }
        Some(c @ Commands::Edit { ids, .. }) => {
            let options = commands::EditOptions { edited, body: message, comment, ..c.edit_options().unwrap() };
            commands::edit(config, store, ids, options)?
        }
        Some(Commands::Remove { selector: s }) => commands::remove(config, store, selector(s)?)?,
        Some(Commands::Start { selector: s }) => {
            ctx.policy.check_start(store, &config.user(root))?;
            commands::start(config, store, selector(s)?)?
        }
        Some(Commands::Stop { selector: s }) => commands::stop(config, store, selector(s)?)?,
        Some(Commands::Mv { id, parent: Some(parent), .. }) => commands::mv(store, id, parent)?,
        Some(Commands::Mv { id, to_store: Some(target), .. }) => {
            let target = stores::resolve(&stores::load()?, target)?;
            commands::mv_to_store(config, store, id, &target, &ctx.commit_message())?
        }
        Some(Commands::Mv { .. }) => unreachable!("clap requires a parent or --to-store"),
        Some(Commands::Rename { id, new }) => commands::rename(store, id, new)?,
        Some(Commands::Archive { selector: s, message: _, back, .. }) if *back || !selector(s)?.is_empty() => commands::archive_items(config, store, selector(s)?, message, &[], *back)?,
        Some(Commands::Archive { older, dry_run, .. }) => commands::archive(store, older, *dry_run)?,
        Some(Commands::Set { to, selector: s, commit, .. }) => {
            let selector = selector(s)?;
            let commits = util::split_list(commit.as_deref().unwrap_or_default());
            let name = if to == "drop" { "dropped" } else { to.as_str() };
            match Status::parse(name).map_err(error::invalid)? {
                None => commands::to_note(store, selector, &commits)?,
                Some(Status::Task) => {
                    let report = commands::set_status(store, selector, Status::Task, message, &commits)?;
                    commands::default_owner(store, &report, &config.user(root));
                    report
                }
                Some(Status::Dropped) => commands::archive_items(config, store, selector, message, &commits, false)?,
                Some(Status::Review) => {
                    commands::review(config, store, selector, message, &commits)?
                }
                Some(Status::Done) => commands::done(config, store, selector, message, &commits)?,
                Some(st) => commands::set_status(store, selector, st, message, &commits)?,
            }
        }
        Some(Commands::List { selector: s, long, all, archive, wide }) => {
            let options = commands::ListOptions { long: *long, all: *all || *archive, wide: *wide, global: ctx.global };
            commands::list(config, store, selector(s)?, options, ctx.policy)?
        }
        Some(Commands::Status {}) => commands::status(config, store)?,
        Some(Commands::Stats { parent, period, all }) => commands::stats(config, store, period, *all, parent.as_deref())?,
        Some(Commands::Show { target, diff: None }) => commands::show(config, store, target)?,
        Some(Commands::Show { target, diff: Some(since) }) => commands::show_diff(config, store, target, since)?,
        Some(Commands::Init { parent }) => commands::init(config, ctx.global, ctx.store_flag.then_some(root.as_path()), parent.as_deref(), store)?,
        Some(Commands::Config { which }) => {
            commands::config(config, which.is_some().then_some(root.as_path()), &ctx.commit_message())?
        }
        Some(Commands::Sync { .. }) => unreachable!("handled before loading the store"),
        Some(Commands::Form { .. }) => unreachable!("handled before the lock"),
        Some(Commands::Log { action: LogAction::Add { start, end, who, kind, session, item } }) => {
            let span = commands::LogSpan { start, end, who: who.as_deref(), kind, session: session.clone(), item: item.clone() };
            commands::log_add(config, root, span)?
        }
        None => {
            if !out::json() {
                Cli::command().print_help()?;
            }
            commands::Report::None
        }
    })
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
