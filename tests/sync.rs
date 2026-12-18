//! End-to-end: runs the cake binary against a bare remote and two clones.

mod common;

use common::*;
use std::fs;
use std::path::Path;

fn items(repo: &Path) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(repo.join(".cake/items"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    ids.sort();
    ids
}

fn assert_code_untouched(repo: &Path) {
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
    assert_eq!(git(repo, &["log", "--format=%s"]), "code");
}

#[test]
fn two_devices_sync_through_the_remote() {
    let env = Env::new();
    let a = env.repo("a");

    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "one", "-m", "# one"]);
    assert!(env.cake_err(&a, &["sync"]).contains("--publish"));
    env.cake_ok(&a, &["sync", "--publish"]);

    let b = env.repo("b");
    assert!(env.cake_ok(&b, &["init"]).contains("Attached"));
    assert_eq!(items(&b), vec!["one.md"]);

    // commands from a subdirectory commit into the store
    fs::create_dir(b.join("src")).unwrap();
    env.cake_ok(&b.join("src"), &["add", "two", "-m", "# two"]);
    assert_eq!(git(&b.join(".cake"), &["log", "-1", "--format=%s"]), "cake add two -m # two");
    env.cake_ok(&b, &["sync"]);
    env.cake_ok(&a, &["sync"]);
    assert_eq!(items(&a), vec!["one.md", "two.md"]);

    assert_code_untouched(&a);
    assert_code_untouched(&b);
}

#[test]
fn conflict_blocks_writes_until_resolved() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "one", "-m", "# one"]);
    env.cake_ok(&a, &["sync", "--publish"]);
    let b = env.repo("b");
    env.cake_ok(&b, &["init"]);

    env.cake_ok(&a, &["edit", "one", "--tag", "from-a", "-m", "# one by a"]);
    env.cake_ok(&a, &["sync"]);
    env.cake_ok(&b, &["edit", "one", "--tag", "from-b", "-m", "# one by b"]);

    let e = env.cake_err(&b, &["sync"]);
    assert!(e.contains("items/one.md") && e.contains("cake sync --continue"), "{}", e);
    assert!(env.cake_err(&b, &["add", "-m", "# new"]).contains("items/one.md"));
    env.cake_ok(&b, &["ls"]); // reads still work
    assert!(env.cake_err(&b, &["sync", "--continue"]).contains("markers"));

    let item = b.join(".cake/items/one.md");
    let resolved: String = fs::read_to_string(&item)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("<<<<<<<") && !l.starts_with(">>>>>>>") && *l != "=======")
        .filter(|l| *l != "# one by a")
        .map(|l| format!("{}\n", l))
        .collect();
    fs::write(&item, resolved).unwrap();
    env.cake_ok(&b, &["sync", "--continue"]);
    env.cake_ok(&b, &["add", "-m", "# new"]);

    env.cake_ok(&a, &["sync"]);
    let merged = fs::read_to_string(a.join(".cake/items/one.md")).unwrap();
    assert!(merged.contains("tags: [from-b, from-a]") && merged.ends_with("---\n# one by b\n"), "{}", merged);
    assert_code_untouched(&a);
    assert_code_untouched(&b);
}

#[test]
fn global_store_is_a_cake_dir_like_every_store() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);

    // used before init: plain dir, adopted by init
    env.cake_ok(&a, &["-g", "add", "early", "-m", "# early"]);
    env.cake_ok(&a, &["-g", "init"]);
    assert!(env.cake_err(&a, &["-g", "init"]).contains("already"));
    env.cake_ok(&a, &["-g", "add", "note", "-m", "# personal"]);

    let global = env.path("data/cake/.cake");
    assert!(global.join("items/note.md").exists());
    assert!(!a.join(".cake/items/note.md").exists());
    assert_eq!(git(&global, &["log", "--format=%s"]), "cake -g add note -m # personal\ncake: init");
    assert_eq!(git(&global, &["ls-files"]), ".gitignore\nconfig.hjson\nitems/early.md\nitems/note.md");
    assert_eq!(git(&global, &["branch", "--show-current"]), "cake/main");
    assert!(!env.path("data/cake/.cake-adopt").exists());
    let list = fs::read_to_string(env.path("config/cake/stores.json")).unwrap_or_default();
    assert!(!list.contains("data/cake"), "the global store stays `global`: {}", list);
}

#[test]
fn init_adopts_a_plain_store_used_before_git() {
    let env = Env::new();
    let dir = env.path("late");
    fs::create_dir(&dir).unwrap();
    env.cake_ok(&dir, &["init"]);
    env.cake_ok(&dir, &["add", "x", "-m", "# x"]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "code"]);
    env.cake_ok(&dir, &["init"]);
    assert_eq!(git(&dir.join(".cake"), &["ls-files"]), ".gitignore\nconfig.hjson\nitems/x.md");
}

#[test]
fn plain_store_outside_git_does_not_commit() {
    let env = Env::new();
    let dir = env.path("plain");
    fs::create_dir(&dir).unwrap();
    env.cake_ok(&dir, &["init"]);
    env.cake_ok(&dir, &["add", "x", "-m", "# x"]);
    assert!(dir.join(".cake/items/x.md").exists());
    assert!(!dir.join(".cake/.git").exists());
    assert!(env.cake_err(&dir, &["sync"]).contains("not a git store"));
}

#[test]
fn sync_errors_name_the_step_and_what_to_do() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "one", "-m", "# one"]);
    env.cake_ok(&a, &["sync", "--publish"]);

    // a push the remote refuses (a hook)
    let hook = env.path("remote.git").join("hooks/pre-receive");
    fs::write(&hook, "#!/bin/sh\necho no pushes today >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    env.cake_ok(&a, &["add", "two", "-m", "# two"]);
    let e = env.cake_err(&a, &["sync"]);
    assert!(e.contains("sync: push failed") && e.contains("no pushes today") && e.contains("refused the push"), "{}", e);
    fs::remove_file(&hook).unwrap();

    // a remote that is gone
    git(&a.join(".cake"), &["remote", "set-url", "origin", env.path("gone.git").to_str().unwrap()]);
    let e = env.cake_err(&a, &["sync"]);
    assert!(e.contains("sync: fetch failed") && e.contains("remote -v"), "{}", e);
}

#[test]
fn debug_prints_git_commands_before_they_run() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    let with = env.cake(&a, &["-d", "add", "one", "-m", "# one"]);
    assert!(with.status.success());
    let err = String::from_utf8_lossy(&with.stderr);
    assert!(err.lines().any(|l| l.starts_with("git -C ") && l.contains(" commit")), "{}", err);
    // how the store was found, the configs, the alias, the selector, id prefixes
    let ready = env.cake(&a, &["-d", "ready"]);
    let show = env.cake(&a, &["-d", "show", "on"]);
    let err = format!("{}{}", String::from_utf8_lossy(&ready.stderr), String::from_utf8_lossy(&show.stderr));
    for want in ["store: ", "(the .cake here)", "config: ", "store config: ", "alias ready = ls --ready → cake -d ls --ready", "selector: ready", "id on → one"] {
        assert!(err.contains(want), "{} missing in:\n{}", want, err);
    }
    let without = env.cake(&a, &["add", "two", "-m", "# two"]);
    assert!(!String::from_utf8_lossy(&without.stderr).contains("git -C "));
    assert!(String::from_utf8_lossy(&without.stderr).is_empty());
}

/// two clones with the items `one` and `two` (a task each) and `box`
fn two_clones(env: &Env) -> (std::path::PathBuf, std::path::PathBuf) {
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "one", "--task", "-m", "# one"]);
    env.cake_ok(&a, &["add", "two", "--task", "-m", "# two"]);
    env.cake_ok(&a, &["add", "box", "--note", "-m", "# box"]);
    env.cake_ok(&a, &["sync", "--publish"]);
    let b = env.repo("b");
    env.cake_ok(&b, &["init"]);
    (a, b)
}

/// both sync; the item is the same on both sides afterwards
fn sync_both(env: &Env, a: &Path, b: &Path, file: &str) -> (String, String) {
    env.cake_ok(a, &["sync"]);
    let out = env.cake_ok(b, &["sync"]);
    env.cake_ok(a, &["sync"]);
    let read = |r: &Path| fs::read_to_string(r.join(".cake/items").join(file)).unwrap();
    assert_eq!(read(a), read(b));
    assert_eq!(git(&b.join(".cake"), &["status", "--porcelain"]), "");
    (read(b), out)
}

#[test]
fn both_change_one_item_without_a_conflict() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    // a tag and a date against closing it, a comment each
    env.cake_ok(&a, &["edit", "one", "--tag", "x", "--due", "2026-12-20", "--comment", "from a"]);
    env.cake_ok(&b, &["edit", "one", "--due", "2026-12-21", "--comment", "from b"]);
    env.cake_ok(&b, &["done", "one"]);
    let (item, out) = sync_both(&env, &a, &b, "one.md");
    for part in ["status: done", "tags: [x]", "due: 2026-12-21", "from a", "from b"] {
        assert!(item.contains(part), "{} in {}", part, item);
    }
    assert_eq!(item.matches("## Log").count(), 1);
    assert!(out.contains("one: both changed due, kept 2026-12-21, not 2026-12-20"), "{}", out);

    // tracked time on both sides, closed on one
    for repo in [&a, &b] {
        env.cake_ok(repo, &["start", "two"]);
        env.cake_ok(repo, &["stop", "two"]);
        std::thread::sleep(std::time::Duration::from_millis(1100));
    }
    env.cake_ok(&a, &["done", "two"]);
    let (item, _) = sync_both(&env, &a, &b, "two.md");
    assert!(item.contains("status: done"), "{}", item);
    assert_eq!(item.matches("  - 20").count(), 2, "{}", item);
}

#[test]
fn an_open_task_started_on_both_sides_is_reported() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["edit", "one", "--owner", "-"]);
    env.cake_ok(&a, &["sync"]);
    env.cake_ok(&b, &["sync"]);
    for (repo, who) in [(&a, "anna"), (&b, "bob")] {
        assert!(env.cake_env(repo, &["start", "one"], &[("CAKE_AUTHOR", who)]).status.success());
    }
    let (item, out) = sync_both(&env, &a, &b, "one.md");
    assert!(item.contains("owner: bob\n") && item.contains("  anna:") && item.contains("  bob:"), "{}", item);
    assert!(out.contains("one: both changed owner, kept bob, not anna"), "{}", out);
}

#[test]
fn removed_or_moved_on_one_side_and_changed_on_the_other() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["rm", "one"]);
    env.cake_ok(&b, &["edit", "one", "--tag", "kept"]);
    let (item, out) = sync_both(&env, &a, &b, "one.md");
    assert!(item.contains("tags: [kept]") && out.contains("one: removed on one side"), "{} {}", item, out);

    // so much changed that git sees no move
    env.cake_ok(&a, &["edit", "two", "--parent", "box", "--tag", "p,q,r", "--assignee", "me", "--est", "2h"]);
    env.cake_ok(&b, &["edit", "two", "-m", "# two\n\na long new text\nwith more lines\nthan before\nand then some\n"]);
    let (item, _) = sync_both(&env, &a, &b, "box/two.md");
    assert!(item.contains("tags: [p, q, r]") && item.contains("a long new text"), "{}", item);
    assert!(!b.join(".cake/items/two.md").exists());
}

#[test]
fn same_id_for_two_items_is_a_conflict() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["add", "new", "-m", "# from a"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    env.cake_ok(&b, &["add", "new", "-m", "# from b"]);
    env.cake_ok(&a, &["sync"]);
    assert!(env.cake_err(&b, &["sync"]).contains("items/new.md"));
    let item = fs::read_to_string(b.join(".cake/items/new.md")).unwrap();
    assert!(item.contains("<<<<<<< yours") && item.contains("# from a") && item.contains("# from b"), "{}", item);
}
