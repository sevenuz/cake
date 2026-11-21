//! aliases: found before clap parses, expanded in the command position

use crate::cli::Cli;
use crate::{error, out, util};
use clap::CommandFactory;
use std::collections::BTreeMap;
use std::env::current_dir;
use std::error::Error;
use std::path::{Path, PathBuf};

/// store root before parsing, from --store, -g, CAKE_STORE or the current dir
pub fn guess_root(args: &[String]) -> Result<PathBuf, Box<dyn Error>> {
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--store" => return Ok(util::store_dir(&it.next().map(PathBuf::from).unwrap_or_default())),
            "-g" | "--global" => return util::global_store(),
            _ if a.starts_with("--store=") => return Ok(util::store_dir(Path::new(&a[8..]))),
            _ if !a.starts_with('-') => break,
            _ => (),
        }
    }
    match std::env::var("CAKE_STORE") {
        Ok(s) if !s.is_empty() => Ok(util::store_dir(Path::new(&s))),
        _ => Ok(util::find_store_how(&current_dir()?)?.0),
    }
}

/// an alias starting with `!` is a shell command (like git): its line
/// and the remaining arguments, run with sh in the current directory
pub fn shell(args: &[String], aliases: &BTreeMap<String, String>) -> Option<(String, Vec<String>)> {
    let mut i = 1;
    while i < args.len() && args[i].starts_with('-') {
        i += if args[i] == "--store" { 2 } else { 1 };
    }
    let line = aliases.get(args.get(i)?)?.strip_prefix('!')?;
    out::debug(&format!("alias {} = !{} → sh -c '{} \"$@\"' {}", args[i], line, line.trim(), args[i + 1..].join(" ")));
    Some((line.trim().to_string(), args[i + 1..].to_vec()))
}

/// replaces an alias in the command position with its command line, once,
/// so an alias may override a built-in command: ls = "ls --status task"
pub fn expand(args: &[String], aliases: &BTreeMap<String, String>) -> Result<Vec<String>, Box<dyn Error>> {
    let mut i = 1;
    while i < args.len() && args[i].starts_with('-') {
        i += if args[i] == "--store" { 2 } else { 1 };
    }
    let Some(line) = args.get(i).and_then(|a| aliases.get(a)) else {
        return Ok(args.to_vec());
    };
    let words = shlex::split(line).ok_or_else(|| error::invalid(format!("alias {}: bad quoting", args[i])))?;
    let expanded = [&args[..i], &words[..], &args[i + 1..]].concat();
    out::debug(&format!("alias {} = {} → cake {}", args[i], line, expanded[1..].join(" ")));
    Ok(expanded)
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
            expand(&s(&["cake", "--json", "--store", "x", "review", "-p", "a"]), &aliases).unwrap(),
            s(&["cake", "--json", "--store", "x", "ls", "-t", "review", "-s", "two words", "-p", "a"])
        );
        assert_eq!(expand(&s(&["cake", "ls", "review"]), &aliases).unwrap(), s(&["cake", "ls", "review"]));
        let own_ls: BTreeMap<String, String> = [("ls".to_string(), "ls --status task".to_string())].into();
        assert_eq!(
            expand(&s(&["cake", "ls", "-t", "x"]), &own_ls).unwrap(),
            s(&["cake", "ls", "--status", "task", "-t", "x"]),
            "an alias may override a built-in, expanded once"
        );
    }

    #[test]
    fn bang_aliases_are_shell_commands_with_the_remaining_args() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let aliases: BTreeMap<String, String> =
            [("triage".to_string(), "!claude -p 'x'".to_string()), ("rev".to_string(), "ls".to_string())].into();
        assert_eq!(
            shell(&s(&["cake", "-g", "triage", "a", "b"]), &aliases),
            Some(("claude -p 'x'".to_string(), s(&["a", "b"])))
        );
        assert_eq!(shell(&s(&["cake", "rev"]), &aliases), None);
    }
}
