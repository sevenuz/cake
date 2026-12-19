//! the command line: clap types, id resolution and normalizing

use crate::config::Config;
use crate::selector::Selector;
use crate::item::Status;
use crate::store::Store;
use crate::{alias, commands, error, history, out, util};
use clap::{Args, CommandFactory, Parser, Subcommand};
use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

/// Tasks, time tracking and notes as markdown files, synced with git.
#[derive(Parser)]
#[command(version)]
pub struct Cli {
    /// store: a dir with a .cake or the .cake itself; default: nearest .cake,
    /// else a linked dir (stores.json), else the global store
    #[arg(long, global = true, value_name = "DIR", env = "CAKE_STORE")]
    pub store: Option<PathBuf>,

    /// use the global store, also inside a project
    #[arg(short, long, global = true, conflicts_with = "store")]
    pub global: bool,

    /// print debug output (stderr)
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub debug: u8,

    /// print one JSON document on stdout, errors too; never opens an editor
    #[arg(long, global = true)]
    pub json: bool,

    /// with --json: only these keys per item (id always), e.g. status,tags
    #[arg(long, global = true, value_name = "KEYS")]
    pub fields: Option<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Args)]
#[command(next_help_heading = "Selectors (combined with and)")]
pub struct SelectorArgs {
    /// item ids, space or comma separated
    #[arg(value_name = "IDS", num_args = 0..)]
    pub(crate) words: Vec<String>,

    /// `words` joined, set by `Commands::normalize`
    #[arg(skip)]
    pub(crate) ids: Option<String>,

    /// items with these children
    #[arg(short, long, value_name = "IDS")]
    pub(crate) children: Option<String>,

    /// items under these parents
    #[arg(short, long, value_name = "IDS")]
    pub(crate) parents: Option<String>,

    /// items with these tags, ~tag excludes, a/b either of them
    #[arg(short, long)]
    pub(crate) tags: Option<String>,

    /// the top level, every item from the top down to ID and the direct
    /// children of each (rules that apply to ID); no ID: the goal of a
    /// linked dir, else the top level. Lists only the matches, without their children.
    #[arg(long, value_name = "ID", num_args = 0..=1, default_missing_value = "")]
    pub(crate) along: Option<String>,

    /// items someone else changed after WHO last changed them (git history
    /// of the store): me, ai (any agent), a person or an agent
    #[arg(long, value_name = "WHO")]
    pub(crate) new_for: Option<String>,

    /// created more than this long ago, e.g. 2d, 1w3h
    #[arg(short, long, value_name = "DURATION")]
    pub(crate) before: Option<String>,

    /// created less than this long ago
    #[arg(short, long, value_name = "DURATION")]
    pub(crate) after: Option<String>,

    /// timer running
    #[arg(long)]
    pub(crate) started: bool,

    /// begun tasks whose timer does not run
    #[arg(long)]
    pub(crate) paused: bool,

    /// timer not running
    #[arg(long)]
    pub(crate) stopped: bool,

    /// also children (-r), parents (-rr) or both (-rrr)
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub(crate) recursive: u8,

    /// combine selectors with or
    #[arg(long)]
    pub(crate) or: bool,

    /// text in title or body, case-insensitive
    #[arg(short, long, value_name = "TEXT")]
    pub(crate) search: Option<String>,

    /// inbox|task|review|done|note, dropped with --archive
    #[arg(long)]
    pub(crate) status: Option<String>,

    /// open, no open blockers
    #[arg(long)]
    pub(crate) ready: bool,

    /// open, with open blockers
    #[arg(long)]
    pub(crate) blocked: bool,

    /// created by, e.g. a git user name or claude-code
    #[arg(long, value_name = "NAME")]
    pub(crate) by: Option<String>,

    /// items without children, e.g. ideas not worked out yet
    #[arg(long)]
    pub(crate) childless: bool,

    /// items you created (git user.name or CAKE_AUTHOR)
    #[arg(long, conflicts_with = "by")]
    pub(crate) mine: bool,

    /// assigned to any of these (comma separated; me = you)
    #[arg(long, value_name = "WHO")]
    pub(crate) assignee: Option<String>,

    /// a free field has this value (a list: contains it), repeatable
    #[arg(long = "where", value_name = "KEY=VALUE")]
    pub(crate) where_fields: Vec<String>,

    /// a free field is set, repeatable
    #[arg(long = "has", value_name = "KEY")]
    pub(crate) has_fields: Vec<String>,
}

/// replaces id prefixes in `opt` (comma separated) by full ids
fn resolve_opt(store: &Store, opt: &mut Option<String>) -> Result<(), Box<dyn Error>> {
    if let Some(v) = opt {
        *v = store.resolve_list(v)?;
    }
    Ok(())
}

impl SelectorArgs {
    /// resolves id prefixes
    pub fn resolve(&mut self, store: &Store) -> Result<(), Box<dyn Error>> {
        resolve_opt(store, &mut self.ids)?;
        resolve_opt(store, &mut self.children)?;
        resolve_opt(store, &mut self.along)?;
        resolve_opt(store, &mut self.parents)
    }

    /// the selector of these arguments; --mine and assignee `me` are you
    pub fn to_selector(&self, root: &Path, config: &Config) -> Result<Selector, Box<dyn Error>> {
        let user = config.user(root);
        let list = |v: &Option<String>| util::split_list(v.as_deref().unwrap_or_default());
        let (tags, exclude_tags) = util::split_marked(self.tags.as_deref().unwrap_or_default());
        // a/b: either tag
        let (any_tags, tags): (Vec<String>, Vec<String>) = tags.into_iter().partition(|t| t.contains('/'));
        let any_tags = any_tags.iter().map(|g| g.split('/').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()).collect();
        let only = match &self.new_for {
            Some(w) => Some(history::new_for(&history::changes(root, None)?, &history::Who::parse(config, root, w))),
            None => None,
        };
        Ok(Selector {
            ids: list(&self.ids),
            children: list(&self.children),
            parents: list(&self.parents),
            tags,
            any_tags,
            exclude_tags,
            along: self.along.clone(),
            only,
            before: util::parse_time(self.before.as_deref())?,
            after: util::parse_time(self.after.as_deref())?,
            started: self.started,
            stopped: self.stopped,
            paused: self.paused,
            rparents: self.recursive > 1,                       // -rr only parents, -rrr both
            rchildren: self.recursive == 1 || self.recursive > 2, // -r only children, -rrr both
            or: self.or,
            search: self.search.as_ref().map(|s| s.to_lowercase()),
            status: list(&self.status).iter().map(|s| Status::parse(s)).collect::<Result<_, _>>().map_err(error::invalid)?,
            ready: self.ready,
            blocked: self.blocked,
            by: if self.mine { Some(user.clone()) } else { self.by.clone() },
            assignee: list(&self.assignee).into_iter().map(|w| if w == "me" { user.clone() } else { w }).collect(),
            childless: self.childless,
            has: self.has_fields.clone(),
            where_: self.where_fields.iter().map(|kv| kv.split_once('=').map_or((kv.clone(), String::new()), |(k, v)| (k.trim().into(), v.trim().into()))).collect(),
        })
    }
}

#[derive(Subcommand)]
pub enum LogAction {
    /// one span of activity; split it yourself where timers start and stop
    Add {
        /// start: unix seconds or RFC 3339
        #[arg(long)]
        start: String,
        /// end: unix seconds or RFC 3339
        #[arg(long)]
        end: String,
        /// who was active, default: you
        #[arg(long)]
        who: Option<String>,
        /// what kind of activity, e.g. chat, agent, cake
        #[arg(long, default_value = "chat")]
        kind: String,
        /// an id grouping the spans of one session, e.g. a chat
        #[arg(long)]
        session: Option<String>,
        /// the item whose timer ran meanwhile
        #[arg(long)]
        item: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Commands {
    /// capture: a new item in the inbox (--task, --note to skip sorting);
    /// the editor opens without -m
    Add {
        /// custom id, e.g. merge-driver; default: a random one (kqejfn)
        ids: Option<String>,

        /// move these items under the new one
        #[arg(short, long, value_name = "IDS")]
        children: Option<String>,

        /// parent item
        #[arg(short, long, value_name = "ID")]
        parents: Option<String>,

        /// tags
        #[arg(short, long)]
        tags: Option<String>,

        /// content, - reads stdin; the first `# heading` is the title
        #[arg(short, long)]
        message: Option<String>,

        /// a task right away instead of the inbox (agents: subtasks)
        #[arg(long, visible_alias = "todo")]
        task: bool,

        /// a note right away (knowledge, docs, rules) instead of the inbox
        #[arg(long, conflicts_with = "task")]
        note: bool,

        /// who does it: me, ai, an agent or a person
        #[arg(long, value_name = "WHO")]
        assignee: Option<String>,

        /// who reviews it, default: the parent's owner, else you; -: open to
        /// everyone's agents
        #[arg(long, value_name = "WHO")]
        owner: Option<String>,

        /// soft target date: 2026-11-30, 30.11., today, tomorrow, fri, +3d, 2w
        #[arg(long, value_name = "DATE")]
        due: Option<String>,

        /// hard limit date, same forms as --due
        #[arg(long, value_name = "DATE")]
        deadline: Option<String>,

        /// priority: a number, higher first
        #[arg(long, value_name = "N")]
        prio: Option<u64>,

        /// expected work: 2h30m, 45m, 1d
        #[arg(long, value_name = "DURATION")]
        est: Option<String>,

        /// items that must be closed first
        #[arg(long, value_name = "IDS")]
        blocked_by: Option<String>,
    },
    /// change items: body, dates, priority, who, tags, blockers, parent,
    /// comments; without options one item opens in the editor
    Edit {
        /// item ids, space or comma separated
        #[arg(required = true, num_args = 1..)]
        ids: Vec<String>,

        /// replace the body, - reads stdin; frontmatter stays
        #[arg(short, long)]
        message: Option<String>,

        /// priority: a number, higher first; 0 clears
        #[arg(long, value_name = "N")]
        prio: Option<u64>,

        /// soft target date (2026-11-30, 30.11., fri, +3d, ...), - clears
        #[arg(long, value_name = "DATE")]
        due: Option<String>,

        /// hard limit date, - clears
        #[arg(long, value_name = "DATE")]
        deadline: Option<String>,

        /// add git commits of the work (comma separated), ~hash removes one
        #[arg(long, value_name = "HASHES")]
        commit: Option<String>,

        /// expected work (2h30m, 45m), - clears
        #[arg(long, value_name = "DURATION")]
        est: Option<String>,

        /// who does it (me, ai, a name), - clears
        #[arg(long, value_name = "WHO")]
        assignee: Option<String>,

        /// who reviews it, - clears
        #[arg(long, value_name = "WHO")]
        owner: Option<String>,

        /// labels: a,b adds, ~a removes
        #[arg(short, long, value_name = "TAGS")]
        tag: Option<String>,

        /// a free header field: KEY=VALUE (numbers and true/false stay typed), repeatable
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set_fields: Vec<String>,

        /// adds to a free field: numbers are summed, lists appended, repeatable
        #[arg(long = "add", value_name = "KEY=VALUE")]
        add_fields: Vec<String>,

        /// removes a free field, repeatable
        #[arg(long = "unset", value_name = "KEY")]
        unset_fields: Vec<String>,

        /// order: x,y must be closed first, ~x removes x
        #[arg(long, value_name = "IDS")]
        blocked_by: Option<String>,

        /// move under this item, - to the top level
        #[arg(short, long, value_name = "ID")]
        parent: Option<String>,

        /// append a comment, back to the assignee; - reads stdin
        #[arg(short, long, value_name = "TEXT")]
        comment: Option<String>,
    },
    /// show an item, or any markdown file
    Show {
        /// item id or file path
        target: String,
        /// the item's git diff since WHO last changed it (me, ai, a name;
        /// default: you) or since a date (2026-11-20, today)
        #[arg(long, value_name = "WHO|DATE", num_args = 0..=1, default_missing_value = "")]
        diff: Option<String>,
    },
    /// list items as a tree; done ones only with -A, --status or ids
    #[command(visible_alias("ls"))]
    List {
        #[command(flatten)]
        selector: SelectorArgs,

        /// also done items; with --ready: everyone's tasks
        #[arg(short = 'A', long)]
        all: bool,

        /// all fields and the body, also in json
        #[arg(short, long)]
        long: bool,

        /// also the archived items, where dropped ones are (implies -A)
        #[arg(long)]
        archive: bool,

        /// in a dir linked to a goal: the whole store, not only that goal
        #[arg(long)]
        wide: bool,
    },
    /// one line for prompts and tmux: your timers, others' timers, ready, today
    Status {},
    /// time (you, agents), the configured sums (config stats) and done items for a period,
    /// per store and top item, with -p per item in ID
    Stats {
        /// only ID and what is in it
        #[arg(short, long, value_name = "ID", conflicts_with = "all")]
        parent: Option<String>,
        /// day, 7d (rolling), week, month or year
        #[arg(long, default_value = "day")]
        period: String,
        /// every store from stores.json, not only this one
        #[arg(short, long)]
        all: bool,
    },
    /// start your timer; an inbox item or note becomes a task, one nobody owns yours
    Start {
        #[command(flatten)]
        selector: SelectorArgs,
    },
    /// stop the timer, default: your running items
    Stop {
        #[command(flatten)]
        selector: SelectorArgs,
    },
    /// set the status: inbox, note, task, review, done;
    /// -m appends (an answer, a reason, what changed); see `cake --help` for aliases
    Set {
        #[arg(value_name = "STATUS")]
        to: String,

        #[command(flatten)]
        selector: SelectorArgs,

        /// appended to the body, - reads stdin
        #[arg(short, long)]
        message: Option<String>,

        /// git commits of the work (comma separated), e.g. on review
        #[arg(long, value_name = "HASHES")]
        commit: Option<String>,
    },
    /// the form: config `form` modules, or only these:
    /// news inbox answer review mine dump all; -g: all stores
    Form {
        modules: Vec<String>,
        /// the tree starts on this item (with module all)
        #[arg(long, value_name = "ID")]
        at: Option<String>,
    },
    /// the session log: activity without a timer, e.g. from an agent harness adapter
    Log {
        #[command(subcommand)]
        action: LogAction,
    },
    /// move items with everything below to items/archive/, open ones are dropped
    /// (cake drop); without ids: done subtrees closed long ago. Views skip the
    /// archive, `ls --archive` and `show` find it
    Archive {
        #[command(flatten)]
        selector: SelectorArgs,
        /// appended to the body, e.g. why it is dropped; - reads stdin
        #[arg(short, long)]
        message: Option<String>,
        /// back from the archive, as they were
        #[arg(long)]
        back: bool,
        /// closed at least this long ago: 3m (months), 2w, 10d, 1y
        #[arg(long, default_value = "3m")]
        older: String,
        /// only list what would move
        #[arg(short = 'n', long)]
        dry_run: bool,
    },
    /// give an item a new id; children, blockers and [[links]] follow
    Rename {
        id: String,
        new: String,
    },
    /// move an item under a parent, or with its subtree to another store
    Mv {
        id: String,
        /// parent id, - detaches
        #[arg(required_unless_present = "to_store", conflicts_with = "to_store")]
        parent: Option<String>,
        /// store name from stores.json, `global`, or a path; top-level there
        #[arg(long, value_name = "STORE")]
        to_store: Option<String>,
    },
    /// remove items
    #[command(visible_alias("rm"))]
    Remove {
        #[command(flatten)]
        selector: SelectorArgs,
    },
    /// fetch, merge and push the store
    Sync {
        /// first push, sets the upstream; default remote from config
        #[arg(long, value_name = "REMOTE", num_args = 0..=1, default_missing_value = "", group = "mode")]
        publish: Option<String>,

        /// commit the resolved merge and push
        #[arg(long = "continue", group = "mode")]
        cont: bool,

        /// abort the merge
        #[arg(long, group = "mode")]
        abort: bool,
    },
    /// create the store .cake here (-g: the global one); in a git repo on its own branch,
    /// attached if it exists on the remote; with --store DIR link this dir to the store in
    /// DIR instead (listed in stores.json)
    Init {
        /// with --store: what is captured here goes under this item (a goal)
        #[arg(long)]
        parent: Option<String>,
    },
    /// open your config file in the editor
    Config {
        /// `store`: the store's config (.cake/config.hjson, committed)
        /// instead; written from a commented template when missing
        #[arg(value_parser = ["store"])]
        which: Option<String>,
    },
}

impl Commands {
    /// resolves id prefixes in all arguments that take ids
    pub fn resolve_ids(&mut self, store: &Store) -> Result<(), Box<dyn Error>> {
        let one = |id: &mut String| -> Result<(), Box<dyn Error>> {
            *id = store.resolve(id)?;
            Ok(())
        };
        // "a,~b": resolve the ids, keep the ~
        let marked = |list: &mut String| -> Result<(), Box<dyn Error>> {
            let (add, remove) = util::split_marked(list);
            let add = add.iter().map(|p| store.resolve(p));
            let remove = remove.iter().map(|p| Ok(format!("~{}", store.resolve(p)?)));
            *list = add.chain(remove).collect::<Result<Vec<String>, Box<dyn Error>>>()?.join(",");
            Ok(())
        };
        match self {
            Commands::Add { children, parents, blocked_by, .. } => {
                resolve_opt(store, children)?;
                if parents.as_deref() != Some("-") {
                    resolve_opt(store, parents)?;
                }
                resolve_opt(store, blocked_by)?;
            }
            Commands::Edit { ids, blocked_by, parent, .. } => {
                for id in ids.iter_mut() {
                    one(id)?;
                }
                if let Some(b) = blocked_by {
                    marked(b)?;
                }
                if let Some(p) = parent.as_mut().filter(|p| *p != "-") {
                    one(p)?;
                }
            }
            Commands::Show { target, .. }
                if store.resolve(target).is_ok_and(|t| store.get_item(&t).is_some() || store.is_archived(&t)) =>
            {
                one(target)?
            }
            Commands::Rename { id, .. } => one(id)?,
            Commands::Stats { parent: Some(p), .. } => {
                one(p)?;
                if store.get_item(p).is_none() && !store.is_archived(p) {
                    return Err(match crate::stats::Period::parse(p) {
                        Some(_) => error::invalid(format!("{} is no item id. For the period: --period {}", p, p)),
                        None => error::not_found(p),
                    });
                }
            }
            Commands::Mv { id, parent, .. } => {
                one(id)?;
                if let Some(p) = parent.as_mut().filter(|p| *p != "-") {
                    one(p)?;
                }
            }
            Commands::Remove { selector }
            | Commands::Start { selector }
            | Commands::Stop { selector }
            | Commands::Set { selector, .. }
            | Commands::Archive { selector, .. }
            | Commands::List { selector, .. } => selector.resolve(store)?,
            _ => (),
        }
        Ok(())
    }

    /// joins positional ids (space or comma separated)
    pub fn normalize(&mut self) {
        let join = |w: &[String]| (!w.is_empty()).then(|| w.join(","));
        match self {
            Commands::Edit { ids, .. } => {
                *ids = ids.iter().flat_map(|i| util::split_list(i)).collect();
            }
            Commands::Remove { selector }
            | Commands::Archive { selector, .. }
            | Commands::Start { selector }
            | Commands::Stop { selector }
            | Commands::Set { selector, .. }
            | Commands::List { selector, .. } => {
                let w = std::mem::take(&mut selector.words);
                selector.ids = join(&w);
            }
            _ => (),
        }
    }

    /// the changes `cake edit` asks for; -m and -c as given ("-": stdin)
    pub fn edit_options(&self) -> Option<commands::EditOptions> {
        let Commands::Edit { message, prio, due, deadline, commit, est, assignee, owner, tag, set_fields, add_fields, unset_fields, blocked_by, parent, comment, .. } = self else {
            return None;
        };
        Some(commands::EditOptions {
            edited: None,
            body: message.clone(),
            priority: *prio,
            due: due.clone(),
            deadline: deadline.clone(),
            estimate: est.clone(),
            assignee: assignee.clone(),
            owner: owner.clone(),
            tags: tag.clone(),
            set: set_fields.clone(),
            add: add_fields.clone(),
            unset: unset_fields.clone(),
            blocked_by: blocked_by.clone(),
            parent: parent.clone(),
            comment: comment.clone(),
            commits: util::split_list(commit.as_deref().unwrap_or_default()),
        })
    }

    /// true for commands that change items
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Commands::Add { .. }
                | Commands::Edit { .. }
                | Commands::Remove { .. }
                | Commands::Set { .. }
                | Commands::Start { .. }
                | Commands::Stop { .. }
                | Commands::Mv { .. }
                | Commands::Rename { .. }
                | Commands::Archive { dry_run: false, .. }
        )
    }
}

/// parses `args` with the aliases expanded, the aliases listed in the help;
/// a usage error with `--json` is a JSON error, else clap prints it and exits
pub fn parse(args: &[String], pre: &alias::Pre, aliases: &BTreeMap<String, String>) -> Result<Cli, Box<dyn Error>> {
    let alias_help: String = aliases.iter().map(|(k, v)| format!("  {:<8} {}\n", k, v)).collect();
    let parsed = Cli::command()
        .after_help(format!("Aliases (config, store .cake/config.hjson):\n{}", alias_help))
        .try_get_matches_from(alias::expand(args, pre, aliases)?)
        .and_then(|m| <Cli as clap::FromArgMatches>::from_arg_matches(&m));
    let mut cli = match parsed {
        Ok(cli) => cli,
        Err(e) if out::json() && e.use_stderr() => return Err(error::invalid(e.to_string().trim())),
        Err(e) => e.exit(),
    };
    out::set_json(cli.json);
    out::set_debug(cli.debug > 0);
    if let Some(f) = &cli.fields {
        out::set_fields(f);
    }
    if let Some(c) = cli.command.as_mut() {
        c.normalize();
    }
    Ok(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_args_parse_status_and_rewrite_me() {
        let selector = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
            Some(Commands::List { selector, .. }) => selector.to_selector(Path::new("."), &Config::default()),
            _ => panic!("expected ls"),
        };
        assert!(selector(&["cake", "ls", "--status", "closed"]).is_err());
        let s = selector(&["cake", "ls", "--status", "task,done", "--assignee", "me,ai", "-t", "a,~b,c/d", "-rrr"]).unwrap();
        assert_eq!(s.status.len(), 2);
        assert!(s.assignee[0] != "me" && s.assignee[1] == "ai", "{:?}", s.assignee);
        assert_eq!((s.tags, s.exclude_tags, s.any_tags), (vec!["a".to_string()], vec!["b".to_string()], vec![vec!["c".to_string(), "d".into()]]));
        assert!(s.rparents && s.rchildren);
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn global_flag_parses_and_conflicts_with_store() {
        assert!(Cli::try_parse_from(["cake", "-g", "init"]).unwrap().global);
        assert!(Cli::try_parse_from(["cake", "-g", "--store", "x", "ls"]).is_err());
    }

    #[test]
    fn sync_publish_takes_an_optional_remote_and_modes_conflict() {
        let publish = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
            Some(Commands::Sync { publish, .. }) => publish,
            _ => panic!("expected sync"),
        };
        assert_eq!(publish(&["cake", "sync"]), None);
        assert_eq!(publish(&["cake", "sync", "--publish"]).as_deref(), Some(""));
        assert_eq!(publish(&["cake", "sync", "--publish", "up"]).as_deref(), Some("up"));
        assert!(Cli::try_parse_from(["cake", "sync", "--continue", "--abort"]).is_err());
    }

    #[test]
    fn only_item_changing_commands_write() {
        let writes = |args: &[&str]| Cli::try_parse_from(args).unwrap().command.unwrap().writes();
        assert!(writes(&["cake", "add", "-m", "x"]));
        assert!(writes(&["cake", "start", "abc"]));
        assert!(!writes(&["cake", "ls"]));
        assert!(!writes(&["cake", "show", "x.md"]));
    }

    #[test]
    fn set_takes_the_status_first_and_ids_space_or_comma_separated() {
        let parse = |args: &[&str]| {
            let mut cli = Cli::try_parse_from(args).unwrap();
            cli.command.as_mut().unwrap().normalize();
            cli.command.unwrap()
        };
        match parse(&["cake", "set", "done", "a", "b,c", "-m", "x", "-t", "~z", "--or"]) {
            Commands::Set { to, selector, message, .. } => {
                assert_eq!(to, "done");
                assert_eq!(selector.ids.as_deref(), Some("a,b,c"));
                assert_eq!(selector.tags.as_deref(), Some("~z"));
                assert!(selector.or);
                assert_eq!(message.as_deref(), Some("x"));
            }
            _ => panic!("expected set"),
        }
        match parse(&["cake", "edit", "a", "b,c", "--tag", "x,~y", "--blocked-by", "q", "--comment", "hi"]) {
            Commands::Edit { ids, tag, blocked_by, comment, .. } => {
                assert_eq!(ids, vec!["a", "b", "c"]);
                assert_eq!((tag.as_deref(), blocked_by.as_deref(), comment.as_deref()), (Some("x,~y"), Some("q"), Some("hi")));
            }
            _ => panic!("expected edit"),
        }
    }
}
