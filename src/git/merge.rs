//! `cake sync` merges item files itself: git calls back `cake merge-driver`
//! for each one both sides changed. Driver and attributes go on the command
//! line of that one merge, so no clone needs any setup.

use super::{conflicted_files, git, run};
use crate::item::merge::{merge, Merged};
use std::{error::Error, fs, path::Path, process::Output};

pub const DRIVER: &str = "merge-driver";
/// marks our lines in git's stderr
const NOTE: &str = "cake-note: ";

/// `git merge` of the upstream with the item driver
pub fn run_merge(dir: &Path) -> Result<Output, Box<dyn Error>> {
    let attributes = Path::new(&git(dir, &["rev-parse", "--absolute-git-dir"])?).join("cake-attributes");
    fs::write(&attributes, "items/**/*.md merge=cake\n")?;
    let exe = std::env::current_exe()?;
    // a shell command line in which git replaces %X
    let exe = exe.to_str().ok_or("the path of cake is not UTF-8")?.replace('\'', r"'\''").replace('%', "%%");
    run(
        dir,
        &[
            "-c",
            &format!("core.attributesFile={}", attributes.to_str().ok_or("the store path is not UTF-8")?),
            "-c",
            &format!("merge.cake.driver='{}' {} %O %A %B %P", exe, DRIVER),
            "merge",
            "-q",
            "--no-edit",
            "@{u}",
        ],
    )
}

/// what the driver reported in the output of `run_merge`
pub fn notes(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stderr).lines().filter_map(|l| l.strip_prefix(NOTE)).map(str::to_string).collect()
}

/// `cake merge-driver BASE OURS THEIRS PATH`, called by git in the store;
/// writes OURS, true without a conflict
pub fn driver(args: &[String]) -> Result<bool, Box<dyn Error>> {
    let [base, ours, theirs, path] = args else {
        return Err("merge-driver is called by git: BASE OURS THEIRS PATH".into());
    };
    let m = merge_item(Path::new("."), path, &fs::read_to_string(base)?, &fs::read_to_string(ours)?, &fs::read_to_string(theirs)?)?;
    fs::write(ours, &m.text)?;
    for n in &m.notes {
        eprintln!("{}{}", NOTE, n);
    }
    Ok(!m.conflict)
}

fn id_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

fn merge_item(dir: &Path, path: &str, base: &str, ours: &str, theirs: &str) -> Result<Merged, Box<dyn Error>> {
    merge(id_of(path), base, ours, theirs, &|b, o, t| merge_lines(dir, b, o, t))
}

/// `git merge-file`; true if markers are left
fn merge_lines(dir: &Path, base: &str, ours: &str, theirs: &str) -> Result<(String, bool), Box<dyn Error>> {
    let git_dir = git(dir, &["rev-parse", "--absolute-git-dir"])?;
    let file = |name: &str| Path::new(&git_dir).join(format!("cake-merge-{}-{}", std::process::id(), name));
    let files = [("ours", ours), ("base", base), ("theirs", theirs)].map(|(n, text)| (file(n), text));
    for (f, text) in &files {
        fs::write(f, text)?;
    }
    let [o, b, t] = files.each_ref().map(|(f, _)| f.to_string_lossy().to_string());
    let out = run(dir, &["merge-file", "-p", "-L", "yours", "-L", "base", "-L", "theirs", &o, &b, &t]);
    for (f, _) in &files {
        let _ = fs::remove_file(f);
    }
    let out = out?;
    match out.status.code() {
        // the number of conflicts
        Some(n) if n < 128 => Ok((String::from_utf8(out.stdout)?, n > 0)),
        _ => Err(String::from_utf8_lossy(&out.stderr).trim().to_string().into()),
    }
}

/// Items removed on one side and changed on the other, for which git does
/// not call the driver: the changed one stays. Was it moved instead (git
/// misses that when much of a small file changed), the change goes along.
/// Returns what was done.
pub fn settle_removed(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut notes = vec![];
    let index = git(dir, &["-c", "core.quotePath=false", "ls-files", "-s", "--", "items"])?;
    // mode, object, stage, path
    let entries: Vec<(&str, &str)> = index
        .lines()
        .filter_map(|l| l.split_once('\t').and_then(|(meta, path)| Some((meta.rsplit(' ').next()?, path))))
        .collect();
    for path in conflicted_files(dir)?.iter().filter(|p| p.starts_with("items/") && p.ends_with(".md")) {
        let stages: Vec<&str> = entries.iter().filter(|(_, p)| p == path).map(|(s, _)| *s).collect();
        let kept = match stages[..] {
            ["1", "2"] => "2",
            ["1", "3"] => "3",
            _ => continue,
        };
        let blob = |stage: &str, path: &str| super::run(dir, &["show", &format!(":{}:{}", stage, path)]).and_then(|o| Ok(String::from_utf8(o.stdout)?));
        let name = path.rsplit('/').next();
        let moved = entries.iter().find(|(s, p)| *s == "0" && p.rsplit('/').next() == name);
        let Some((_, to)) = moved else {
            git(dir, &["add", "--", path])?;
            notes.push(format!("{}: removed on one side, changed on the other, kept", id_of(path)));
            continue;
        };
        let (base, changed, other) = (blob("1", path)?, blob(kept, path)?, blob("0", to)?);
        let (ours, theirs) = if kept == "2" { (changed, other) } else { (other, changed) };
        let m = merge_item(dir, to, &base, &ours, &theirs)?;
        if m.conflict {
            continue;
        }
        fs::write(dir.join(to), &m.text)?;
        git(dir, &["rm", "-q", "-f", "--", path])?;
        git(dir, &["add", "--", to])?;
        notes.extend(m.notes);
    }
    Ok(notes)
}
