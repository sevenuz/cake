//! `cake sync` merges item files itself: git calls back `cake merge-driver`
//! for each one both sides changed. Driver and attributes go on the command
//! line of that one merge, so no clone needs any setup.

use super::{conflicted_files, git, run};
use crate::item::{merge::{merge, Merged}, Item};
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

/// marks a merged file as conflicted again, with its staged content as theirs
fn unmerge(dir: &Path, path: &str) -> Result<(), Box<dyn Error>> {
    use std::io::Write;
    let hash = git(dir, &["rev-parse", &format!(":0:{}", path)])?;
    let mut child = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["update-index", "--index-info"])
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    let lines = format!("0 {}\t{}\n100644 {} 3\t{}\n", "0".repeat(hash.len()), path, hash, path);
    child.stdin.take().ok_or("git takes no input")?.write_all(lines.as_bytes())?;
    if !child.wait()?.success() {
        return Err(format!("git update-index failed for {}", path).into());
    }
    Ok(())
}

/// Items removed on one side and changed on the other, for which git does
/// not call the driver: the changed one stays. Was it moved instead (git
/// misses that when much of a small file changed), the change goes along.
/// An item moved on both sides stays where ours put it.
/// Returns what was done.
pub fn settle_removed(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut notes = vec![];
    let index = git(dir, &["-c", "core.quotePath=false", "ls-files", "-s", "--", "items"])?;
    // mode, object, stage, path
    let entries: Vec<(&str, &str)> = index
        .lines()
        .filter_map(|l| l.split_once('\t').and_then(|(meta, path)| Some((meta.rsplit(' ').next()?, path))))
        .collect();
    let only = |stage: &str, path: &str| entries.iter().filter(|(_, p)| *p == path).all(|(s, _)| *s == stage);
    let name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
    // moved on both sides: git merged the content already, into both places
    for (_, old) in entries.iter().filter(|(s, p)| *s == "1" && only("1", p)) {
        let at = |stage: &str| entries.iter().find(|(s, p)| *s == stage && only(stage, p) && name(p) == name(old)).map(|(_, p)| *p);
        if let (Some(ours), Some(theirs)) = (at("2"), at("3")) {
            git(dir, &["rm", "-q", "-f", "--", old, theirs])?;
            if !super::has_conflict_markers(&fs::read_to_string(dir.join(ours))?) {
                git(dir, &["add", "--", ours])?;
            }
        }
    }
    for path in conflicted_files(dir)?.iter().filter(|p| p.starts_with("items/") && p.ends_with(".md")) {
        let stages: Vec<&str> = entries.iter().filter(|(_, p)| p == path).map(|(s, _)| *s).collect();
        let kept = match stages[..] {
            ["1", "2"] => "2",
            ["1", "3"] => "3",
            _ => continue,
        };
        let blob = |stage: &str, path: &str| super::blob(dir, stage, path).ok_or_else(|| format!("{} is not readable in the merge", path));
        let moved = entries.iter().find(|(s, p)| *s == "0" && name(p) == name(path));
        let Some((_, to)) = moved else {
            git(dir, &["add", "--", path])?;
            notes.push(format!("{}: removed on one side, changed on the other, kept", id_of(path)));
            continue;
        };
        let (base, changed, other) = (blob("1", path)?, blob(kept, path)?, blob("0", to)?);
        let (ours, theirs) = if kept == "2" { (&changed, &other) } else { (&other, &changed) };
        let m = merge_item(dir, to, &base, ours, theirs)?;
        // both moved it: the file goes where the merged parent says
        let parent = |text: &str| Item::from_markdown(text, id_of(path), 0).ok().and_then(|i| i.parent().map(str::to_string));
        let (to, from) = if parent(&m.text) == parent(&other) { (*to, path.as_str()) } else { (path.as_str(), *to) };
        git(dir, &["rm", "-q", "-f", "--", from])?;
        fs::write(dir.join(to), &m.text)?;
        if !m.conflict {
            git(dir, &["add", "--", to])?;
        } else if to != path {
            unmerge(dir, to)?;
        }
        notes.extend(m.notes);
    }
    Ok(notes)
}
