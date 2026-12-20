use std::{
    error::Error,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use crate::error;
use crate::item::{Item, Status};
use crate::store::Store;

pub mod merge;

#[cfg(test)]
mod tests;

fn run(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    // with `-d`: every git command before it runs
    crate::out::debug(&format!("git -C {} {}", dir.display(), args.join(" ")));
    Ok(Command::new("git").arg("-C").arg(dir).args(args).output()?)
}

/// runs git in `dir`, returns trimmed stdout or an error with git's stderr
pub fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let out = run(dir, args)?;
    if !out.status.success() {
        return Err(error::git(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_string())
}

/// runs git in `dir`, true on exit code 0, false otherwise
fn git_ok(dir: &Path, args: &[&str]) -> Result<bool, Box<dyn Error>> {
    Ok(run(dir, args)?.status.success())
}

/// git user.name as seen from `dir`, None if unset
pub fn user_name(dir: &Path) -> Option<String> {
    git(dir, &["config", "user.name"]).ok().filter(|n| !n.is_empty())
}

pub fn is_repo(dir: &Path) -> bool {
    git_ok(dir, &["rev-parse", "--is-inside-work-tree"]).unwrap_or(false)
}

/// root of the working tree containing `dir`
pub fn toplevel(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    Ok(PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?))
}

/// true if `dir` is the root of a git working tree (main or linked worktree),
/// i.e. a store whose changes get committed. A plain `.cake` dir inside a code
/// repo is not, so cake never commits to the code branch.
pub fn is_store_repo(dir: &Path) -> bool {
    match (toplevel(dir), dir.canonicalize()) {
        (Ok(top), Ok(dir)) => top.canonicalize().is_ok_and(|t| t == dir),
        _ => false,
    }
}

/// stages `paths` (also deletions) and commits them, no-op if nothing changed
pub fn commit(dir: &Path, paths: &[PathBuf], message: &str) -> Result<(), Box<dyn Error>> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args = vec!["add", "-A", "--"];
    args.extend(paths.iter().map(|p| p.to_str().unwrap()));
    git(dir, &args)?;
    if git_ok(dir, &["diff", "--cached", "--quiet"])? {
        return Ok(());
    }
    git(dir, &["commit", "-q", "-m", message])?;
    Ok(())
}

fn branch_exists(dir: &Path, branch: &str) -> Result<bool, Box<dyn Error>> {
    git_ok(dir, &["rev-parse", "-q", "--verify", &format!("refs/heads/{}", branch)])
}

fn has_remote(dir: &Path, remote: &str) -> Result<bool, Box<dyn Error>> {
    git_ok(dir, &["remote", "get-url", remote])
}

/// asks the remote whether `branch` exists (network), errors on other failures
fn remote_branch_exists(dir: &Path, remote: &str, branch: &str) -> Result<bool, Box<dyn Error>> {
    let out = run(dir, &["ls-remote", "--exit-code", "--heads", remote, branch])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(2) => Ok(false),
        _ => Err(error::git(format!(
            "git ls-remote {} failed: {}",
            remote,
            String::from_utf8_lossy(&out.stderr).trim()
        ))),
    }
}

/// Attaches a worktree for `branch` at `path`. Uses the local branch if it
/// exists, else the one on `remote`, else creates an orphan branch.
/// Returns false if the branch was newly created (worktree is empty).
pub fn add_worktree(
    repo: &Path,
    path: &Path,
    branch: &str,
    remote: &str,
) -> Result<bool, Box<dyn Error>> {
    let path = path.to_str().unwrap();
    git(repo, &["worktree", "prune"])?;
    if branch_exists(repo, branch)? {
        git(repo, &["worktree", "add", path, branch])?;
        return Ok(true);
    }
    if has_remote(repo, remote)? && remote_branch_exists(repo, remote, branch)? {
        let tracking = format!("{}/{}", remote, branch);
        let refspec = format!("{}:refs/remotes/{}", branch, tracking);
        git(repo, &["fetch", "-q", remote, &refspec])?;
        git(repo, &["worktree", "add", "-q", "--track", "-b", branch, path, &tracking])?;
        return Ok(true);
    }
    git(repo, &["worktree", "add", "-q", "--orphan", "-b", branch, path])?;
    Ok(false)
}

/// adds `pattern` to the repo's local .git/info/exclude (shared by all worktrees)
pub fn exclude(repo: &Path, pattern: &str) -> Result<(), Box<dyn Error>> {
    let common = git(repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let info = Path::new(&common).join("info");
    std::fs::create_dir_all(&info)?;
    let file = info.join("exclude");
    let content = std::fs::read_to_string(&file).unwrap_or_default();
    if content.lines().any(|l| l.trim() == pattern) {
        return Ok(());
    }
    let sep = if content.is_empty() || content.ends_with('\n') { "" } else { "\n" };
    std::fs::write(&file, format!("{}{}{}\n", content, sep, pattern))?;
    Ok(())
}

/// a new repo on main with an empty first commit, so worktrees can branch off
pub fn init_repo(dir: &Path, message: &str) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q", "-b", "main"])?;
    git(dir, &["commit", "-q", "--allow-empty", "-m", message])?;
    Ok(())
}

fn current_branch(dir: &Path) -> Result<String, Box<dyn Error>> {
    git(dir, &["symbolic-ref", "--short", "HEAD"])
}

/// remote the current branch tracks, None if it was never published
fn upstream_remote(dir: &Path) -> Result<Option<String>, Box<dyn Error>> {
    let key = format!("branch.{}.remote", current_branch(dir)?);
    let out = run(dir, &["config", "--get", &key])?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()))
}

pub fn merge_in_progress(dir: &Path) -> Result<bool, Box<dyn Error>> {
    git_ok(dir, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])
}

/// unmerged paths, relative to `dir`
pub fn conflicted_files(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    Ok(git(dir, &["diff", "--name-only", "--diff-filter=U"])?
        .lines()
        .map(|l| l.to_string())
        .collect())
}

/// a file as it is in one stage of a stopped merge: 1 base, 2 yours, 3 theirs
pub fn blob(dir: &Path, stage: &str, path: &str) -> Option<String> {
    let out = run(dir, &["show", &format!(":{}:{}", stage, path)]).ok()?;
    out.status.success().then(|| String::from_utf8(out.stdout).ok())?
}

fn conflict_error(dir: &Path) -> Box<dyn Error> {
    let files = conflicted_files(dir).unwrap_or_default();
    error::conflict(format!(
        "merge conflict in: {}. Both sides changed the same lines: edit each file so that the right text stays, without the marker lines (<<<<<<<, =======, >>>>>>>), then run `cake sync --continue` (or `--abort`).",
        files.join(", ")
    ))
}

/// what to do after a failed sync step, from git's message
fn sync_hint(step: &str, msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| m.contains(k));
    if has(&["permission denied", "publickey", "authentication failed", "could not read username", "host key verification failed", "passphrase"]) {
        "Check your SSH key or credentials: `ssh-add` loads the key into ssh-agent (once per login), `ssh -T git@<host>` tests it."
    } else if has(&["could not resolve host", "connection timed out", "network is unreachable", "connection refused", "operation timed out", "temporary failure"]) {
        "No connection to the remote. Your changes stay committed locally; run `cake sync` again when online."
    } else if has(&["does not appear to be a git repository", "repository not found", "no such file or directory"]) {
        "The remote is not reachable at its URL; check it with `git -C .cake remote -v`."
    } else if step == "push" && has(&["non-fast-forward", "fetch first", "stale info"]) {
        "The remote moved while syncing; run `cake sync` again."
    } else if step == "push" && has(&["remote rejected", "declined", "protected branch"]) {
        "The remote refused the push (a hook or a protected branch); see its message above."
    } else {
        ""
    }
}

/// one sync step: on failure the error names the step, git's message and a hint
fn sync_step(dir: &Path, step: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    step_result(step, run(dir, args)?)
}

fn step_result(step: &str, out: Output) -> Result<String, Box<dyn Error>> {
    if out.status.success() {
        return Ok(String::from_utf8(out.stdout)?.trim().to_string());
    }
    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let hint = sync_hint(step, &msg);
    Err(error::git(format!("sync: {} failed: {}{}{}", step, msg, if hint.is_empty() { "" } else { "\n" }, hint)))
}

/// fetch, merge the upstream (no rebase) and push; leaves a conflicted merge
/// in progress and returns an error listing the conflicted files.
/// `notes` gets what the merge decided between the two sides, for the user.
pub fn sync(dir: &Path, notes: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    let remote = upstream_remote(dir)?
        .ok_or_else(|| error::not_published("store is local-only; run `cake sync --publish [remote]`"))?;
    if merge_in_progress(dir)? {
        return Err(conflict_error(dir));
    }
    // session log lines not committed yet (they wait for an item change)
    let log = dir.join("log");
    if log.is_dir() {
        commit(dir, &[log], "cake session log")?;
    }
    sync_step(dir, "fetch", &["fetch", "-q", &remote])?;
    let before = git(dir, &["rev-parse", "HEAD"])?;
    let out = merge::run_merge(dir)?;
    notes.extend(merge::notes(&out));
    if let Err(e) = step_result("merge", out) {
        if !merge_in_progress(dir)? {
            return Err(e);
        }
        notes.extend(merge::settle_removed(dir)?);
        if !conflicted_files(dir)?.is_empty() {
            return Err(conflict_error(dir));
        }
        git(dir, &["commit", "-q", "--no-edit", "--cleanup=strip"])?;
    }
    // one side closed a task, the other added a task to it
    let mut store = Store::new_except(dir, &[])?;
    notes.extend(closed_by_others(dir, &before, &store)?);
    let reopened = store.reopen();
    if !reopened.is_empty() {
        commit(dir, &store.save()?, "cake sync: open tasks")?;
        notes.extend(reopened);
    }
    sync_step(dir, "push", &["push", "-q", &remote, "HEAD"])?;
    Ok(())
}

/// tasks the pulled commits closed that their owner did not close: a line
/// for each, by the author of the last pulled commit on the item
fn closed_by_others(dir: &Path, before: &str, store: &Store) -> Result<Vec<String>, Box<dyn Error>> {
    let range = format!("{}..HEAD", before);
    let mut notes = vec![];
    for path in git(dir, &["diff", "--name-only", before, "HEAD", "--", "items"])?.lines() {
        let Some(id) = Path::new(path).file_stem().and_then(|s| s.to_str()) else { continue };
        let Some(item) = store.get_item(id) else { continue };
        let (Some(Status::Done), Some(owner)) = (item.status(), item.owner()) else { continue };
        let was_done = git(dir, &["show", &format!("{}:{}", before, path)])
            .ok()
            .and_then(|text| Item::from_markdown(&text, id, 0).ok())
            .is_some_and(|old| old.status() == Some(Status::Done));
        if was_done {
            continue;
        }
        let author = git(dir, &["log", "-1", "--format=%an", &range, "--", path])?;
        if !author.is_empty() && author != *owner {
            notes.push(format!("{} was closed by {}, not by its owner {}.", id, author, owner));
        }
    }
    Ok(notes)
}

/// pushes the current branch to `remote` and sets it as upstream
pub fn publish(dir: &Path, remote: &str) -> Result<(), Box<dyn Error>> {
    git(dir, &["push", "-q", "-u", remote, "HEAD"])?;
    Ok(())
}

fn has_conflict_markers(content: &str) -> bool {
    content
        .lines()
        .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") || l == "=======")
}

/// commits a resolved merge and pushes it
pub fn sync_continue(dir: &Path, notes: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    if !merge_in_progress(dir)? {
        return Err(error::invalid("no merge in progress"));
    }
    let files = conflicted_files(dir)?;
    let unresolved: Vec<&String> = files
        .iter()
        .filter(|f| {
            std::fs::read_to_string(dir.join(f)).is_ok_and(|c| has_conflict_markers(&c))
        })
        .collect();
    if !unresolved.is_empty() {
        return Err(error::conflict(format!(
            "conflict markers left in: {}",
            unresolved.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", ")
        )));
    }
    let mut args = vec!["add", "-A", "--"];
    args.extend(files.iter().map(|f| f.as_str()));
    if !files.is_empty() {
        git(dir, &args)?;
    }
    git(dir, &["commit", "-q", "--no-edit"])?;
    sync(dir, notes)
}

pub fn sync_abort(dir: &Path) -> Result<(), Box<dyn Error>> {
    git(dir, &["merge", "--abort"])?;
    Ok(())
}
