//! aliases: found before clap parses, expanded in the command position

use crate::cli::Cli;
use crate::{error, out, util};
use clap::CommandFactory;
use std::collections::BTreeMap;
use std::env::current_dir;
use std::error::Error;
use std::path::PathBuf;

/// the global flags, read before clap parses: output flags for errors and
/// debug lines that come first, the store for its aliases, and where the
/// command is
#[derive(Debug, Default, PartialEq)]
pub struct Pre {
    pub json: bool,
    pub debug: bool,
    pub store: Option<PathBuf>,
    pub global: bool,
    /// index of the command (or alias) in the arguments
    pub cmd: Option<usize>,
}

/// every flag of cake and its commands that takes a value as the next
/// argument (`--fields`, `-m`, `--message`, …)
fn value_flags() -> std::collections::HashSet<String> {
    fn walk(cmd: &clap::Command, out: &mut std::collections::HashSet<String>) {
        for arg in cmd.get_arguments().filter(|a| !a.is_positional() && a.get_action().takes_values()) {
            out.extend(arg.get_long().map(|l| format!("--{}", l)));
            out.extend(arg.get_short().map(|s| format!("-{}", s)));
        }
        for sub in cmd.get_subcommands() {
            walk(sub, out);
        }
    }
    let mut out = std::collections::HashSet::new();
    walk(&Cli::command(), &mut out);
    out
}

impl Pre {
    pub fn parse(args: &[String]) -> Pre {
        let mut pre = Pre { json: args.iter().any(|a| a == "--json"), ..Pre::default() };
        let takes_value = value_flags();
        let mut i = 1;
        while i < args.len() {
            let a = args[i].as_str();
            let after = pre.cmd.is_some();
            match a {
                // the rest are values (`cake add -- -g`)
                "--" => break,
                "--debug" if !after => pre.debug = true,
                "--global" => pre.global = true,
                "--store" => pre.store = args.get(i + 1).map(PathBuf::from),
                _ if a.starts_with("--store=") => pre.store = Some(PathBuf::from(&a["--store=".len()..])),
                "-g" if after => pre.global = true,
                // -d, -dd, -g, -gd
                _ if !after && a.len() > 1 && a.starts_with('-') && !a.starts_with("--") && a[1..].chars().all(|c| c == 'd' || c == 'g') => {
                    pre.debug |= a.contains('d');
                    pre.global |= a.contains('g');
                }
                _ if !after && !a.starts_with('-') => pre.cmd = Some(i),
                _ => (),
            }
            // skip the value of a flag, so `-m --store` is a message
            i += if a == "--store" || takes_value.contains(a) { 2 } else { 1 };
        }
        pre
    }

    /// the store: --store, CAKE_STORE, -g, else found from the current dir;
    /// and how it was found (for `-d`)
    pub fn root(&self) -> Result<(PathBuf, String), Box<dyn Error>> {
        if let Some(p) = &self.store {
            return Ok((util::store_dir(p), "from --store".into()));
        }
        match std::env::var("CAKE_STORE") {
            Ok(s) if !s.is_empty() => Ok((util::store_dir(s.as_ref()), "from CAKE_STORE".into())),
            _ if self.global => Ok((util::global_store()?, "global (-g)".into())),
            _ => util::find_store_how(&current_dir()?),
        }
    }
}

/// an alias starting with `!` is a shell command (like git): its line
/// and the remaining arguments, run with sh in the current directory
pub fn shell(args: &[String], pre: &Pre, aliases: &BTreeMap<String, String>) -> Option<(String, Vec<String>)> {
    let i = pre.cmd?;
    let line = aliases.get(&args[i])?.strip_prefix('!')?;
    out::debug(&format!("alias {} = !{} → sh -c '{} \"$@\"' {}", args[i], line, line.trim(), args[i + 1..].join(" ")));
    Some((line.trim().to_string(), args[i + 1..].to_vec()))
}

/// replaces an alias in the command position with its command line, once,
/// so an alias may override a built-in command: ls = "ls --status task"
pub fn expand(args: &[String], pre: &Pre, aliases: &BTreeMap<String, String>) -> Result<Vec<String>, Box<dyn Error>> {
    let Some((i, line)) = pre.cmd.and_then(|i| Some((i, aliases.get(&args[i])?))) else {
        return Ok(args.to_vec());
    };
    let words = shlex::split(line).ok_or_else(|| error::invalid(format!("alias {}: bad quoting", args[i])))?;
    let (words, rest) = fill(&args[i], words, args[i + 1..].to_vec())?;
    let expanded = [&args[..i], &words[..], &rest[..]].concat();
    out::debug(&format!("alias {} = {} → cake {}", args[i], line, expanded[1..].join(" ")));
    Ok(expanded)
}

/// puts the arguments where `$1`, `$2` stand in the words of alias `name`;
/// the others (and flags, wherever they are) are appended
fn fill(name: &str, words: Vec<String>, mut rest: Vec<String>) -> Result<(Vec<String>, Vec<String>), Box<dyn Error>> {
    let place = |w: &String| w.strip_prefix('$').and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0);
    let Some(n) = words.iter().filter_map(place).max() else { return Ok((words, rest)) };
    let mut values = vec![];
    while values.len() < n {
        let Some(at) = rest.iter().position(|a| !a.starts_with('-')) else {
            return Err(error::invalid(format!("{} needs {} argument{}: cake {}", name, n, if n == 1 { "" } else { "s" }, words.join(" "))));
        };
        values.push(rest.remove(at));
    }
    Ok((words.into_iter().map(|w| place(&w).map_or(w, |n| values[n - 1].clone())).collect(), rest))
}

/// drops aliases named like a built-in command, so agents and the form get
/// the documented commands
pub fn without_builtins(aliases: &mut BTreeMap<String, String>) {
    let builtin: Vec<String> = Cli::command()
        .get_subcommands()
        .flat_map(|c| std::iter::once(c.get_name().to_string()).chain(c.get_all_aliases().map(String::from)))
        .collect();
    aliases.retain(|k, _| !builtin.contains(k));
}

/// runs a `!` alias with sh, "$@" passing the remaining arguments on, and
/// exits with its code
pub fn run_shell(line: &str, rest: &[String]) -> Result<(), Box<dyn Error>> {
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{} \"$@\"", line))
        .arg("cake")
        .args(rest)
        .status()?;
    std::process::exit(status.code().unwrap_or(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_expand_in_command_position_with_extra_args() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let aliases: BTreeMap<String, String> =
            [("review".to_string(), "ls -t review -s 'two words'".to_string())].into();
        assert_eq!(
            expand_args(&s(&["cake", "--json", "--store", "x", "review", "-p", "a"]), &aliases),
            s(&["cake", "--json", "--store", "x", "ls", "-t", "review", "-s", "two words", "-p", "a"])
        );
        assert_eq!(expand_args(&s(&["cake", "ls", "review"]), &aliases), s(&["cake", "ls", "review"]));
        let own_ls: BTreeMap<String, String> = [("ls".to_string(), "ls --status task".to_string())].into();
        assert_eq!(
            expand_args(&s(&["cake", "ls", "-t", "x"]), &own_ls),
            s(&["cake", "ls", "--status", "task", "-t", "x"]),
            "an alias may override a built-in, expanded once"
        );
    }

    #[test]
    fn numbered_arguments_go_to_their_place() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let aliases: BTreeMap<String, String> = [("give".to_string(), "edit $1 --owner $2 --assignee $2".to_string())].into();
        assert_eq!(
            expand_args(&s(&["cake", "give", "--json", "a", "anna", "--prio", "2"]), &aliases),
            s(&["cake", "edit", "a", "--owner", "anna", "--assignee", "anna", "--json", "--prio", "2"])
        );
        let args = s(&["cake", "give", "a"]);
        assert!(expand(&args, &Pre::parse(&args), &aliases).unwrap_err().to_string().contains("give needs 2 arguments"));
    }

    fn expand_args(args: &[String], aliases: &BTreeMap<String, String>) -> Vec<String> {
        expand(args, &Pre::parse(args), aliases).unwrap()
    }

    #[test]
    fn values_of_global_options_are_no_command() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let aliases: BTreeMap<String, String> = [("ready".to_string(), "ls --ready".to_string())].into();
        assert_eq!(
            expand_args(&s(&["cake", "--fields", "status", "ready"]), &aliases),
            s(&["cake", "--fields", "status", "ls", "--ready"])
        );
        assert_eq!(
            expand_args(&s(&["cake", "--fields=status", "-d", "--store=x", "ready", "-t", "a"]), &aliases),
            s(&["cake", "--fields=status", "-d", "--store=x", "ls", "--ready", "-t", "a"])
        );
        let pre = Pre::parse(&s(&["cake", "-gd", "--fields", "ready", "--json", "x"]));
        assert_eq!(pre, Pre { json: true, debug: true, store: None, global: true, cmd: Some(5) });
        assert_eq!(Pre::parse(&s(&["cake", "--store", "dir", "ls"])).store, Some(PathBuf::from("dir")));
    }

    #[test]
    fn store_and_global_count_after_the_command_but_not_as_values() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let pre = Pre::parse(&s(&["cake", "init", "--store", "dir"]));
        assert_eq!((pre.store, pre.cmd), (Some(PathBuf::from("dir")), Some(1)));
        assert_eq!(Pre::parse(&s(&["cake", "ls", "--store=d"])).store, Some(PathBuf::from("d")));
        assert!(Pre::parse(&s(&["cake", "ls", "-g"])).global);
        let quoted = Pre::parse(&s(&["cake", "add", "-m", "--store", "-p", "-g"]));
        assert_eq!((quoted.store, quoted.global), (None, false), "values of -m and -p");
        assert_eq!(Pre::parse(&s(&["cake", "add", "--", "--store", "x"])).store, None, "after --");
        assert!(!Pre::parse(&s(&["cake", "ls", "-d"])).debug, "-d after the command is not cake's");
    }

    #[test]
    fn bang_aliases_are_shell_commands_with_the_remaining_args() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let aliases: BTreeMap<String, String> =
            [("triage".to_string(), "!claude -p 'x'".to_string()), ("rev".to_string(), "ls".to_string())].into();
        assert_eq!(
            shell(&s(&["cake", "-g", "triage", "a", "b"]), &Pre::parse(&s(&["cake", "-g", "triage", "a", "b"])), &aliases),
            Some(("claude -p 'x'".to_string(), s(&["a", "b"])))
        );
        assert_eq!(shell(&s(&["cake", "rev"]), &Pre::parse(&s(&["cake", "rev"])), &aliases), None);
    }
}
