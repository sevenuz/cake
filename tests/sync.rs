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

#[test]
fn moved_to_different_parents_on_both_sides() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["add", "crate", "--note", "-m", "# crate"]);
    env.cake_ok(&a, &["add", "kid", "--task", "-p", "two", "-m", "# kid"]);
    env.cake_ok(&a, &["sync"]);
    env.cake_ok(&b, &["sync"]);
    env.cake_ok(&a, &["edit", "two", "--parent", "box", "--tag", "x"]);
    env.cake_ok(&b, &["edit", "two", "--parent", "crate", "--due", "2026-12-20"]);
    let (item, out) = sync_both(&env, &a, &b, "crate/two.md");
    assert!(item.contains("tags: [x]") && item.contains("due: 2026-12-20"), "{}", item);
    assert!(out.contains("two: both changed parent, kept crate, not box"), "{}", out);
    for repo in [&a, &b] {
        assert!(repo.join(".cake/items/crate/two/kid.md").exists());
        assert!(!repo.join(".cake/items/box").exists() && !repo.join(".cake/items/two.md").exists());
    }
}

/// plays `cake sync` in a pseudo terminal (tests/sync_keys.py), returns the screen
fn sync_keys(repo: &Path, config: &Path, keys: &[&str]) -> Option<String> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sync_keys.py");
    let out = std::process::Command::new("python3")
        .args(["-I", script, env!("CARGO_BIN_EXE_cake")])
        .args(keys)
        .current_dir(repo)
        .env("XDG_CONFIG_HOME", config.join("config"))
        .env("XDG_DATA_HOME", config.join("data"))
        .env("XDG_STATE_HOME", config.join("state"))
        .env("CAKE_STYLE", "unicode")
        .env("NO_COLOR", "1")
        .env_remove("CAKE_STORE")
        .env_remove("CAKE_AUTHOR")
        .env_remove("AI_AGENT")
        .envs(identity())
        .output();
    let Ok(out) = out else {
        eprintln!("python3 missing, skipped");
        return None;
    };
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), stderr(&out));
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

#[test]
fn sync_asks_about_text_both_changed() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    let root = env.path("");
    let text = |first: &str, last: &str| format!("# one\n\nWhy: {}\n\nmiddle\n\nmore\n\nDone when: {}\n", first, last);
    env.cake_ok(&a, &["edit", "one", "-m", &text("base", "base")]);
    env.cake_ok(&a, &["sync"]);
    env.cake_ok(&b, &["sync"]);
    let change = |n: usize| {
        env.cake_ok(&a, &["edit", "one", "-m", &text(&format!("from a {}", n), &format!("a tests {}", n))]);
        env.cake_ok(&a, &["sync"]);
        env.cake_ok(&b, &["edit", "one", "-m", &text(&format!("from b {}", n), &format!("b tests {}", n))]);
    };
    let read = || fs::read_to_string(b.join(".cake/items/one.md")).unwrap();

    // x is no answer; quit after the first place, the next sync asks for the rest
    change(1);
    let Some(out) = sync_keys(&b, &root, &["x", "y", "q"]) else { return };
    for part in ["one · one  1 of 2", "yours   Cake Test, 20", "  Why: from b 1", "  Why: from a 1", "2 of 2", "Not synced yet", "exit 1"] {
        assert!(out.contains(part), "{} in {}", part, out);
    }
    assert!(env.cake_err(&b, &["sync"]).contains("items/one.md"), "without a terminal: the error");
    let out = sync_keys(&b, &root, &["t"]).unwrap();
    assert!(out.contains("1 of 1") && out.contains("Synced.") && out.contains("exit 0"), "{}", out);
    assert!(read().contains("Why: from b 1\n\nmiddle") && read().contains("Done when: a tests 1\n"), "{}", read());

    // both, and the editor (here one that changes nothing)
    let config = env.path("config/cake/config.hjson");
    let lines = fs::read_to_string(&config).unwrap();
    let lines: Vec<&str> = lines.lines().map(|l| if l.trim_start().starts_with("editor:") { "  editor: touch" } else { l }).collect();
    assert!(lines.contains(&"  editor: touch"), "{:?}", lines);
    fs::write(&config, lines.join("\n")).unwrap();
    env.cake_ok(&a, &["sync"]);
    change(2);
    let out = sync_keys(&b, &root, &["b", "e"]).unwrap();
    assert!(out.contains("exit 0"), "{}", out);
    assert!(read().contains("Why: from b 2\nWhy: from a 2\n") && read().contains("Done when: b tests 2\nDone when: a tests 2\n"), "{}", read());
    env.cake_ok(&a, &["sync"]);
    assert_eq!(fs::read_to_string(a.join(".cake/items/one.md")).unwrap(), read());
}

#[test]
fn sync_asks_about_text_of_an_item_the_other_side_moved() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    let (from_a, from_b) = ("# two\n\nall new from a\nand long enough\nto hide the move\n", "# two\n\nfrom b: something else\n");
    for b_moves in [false, true] {
        let id = if b_moves { "one" } else { "two" };
        env.cake_ok(&a, &["edit", id, "--parent", "box", "--tag", "p,q,r", "--est", "2h", "-m", from_a]);
        env.cake_ok(&b, &["edit", id, "-m", from_b]);
        if b_moves {
            env.cake_ok(&b, &["add", "crate", "--note", "-m", "# crate"]);
            env.cake_ok(&b, &["edit", id, "--parent", "crate"]);
        }
        env.cake_ok(&a, &["sync"]);
        let Some(out) = sync_keys(&b, &env.path(""), &["t"]) else { return };
        assert!(out.contains("exit 0"), "{}", out);
        let to = format!(".cake/items/{}/{}.md", if b_moves { "crate" } else { "box" }, id);
        let item = fs::read_to_string(b.join(&to)).unwrap_or_else(|_| panic!("{}", out));
        assert!(item.contains("to hide the move") && !item.contains("from b") && item.contains("tags: [p, q, r]"), "{}", item);
        assert!(!b.join(format!(".cake/items/{}.md", id)).exists());
        env.cake_ok(&a, &["sync"]);
        assert_eq!(fs::read_to_string(a.join(&to)).unwrap(), item);
    }
}

#[test]
fn sync_asks_for_a_new_id_when_two_items_share_one() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["add", "new", "-m", "# from a"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    env.cake_ok(&b, &["add", "new", "-m", "# from b"]);
    env.cake_ok(&b, &["add", "sub", "-p", "new", "-m", "# below, see [[new]]"]);
    env.cake_ok(&a, &["sync"]);
    // a taken id first: asked again
    let Some(out) = sync_keys(&b, &env.path(""), &["one\r", "mine\r"]) else { return };
    assert!(out.contains("Two new items have the id new") && out.contains("exit 0"), "{}", out);
    let read = |f: &str| fs::read_to_string(b.join(".cake/items").join(f)).unwrap();
    assert!(read("new.md").contains("# from a") && read("mine.md").contains("# from b"));
    assert!(read("mine/sub.md").contains("see [[mine]]"), "{}", read("mine/sub.md"));
}

#[test]
fn dropped_on_one_side_and_moved_on_the_other_is_archived() {
    let env = Env::new();
    let (a, b) = two_clones(&env);
    env.cake_ok(&a, &["drop", "two"]);
    env.cake_ok(&b, &["edit", "two", "--parent", "box", "--tag", "x"]);
    env.cake_ok(&a, &["sync"]);
    let out = env.cake_ok(&b, &["sync"]);
    assert!(!env.cake_ok(&b, &["ls"]).contains("two"), "{}", out);
    let gone = env.cake_ok(&b, &["ls", "--archive", "--status", "dropped"]);
    assert!(gone.contains("two") && gone.contains("#x"), "{}", gone);
}

#[test]
fn a_task_added_on_the_other_side_opens_a_closed_task() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "plan", "--task", "-m", "# plan"]);
    env.cake_ok(&a, &["sync", "--publish"]);
    let b = env.repo("b");
    env.cake_ok(&b, &["init"]);

    env.cake_ok(&a, &["done", "plan"]);
    env.cake_ok(&a, &["sync"]);
    env.cake_ok(&b, &["add", "step", "--task", "-p", "plan", "-m", "# step"]);
    let out = env.cake_ok(&b, &["sync"]);
    assert!(out.contains("plan is open again: step in it is open."), "{}", out);
    assert!(!env.cake_ok(&a, &["sync"]).contains("open again"), "already opened by b");
    for repo in [&a, &b] {
        let plan = fs::read_to_string(repo.join(".cake/items/plan.md")).unwrap();
        assert!(plan.contains("status: task\n") && !plan.contains("closed:"), "{}", plan);
    }
}

#[test]
fn a_task_closed_by_someone_else_than_its_owner_is_reported() {
    let env = Env::new();
    let a = env.repo("a");
    git(&a, &["config", "user.name", "Cake Test"]);
    env.cake_ok(&a, &["init"]);
    env.cake_ok(&a, &["add", "one", "--task", "-m", "# one"]);
    env.cake_ok(&a, &["add", "two", "--task", "-m", "# two"]);
    env.cake_ok(&a, &["sync", "--publish"]);
    let b = env.repo("b");
    git(&b, &["config", "user.name", "Cake Test"]);
    env.cake_ok(&b, &["init"]);

    // carol closes one by hand (an old cake, an editor), the owner closes two
    let store = b.join(".cake");
    let file = store.join("items/one.md");
    fs::write(&file, fs::read_to_string(&file).unwrap().replace("status: task", "status: done")).unwrap();
    git(&store, &["commit", "-q", "-am", "done by hand", "--author", "carol <carol@example.com>"]);
    env.cake_ok(&b, &["done", "two"]);
    env.cake_ok(&b, &["sync"]);
    let out = env.cake_ok(&a, &["sync"]);
    assert!(out.contains("one was closed by carol, not by its owner Cake Test."), "{}", out);
    assert!(!out.contains("two was closed"), "{}", out);
}
