//! Who changed which item when, from the store's git history: every change
//! through cake is a commit; an agent's commit ends with ` [<agent>]`.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::Path;

use crate::config::Config;
use crate::git;

/// whose changes count as "mine" for `--new-for` and `show --diff`
#[derive(Debug, Clone, PartialEq)]
pub enum Who {
    /// the human user: commits without an agent tag by one of their names
    /// (cake's user, the store's git user.name, GIT_AUTHOR_NAME)
    User(Vec<String>),
    /// any agent: commits with an agent tag
    Ai,
    /// one person (author) or agent (tag)
    Name(String),
}

impl Who {
    /// me = the user, ai = any agent, else a name (the user's own name too)
    pub fn parse(config: &Config, root: &Path, input: &str) -> Who {
        let user = Who::user(config, root);
        match input {
            "me" => user,
            "ai" => Who::Ai,
            n if matches!(&user, Who::User(names) if names.iter().any(|u| u == n)) => user,
            n => Who::Name(n.to_string()),
        }
    }

    fn user(config: &Config, root: &Path) -> Who {
        let mut names = vec![config.user(root)];
        names.extend(git::user_name(root));
        names.extend(std::env::var("GIT_AUTHOR_NAME").ok().filter(|n| !n.is_empty()));
        names.dedup();
        Who::User(names)
    }

    /// the caller: the agent running cake, else the user
    pub fn caller(config: &Config, root: &Path) -> Who {
        config.agent().map_or_else(|| Who::user(config, root), Who::Name)
    }

    fn made(&self, c: &Change) -> bool {
        match self {
            Who::User(names) => c.agent.is_none() && names.contains(&c.author),
            Who::Ai => c.agent.is_some(),
            Who::Name(n) => c.agent.as_ref() == Some(n) || (c.agent.is_none() && &c.author == n),
        }
    }
}

/// one commit touching items
#[derive(Debug)]
pub struct Change {
    pub hash: String,
    /// commit time, unix seconds
    pub time: i64,
    pub author: String,
    pub agent: Option<String>,
    /// paths relative to the store, e.g. items/agents/json-new-for.md
    pub files: Vec<String>,
}

/// the agent tag at the end of a commit subject: `cake … [claude-code]`
fn agent_tag(subject: &str) -> Option<String> {
    let s = subject.trim_end();
    let tag = s.strip_suffix(']')?.rsplit_once(" [")?.1;
    (!tag.is_empty() && !tag.contains(' ')).then(|| tag.to_string())
}

/// commits touching items (or the one file `path`, across moves), newest
/// first; each lists the paths as they were in that commit
pub fn changes(root: &Path, path: Option<&str>) -> Result<Vec<Change>, Box<dyn Error>> {
    let mut args = vec!["log", "--no-merges", "--format=%x1e%H%x1f%ct%x1f%an%x1f%s", "--name-only"];
    if path.is_some() {
        args.push("--follow");
    }
    args.extend(["--", path.unwrap_or("items")]);
    let out = git::output(root, &args)?;
    Ok(out
        .split('\x1e')
        .filter(|r| !r.trim().is_empty())
        .filter_map(|r| {
            let mut lines = r.lines();
            let mut head = lines.next()?.split('\x1f');
            let (hash, time, author) = (head.next()?, head.next()?, head.next()?);
            let subject = head.next().unwrap_or("");
            Some(Change {
                hash: hash.to_string(),
                time: time.parse().unwrap_or(0),
                author: author.to_string(),
                agent: agent_tag(subject),
                files: lines.map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            })
        })
        .collect())
}

/// the item id of a path under items/: its file name without .md
fn id_of(file: &str) -> Option<String> {
    let name = Path::new(file).file_name()?.to_str()?;
    name.strip_suffix(".md").map(String::from)
}

/// items someone other than `who` changed after `who`'s last change to them;
/// items `who` never changed are not new for them
pub fn new_for(changes: &[Change], who: &Who) -> HashSet<String> {
    // per id: Some(true) once decided new, Some(false) decided not new
    let mut seen_other: HashMap<String, bool> = HashMap::new();
    let mut decided: HashMap<String, bool> = HashMap::new();
    for c in changes {
        let mine = who.made(c);
        for id in c.files.iter().filter_map(|f| id_of(f)) {
            if decided.contains_key(&id) {
                continue;
            }
            if mine {
                let other = seen_other.get(&id).copied().unwrap_or(false);
                decided.insert(id, other);
            } else {
                seen_other.insert(id, true);
            }
        }
    }
    decided.into_iter().filter(|(_, new)| *new).map(|(id, _)| id).collect()
}

/// from where `show --diff` compares
pub enum Since {
    /// the last change by them
    Who(Who),
    /// the state at the start of this day (YYYY-MM-DD)
    Date(String),
}

/// git's empty tree: the base when there is no earlier state
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// the diff of one item file (`path` relative to the store) since `since`;
/// with no such earlier state, the whole file as added
pub fn diff(root: &Path, path: &str, since: &Since) -> Result<String, Box<dyn Error>> {
    let history = changes(root, Some(path))?;
    let base = match since {
        Since::Who(who) => history.iter().find(|c| who.made(c)),
        Since::Date(day) => {
            let start = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")?
                .and_hms_opt(0, 0, 0)
                .and_then(|t| t.and_local_timezone(chrono::Local).earliest())
                .map_or(0, |t| t.timestamp());
            history.iter().find(|c| c.time < start)
        }
    };
    match base {
        Some(c) => {
            let old = c.files.first().map_or(path, |f| f.as_str());
            git::output(root, &["diff", "-M", &c.hash, "--", old, path])
        }
        None => git::output(root, &["diff", EMPTY_TREE, "--", path]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(author: &str, agent: Option<&str>, files: &[&str]) -> Change {
        Change {
            hash: format!("{}{:?}", author, agent),
            time: 0,
            author: author.into(),
            agent: agent.map(String::from),
            files: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn agent_tags_come_from_the_end_of_the_subject() {
        assert_eq!(agent_tag("cake edit x -m hi [claude-code]"), Some("claude-code".into()));
        assert_eq!(agent_tag("cake add x -m [a b]"), None);
        assert_eq!(agent_tag("cake set done x"), None);
    }

    #[test]
    fn new_for_is_a_change_by_someone_else_after_mine() {
        // newest first
        let log = vec![
            change("jul", None, &["items/a.md"]),
            change("jul", Some("claude-code"), &["items/a.md", "items/p/b.md"]),
            change("jul", None, &["items/p/b.md", "items/c.md"]),
            change("jul", Some("claude-code"), &["items/c.md"]),
        ];
        let agent = Who::Name("claude-code".into());
        let mut ids: Vec<String> = new_for(&log, &agent).into_iter().collect();
        ids.sort();
        assert_eq!(ids, ["a", "c"]);
        assert_eq!(new_for(&log, &Who::Ai).len(), 2);
        let mut ids: Vec<String> = new_for(&log, &Who::User(vec!["jul".into()])).into_iter().collect();
        ids.sort();
        assert_eq!(ids, ["b"], "a: the user changed it last; c: no change since");
        assert!(new_for(&log, &Who::Name("ann".into())).is_empty(), "never changed: nothing new");
    }
}
