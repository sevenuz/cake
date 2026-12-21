//! End-to-end: item commands on a plain store.

mod common;

use common::*;

/// ids in the order a command lists them, via --json
fn json_ids(env: &Env, dir: &std::path::Path, args: &[&str]) -> Vec<String> {
    let out = env.cake_ok(dir, &[args, &["--json"]].concat());
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    v["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect()
}

/// the json a command prints
fn json_value(env: &Env, dir: &std::path::Path, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&env.cake_ok(dir, &[args, &["--json"]].concat())).unwrap()
}

#[test]
fn done_drop_reopen_set_status_and_closed() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "-m", "# a"]);
    env.cake_ok(&d, &["add", "b", "-m", "# b"]);

    env.cake_ok(&d, &["start", "a"]);
    env.cake_ok(&d, &["done", "a"]);
    let a = read_item(&d, "a");
    assert!(a.contains("status: done\n") && a.contains("closed: "), "{}", a);
    assert!(!a.contains("/\n"), "timer stopped: {}", a);

    env.cake_ok(&d, &["drop", "b"]);
    let b = read_item(&d, "b");
    assert!(b.contains("status: inbox\n") && b.contains("closed: "), "{}", b);
    assert!(d.join(".cake/items/archive/b.md").is_file());

    env.cake_ok(&d, &["reopen", "a,b"]); // alias of todo
    for id in ["a", "b"] {
        let item = read_item(&d, id);
        assert!(item.contains("status: task\n") && !item.contains("closed:"), "{}", item);
    }
}

#[test]
fn stop_without_id_stops_only_your_running_items() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "-m", "# a"]);
    env.cake_ok(&d, &["add", "b", "-m", "# b"]);
    env.cake_ok(&d, &["start", "a"]);
    let agent = [("AI_AGENT", "claude-code_x")];
    assert!(env.cake_env(&d, &["add", "c", "-m", "# c"], &agent).status.success());
    assert!(env.cake_env(&d, &["start", "c"], &agent).status.success());

    assert!(env.cake_ok(&d, &["stop"]).contains("1 stopped"));
    assert!(!read_item(&d, "a").contains("/\n"));
    assert!(read_item(&d, "c").contains("/\n"), "the agent's item keeps running");
    assert!(env.cake_env(&d, &["stop"], &agent).status.success());
    assert!(!read_item(&d, "c").contains("/\n"));
}

#[test]
fn changing_commands_refuse_empty_selector_and_unknown_ids() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "-m", "# a"]);

    for cmd in ["rm", "done", "reopen", "start"] {
        assert!(env.cake_err(&d, &[cmd]).contains("No items selected"), "{}", cmd);
        assert!(env.cake_err(&d, &[cmd, "nope"]).contains("nope not found"), "{}", cmd);
    }
    assert!(read_item(&d, "a").contains("status: inbox\n"), "unchanged");
}

#[test]
fn edit_needs_a_known_id_and_a_terminal() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "-m", "# a"]);
    assert!(env.cake_err(&d, &["edit", "nope"]).contains("nope not found"));
    assert!(env.cake_err(&d, &["edit", "a"]).contains("terminal"));
    assert!(env.cake_err(&d, &["add", "a", "-m", "# again"]).contains("cake edit"));
}

#[test]
fn add_with_all_fields_and_body_from_stdin() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "b", "-m", "# b"]);

    env.cake_stdin(
        &d,
        &["add", "a", "--todo", "-m", "-", "--due", "2026-10-30", "--prio", "1", "--blocked-by", "b"],
        "# from stdin\n\nbody\n",
    );
    let a = read_item(&d, "a");
    assert!(a.contains("blocked_by: [\"[[b]]\"]\n"), "{}", a);
    assert!(a.contains("due: 2026-10-30\n") && a.contains("prio: 1\n") && a.contains("owner: "), "{}", a);
    assert!(a.ends_with("---\n# from stdin\n\nbody\n"), "{}", a);

    assert!(a.contains("status: task\n"), "{}", a);

    env.cake_ok(&d, &["add", "n", "-m", "# a note"]);
    assert!(read_item(&d, "n").contains("status: inbox\n"), "default is the inbox");

    env.cake_ok(&d, &["task", "n"]);
    assert!(read_item(&d, "n").contains("status: task\n"), "sorted as a task");
    env.cake_ok(&d, &["note", "n"]);
    assert!(!read_item(&d, "n").contains("status:"), "a note has no status");
}

#[test]
fn add_rejects_bad_input_without_writing() {
    let env = Env::new();
    let d = env.plain_store();
    assert!(env.cake_err(&d, &["add", "x"]).contains("-m TEXT"));
    assert!(env.cake_err(&d, &["add", "x", "-m", "x", "--prio", "0"]).contains("prio"));
    assert!(env.cake_err(&d, &["add", "x", "-m", "x", "--due", "soon"]).contains("due"));
    assert!(env.cake_err(&d, &["add", "x", "-m", "x", "--blocked-by", "nope"]).contains("nope not found"));
    assert!(!d.join(".cake/items/x.md").exists());
}

#[test]
fn mv_reparents_refuses_cycles_and_detaches() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "-m", "# a"]);
    env.cake_ok(&d, &["add", "b", "-m", "# b"]);
    env.cake_ok(&d, &["add", "c", "-p", "a", "-m", "# c"]);

    assert!(d.join(".cake/items/a/c.md").is_file());
    env.cake_ok(&d, &["mv", "c", "b"]);
    assert!(read_item(&d, "c").contains("parent: \"[[b]]\"\n"));
    assert!(d.join(".cake/items/b/c.md").is_file());
    assert!(!d.join(".cake/items/a").exists());
    assert!(env.cake_err(&d, &["mv", "b", "c"]).contains("cycle"));
    env.cake_ok(&d, &["mv", "c", "-"]);
    assert!(!read_item(&d, "c").contains("parent:"));
    assert!(d.join(".cake/items/c.md").is_file());
}

#[test]
fn add_without_an_id_gets_a_random_one() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "-m", "# Fix the merge driver for sync conflicts"]);
    let ids = json_ids(&env, &d, &["ls"]);
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].len(), 6);
    assert!(ids[0].chars().all(|c| c.is_ascii_lowercase()));
    assert!(env.cake_err(&d, &["add", "a/b", "-m", "x"]).contains("not a valid id"));
}

#[test]
fn comments_and_notes_go_under_the_log_heading() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "w", "--task", "-m", "# Work\n\nWhy: x"]);
    env.cake_ok(&d, &["review", "w", "-m", "changed: a\ntry: b"]);
    env.cake_ok(&d, &["edit", "w", "--comment", "more"]);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let body = read_item(&d, "w");
    let want = format!("Why: x\n\n## Log\n- {t} changed: a\n  try: b\n- {t} comment (", t = today);
    assert!(body.contains(&want), "{}", body);
    assert_eq!(body.matches("## Log").count(), 1);
}

#[test]
fn commit_hashes_are_added_once_and_removed_with_a_tilde() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "w", "--task", "-m", "# Work"]);
    env.cake_ok(&d, &["edit", "w", "--commit", "aaa,bbb,aaa"]);
    env.cake_ok(&d, &["edit", "w", "--commit", "~aaa,ccc"]);
    let item = read_item(&d, "w");
    assert!(item.contains("bbb") && item.contains("ccc") && !item.contains("aaa"), "{}", item);
}

#[test]
fn free_fields_are_set_added_unset_and_selected() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "w", "--task", "-m", "# Work"]);
    env.cake_ok(&d, &["add", "v", "--task", "-m", "# Other"]);
    env.cake_ok(&d, &["edit", "w", "--set", "venue=SC26", "--add", "tokens_in=100", "--add", "session=s1"]);
    env.cake_ok(&d, &["edit", "w", "--add", "tokens_in=50", "--add", "session=s2", "--set", "draft=true"]);
    let item = read_item(&d, "w");
    assert!(item.contains("venue: SC26") && item.contains("tokens_in: 150") && item.contains("- s2") && item.contains("draft: true"), "{}", item);
    assert_eq!(json_ids(&env, &d, &["ls", "--where", "session=s1"]), vec!["w"]);
    assert_eq!(json_ids(&env, &d, &["ls", "--where", "tokens_in=150", "--has", "venue"]), vec!["w"]);
    assert_eq!(json_ids(&env, &d, &["ls", "--has", "nope"]), Vec::<String>::new());
    assert!(env.cake_err(&d, &["edit", "w", "--add", "venue=x"]).contains("neither a number nor a list"));
    assert!(env.cake_err(&d, &["edit", "w", "--set", "status=done"]).contains("own option"));
    env.cake_ok(&d, &["edit", "w", "--unset", "venue"]);
    assert!(!read_item(&d, "w").contains("venue"));
    let show = env.cake_ok(&d, &["show", "w", "--json"]);
    assert!(show.contains("\"fields\"") && show.contains("\"tokens_in\":150"), "{}", show);
}

#[test]
fn store_config_types_fields_and_derives_new_ones() {
    let env = Env::new();
    let d = env.plain_store();
    std::fs::write(
        d.join(".cake/config.hjson"),
        r#"{ fields: {
            tokens_in: { type: "number" }
            sessions_seen: { type: "list" }
            wh: { derive: "tokens_in * 0.5 + tokens_out" }
            co2: { derive: "wh * 2" }
            broken: { derive: "1 +" }
        } }"#,
    )
    .unwrap();
    env.cake_ok(&d, &["add", "w", "--task", "-m", "# Work"]);
    assert!(env.cake_err(&d, &["edit", "w", "--set", "tokens_in=lots"]).contains("is a number"));
    assert!(env.cake_err(&d, &["edit", "w", "--set", "wh=3"]).contains("derived"));
    env.cake_ok(&d, &["edit", "w", "--add", "tokens_in=10", "--add", "tokens_out=1", "--add", "sessions_seen=7"]);
    assert!(read_item(&d, "w").contains("sessions_seen:\n- 7"), "{}", read_item(&d, "w"));
    let out = env.cake(&d, &["show", "w", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let f = &v["items"][0]["fields"];
    assert_eq!(f["wh"], serde_json::json!(6.0));
    assert_eq!(f["co2"], serde_json::json!(12.0));
    assert_eq!(f["broken"], "?");
    assert!(String::from_utf8_lossy(&out.stderr).contains("field broken"));
    assert!(!read_item(&d, "w").contains("wh:"), "derived values are not stored");
}

#[test]
fn log_add_appends_a_line_to_the_session_log() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["log", "add", "--start", "1763460000", "--end", "2025-11-18T11:00:00+01:00", "--who", "claude-code", "--kind", "agent", "--session", "s1", "--item", "w"]);
    assert!(env.cake_err(&d, &["log", "add", "--start", "10", "--end", "5"]).contains("before"));
    let logs: Vec<_> = std::fs::read_dir(d.join(".cake/log")).unwrap().flatten().collect();
    let text = std::fs::read_to_string(logs[0].path()).unwrap();
    assert!(text.contains("\"kind\":\"agent\"") && text.contains("\"session\":\"s1\"") && text.contains("\"item\":\"w\""), "{}", text);
}

#[test]
fn asks_block_work_until_answered_with_done_m() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "work", "--todo", "-m", "# Work"]);
    env.cake_ok(&d, &["add", "ask-db", "--todo", "-p", "work", "-t", "ask", "-m", "# Which db?\n\n- a) sqlite\n- b) files"]);
    env.cake_ok(&d, &["edit", "work", "--blocked-by", "ask-db"]);
    assert_eq!(json_ids(&env, &d, &["ready", "-t", "~ask"]), Vec::<String>::new());
    assert_eq!(json_ids(&env, &d, &["ready", "-t", "ask"]), vec!["ask-db"]);

    env.cake_ok(&d, &["done", "ask-db", "-m", "b, keep it plain"]);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    assert!(read_item(&d, "ask-db").ends_with(&format!("- b) files\n\n## Log\n- {} b, keep it plain\n", today)));
    assert_eq!(json_ids(&env, &d, &["ready", "-t", "~ask"]), vec!["work"]);
}

#[test]
fn ready_orders_by_score_deadline_before_prio() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "prio", "--todo", "--prio", "1", "-m", "# prio"]);
    env.cake_ok(&d, &["add", "late", "--todo", "--deadline", "2000-01-01", "-m", "# late"]);
    env.cake_ok(&d, &["add", "plain", "--todo", "-m", "# plain"]);
    env.cake_ok(&d, &["add", "key", "--todo", "-m", "# key"]);
    env.cake_ok(&d, &["add", "w1", "--todo", "--blocked-by", "key", "-m", "# w1"]);
    env.cake_ok(&d, &["add", "w2", "--todo", "--blocked-by", "w1", "-m", "# w2"]);
    env.cake_ok(&d, &["add", "w3", "--todo", "--blocked-by", "w1", "-m", "# w3"]);
    env.cake_ok(&d, &["add", "w4", "--todo", "--blocked-by", "w1", "-m", "# w4"]);
    assert_eq!(json_ids(&env, &d, &["ready"]), vec!["late", "key", "prio", "plain"]);
    assert!(read_item(&d, "late").contains("deadline: 2000-01-01\n"));
    env.cake_ok(&d, &["edit", "late", "--deadline", "-"]);
    assert!(!read_item(&d, "late").contains("deadline"));
    assert!(env.cake_err(&d, &["edit", "late", "--deadline", "soon"]).contains("deadline: 'soon' is no date"));
    env.cake_ok(&d, &["edit", "late", "--due", "+3d", "--deadline", "fri"]);
    let item = read_item(&d, "late");
    assert!(item.contains("due: 20") && item.contains("deadline: 20"), "stored as dates: {}", item);
}

#[test]
fn init_links_more_dirs_to_an_existing_store_with_a_default_goal() {
    let env = Env::new();
    let (phd, paper, gfs) = (env.path("phd"), env.path("paper"), env.path("gekkofs"));
    std::fs::create_dir_all(gfs.join("src")).unwrap();
    std::fs::create_dir(&paper).unwrap();
    std::fs::create_dir(&phd).unwrap();
    let st = phd.to_str().unwrap();
    assert!(env.cake_err(&paper, &["--store", st, "init"]).contains("No store at"), "--store only links");
    env.cake_ok(&phd, &["init"]);
    env.cake_ok(&paper, &["--store", st, "init"]);
    assert!(env.cake_err(&phd.join(".cake"), &["--store", st, "init"]).contains("already"));
    assert!(env.cake_err(&gfs, &["--store", st, "init", "--parent", "gekkofs"]).contains("not found"));
    env.cake_ok(&paper, &["add", "gekkofs", "-m", "# GekkoFS"]);
    env.cake_ok(&gfs, &["--store", &format!("{}/.cake", st), "init", "--parent", "gekkofs"]);
    let list = std::fs::read_to_string(env.path("config/cake/stores.json")).unwrap();
    assert!(list.contains("\"parent\": \"gekkofs\""), "{}", list);
    env.cake_ok(&gfs.join("src"), &["add", "x", "-m", "# X"]);
    assert!(phd.join(".cake/items/gekkofs/x.md").is_file(), "the linked dir finds the store and its goal");
    env.cake_ok(&paper, &["rename", "gekkofs", "gfs"]);
    let list = std::fs::read_to_string(env.path("config/cake/stores.json")).unwrap();
    assert!(list.contains("\"parent\": \"gfs\""), "{}", list);
    assert!(env.cake_err(&paper, &["init", "--parent", "gfs"]).contains("--store"));
}

#[test]
fn captures_in_a_linked_dir_land_under_its_goal() {
    let env = Env::new();
    let (home, gfs) = (env.path("phd"), env.path("gekkofs"));
    std::fs::create_dir_all(gfs.join("src")).unwrap();
    std::fs::create_dir(&home).unwrap();
    env.cake_ok(&home, &["init"]);
    let store = home.join(".cake");
    let st = home.to_str().unwrap();
    env.cake_ok(&home, &["add", "gekkofs", "--note", "-m", "# GekkoFS"]);
    env.cake_ok(&gfs, &["--store", st, "init", "--parent", "gekkofs"]);
    env.cake_ok(&gfs.join("src"), &["add", "a", "-m", "# A"]);
    assert!(store.join("items/gekkofs/a.md").is_file(), "under the goal");
    env.cake_ok(&gfs, &["add", "b", "-p", "-", "-m", "# B"]);
    assert!(store.join("items/b.md").is_file(), "-p - is the top level");
    env.cake_ok(&home, &["add", "c", "-m", "# C"]);
    assert!(store.join("items/c.md").is_file(), "the store's own dir has no goal");
    env.cake_ok(&gfs, &["add", "d", "-p", "c", "-m", "# D"]);
    assert!(store.join("items/c/d.md").is_file(), "-p wins");
    env.cake_ok(&gfs, &["-g", "init"]);
    env.cake_ok(&gfs, &["-g", "add", "e", "-m", "# E"]);
    assert!(!store.join("items/gekkofs/e.md").exists(), "-g ignores the goal");
    env.cake_ok(&home, &["rm", "gekkofs", "a"]);
    let out = env.cake(&gfs, &["add", "f", "-m", "# F"]);
    assert!(out.status.success() && store.join("items/f.md").is_file());
    assert!(String::from_utf8_lossy(&out.stderr).contains("is gone"));
}

#[test]
fn a_linked_dir_sees_only_its_goal_unless_wide() {
    let env = Env::new();
    let (home, gfs) = (env.path("phd"), env.path("gekkofs"));
    std::fs::create_dir_all(&gfs).unwrap();
    std::fs::create_dir(&home).unwrap();
    env.cake_ok(&home, &["init"]);
    let st = home.to_str().unwrap();
    env.cake_ok(&home, &["add", "gekkofs", "--note", "-m", "# GekkoFS"]);
    env.cake_ok(&home, &["add", "paper", "--note", "-m", "# Paper"]);
    env.cake_ok(&home, &["add", "g1", "--task", "-p", "gekkofs", "-m", "# G1"]);
    env.cake_ok(&home, &["add", "p1", "--task", "-p", "paper", "-m", "# P1"]);
    env.cake_ok(&gfs, &["--store", st, "init", "--parent", "gekkofs"]);
    let mut ids = json_ids(&env, &gfs, &["ls"]);
    ids.sort();
    assert_eq!(ids, vec!["g1", "gekkofs"]);
    assert_eq!(json_ids(&env, &gfs, &["ls", "--ready"]), vec!["g1"]);
    assert_eq!(json_ids(&env, &gfs, &["ls", "--wide", "--ready"]).len(), 2);
    assert!(json_ids(&env, &gfs, &["ls", "-p", "paper"]).contains(&"p1".to_string()), "-p picks another subtree");
    assert_eq!(json_ids(&env, &home, &["ls"]).len(), 4, "the store's own dir sees all");
}

#[test]
fn a_linked_store_is_found_from_its_dirs_and_subtrees_move_between_stores() {
    let env = Env::new();
    let (paper, home) = (env.path("paper"), env.path("stores/paper"));
    std::fs::create_dir(&paper).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    env.cake_ok(&home, &["init"]);
    let store = home.join(".cake");
    env.cake_ok(&paper, &["--store", home.to_str().unwrap(), "init"]);
    env.cake_ok(&paper.join(""), &["add", "outline", "-m", "# Outline"]);
    assert!(store.join("items/outline.md").is_file(), "found via the dirs of stores.json");

    let d = env.plain_store();
    env.cake_ok(&d, &["add", "idea", "-m", "# Idea"]);
    env.cake_ok(&d, &["add", "sub", "-p", "idea", "-m", "# Sub"]);
    let list = std::fs::read_to_string(env.path("config/cake/stores.json")).unwrap();
    assert!(list.contains("\"p\"") && list.contains("\"paper\""), "{}", list);

    env.cake_ok(&d, &["mv", "idea", "--to-store", "paper"]);
    assert!(store.join("items/idea/sub.md").is_file());
    assert!(!d.join(".cake/items/idea.md").exists() && !d.join(".cake/items/idea").exists());

    env.cake_ok(&paper, &["mv", "idea", "--to-store", d.to_str().unwrap()]);
    assert!(d.join(".cake/items/idea/sub.md").is_file(), "a path names the dir of the store");
    assert!(env.cake_err(&paper, &["mv", "outline", "--to-store", "nowhere"]).contains("not a store"));
    env.cake_ok(&d, &["add", "outline", "-m", "# Outline"]);
    assert!(env.cake_err(&paper, &["mv", "outline", "--to-store", "p"]).contains("already exists"));
}

#[test]
fn store_and_global_flags_work_after_the_command() {
    let env = Env::new();
    let d = env.plain_store();
    let help = env.cake_ok(&d, &["init", "--help"]);
    assert!(help.contains("--store <DIR>") && help.contains("--global"), "{}", help);
    std::fs::write(d.join(".cake/config.hjson"), "{ aliases: { mine: \"ls -s child\" } }").unwrap();
    env.cake_ok(&d, &["add", "c", "--task", "-m", "# child"]);
    let here = env.path("here");
    std::fs::create_dir_all(&here).unwrap();
    env.cake_ok(&here, &["init", "--store", d.to_str().unwrap()]);
    assert_eq!(json_ids(&env, &here, &["ls"]), vec!["c"], "init --store links the dir");
    let other = env.path("other");
    std::fs::create_dir_all(&other).unwrap();
    assert_eq!(json_ids(&env, &other, &["mine", "--store", d.to_str().unwrap()]), vec!["c"], "the store's alias");
    env.cake_ok(&other, &["add", "g", "--note", "-g", "-m", "# global"]);
    assert_eq!(json_ids(&env, &other, &["ls", "-g"]), vec!["g"]);
}

#[test]
fn add_prints_the_parent_only_in_the_header() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "goal", "--note", "-m", "# goal"]);
    let out = env.cake(&d, &["add", "kid", "-p", "goal", "-m", "# kid"]);
    let (text, err) = (String::from_utf8(out.stdout.clone()).unwrap(), stderr(&out));
    assert!(text.starts_with("*kid*") && text.lines().next().unwrap().contains("parent goal"), "{}", text);
    assert!(!text.contains("kid → goal") && !err.contains("→"), "{} / {}", text, err);
}

#[test]
fn ascii_style_replaces_every_special_character() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "par", "--todo", "-m", "# parent"]);
    env.cake_ok(&d, &["add", "kid", "-p", "par", "-m", "# kid"]);
    env.cake_ok(&d, &["add", "end", "-p", "par", "--todo", "-m", "# end"]);
    env.cake_ok(&d, &["done", "end"]);
    let out = |style: &str| String::from_utf8(env.cake_env(&d, &["ls", "-A"], &[("CAKE_STYLE", style)]).stdout).unwrap();
    assert_eq!(out("ascii"), "o pa parent\n|- x en end\n\\- ? ki kid\n");
    assert_eq!(out("unicode"), "○ pa parent\n├─ ✓ en end\n└─ ◇ ki kid\n");
    let show = String::from_utf8(env.cake_env(&d, &["show", "par"], &[("CAKE_STYLE", "ascii")]).stdout).unwrap();
    assert!(show.is_ascii(), "{}", show);
}

#[test]
fn claude_code_adapter_gives_tokens_and_logs_through_the_cli() {
    let env = Env::new();
    let d = env.plain_store();
    // as skill/hooks/README.md says: cake reads Claude Code's session id once listed
    let cfg = env.path("config").join("cake/config.hjson");
    let text = std::fs::read_to_string(&cfg).unwrap().replace("session_env: [\"CAKE_SESSION\"]", "session_env: [\"CAKE_SESSION\", \"CLAUDE_CODE_SESSION_ID\"]");
    assert!(text.contains("CLAUDE_CODE_SESSION_ID"));
    std::fs::write(&cfg, text).unwrap();
    let s = [("AI_AGENT", "claude-code"), ("CLAUDE_CODE_SESSION_ID", "s1")];
    env.cake_env(&d, &["add", "work", "--todo", "-m", "# Work"], &s);
    env.cake_env(&d, &["start", "work"], &s);
    let t0 = chrono::Utc::now();
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let t1 = chrono::Utc::now();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    env.cake_env(&d, &["stop", "work"], &s);
    let fmt = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let transcript = env.path("t.jsonl");
    let answer = format!(
        "{{\"type\":\"assistant\",\"timestamp\":\"{}\",\"message\":{{\"id\":\"a\",\"usage\":{{\"input_tokens\":10,\"output_tokens\":7,\"cache_read_input_tokens\":3}}}}}}\n",
        fmt(t1)
    );
    let prompt = format!("{{\"type\":\"user\",\"timestamp\":\"{}\",\"message\":{{\"content\":\"hi\"}}}}\n", fmt(t0));
    std::fs::write(&transcript, format!("{}{}{}", prompt, answer, answer)).unwrap();

    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_cake")).parent().unwrap().to_path_buf();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skill/hooks/claude-code.py");
    let hook = format!("{{\"session_id\":\"s1\",\"transcript_path\":\"{}\",\"cwd\":\"{}\"}}", transcript.display(), d.display());
    let run = || {
        let mut child = std::process::Command::new("python3")
            .arg(&script)
            .env("PATH", &path)
            .env("XDG_CONFIG_HOME", env.path("config"))
            .env("XDG_DATA_HOME", env.path("data"))
            .env("XDG_STATE_HOME", env.path("state"))
            .env_remove("AI_AGENT")
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .env_remove("CAKE_STORE")
            .envs([("GIT_AUTHOR_NAME", "jul"), ("GIT_AUTHOR_EMAIL", "j@x"), ("GIT_COMMITTER_NAME", "jul"), ("GIT_COMMITTER_EMAIL", "j@x")])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), hook.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    };
    run();
    run(); // nothing new: nothing twice
    let item = read_item(&d, "work");
    assert!(item.contains("tokens_in: 10") && item.contains("tokens_out: 7") && item.contains("tokens_cache_read: 3"), "{}", item);
    let logs: Vec<_> = std::fs::read_dir(d.join(".cake/log")).unwrap().flatten().collect();
    let text: String = logs.iter().map(|l| std::fs::read_to_string(l.path()).unwrap()).collect();
    assert!(text.contains("\"kind\":\"chat\"") && text.contains("\"kind\":\"agent\"") && text.contains("\"item\":\"work\""), "{}", text);
}

#[test]
fn workflow_v2_inbox_task_question_review_and_parent() {
    let env = Env::new();
    let d = env.plain_store();
    let ai = [("AI_AGENT", "claude-code")];
    let ids = |args: &[&str]| json_ids(&env, &d, args);
    env.cake_ok(&d, &["add", "sync", "-m", "# Sync errors unclear"]);
    assert_eq!(ids(&["ls", "--status", "inbox"]), vec!["sync"]);
    env.cake_ok(&d, &["task", "sync"]);
    env.cake_ok(&d, &["edit", "sync", "--assignee", "ai"]);
    let item = read_item(&d, "sync");
    assert!(item.contains("status: task\n") && item.contains("assignee: ai\n") && item.contains("owner: "), "{}", item);

    // the agent splits: subtasks inherit the owner, a question blocks one
    env.cake_env(&d, &["add", "step", "--task", "-p", "sync", "--assignee", "claude-code", "-m", "# Name the step"], &ai);
    env.cake_env(&d, &["add", "hint", "--task", "-p", "sync", "--assignee", "claude-code", "-m", "# Hint per error"], &ai);
    env.cake_env(&d, &["add", "raw", "--task", "-p", "hint", "--assignee", "me", "-m", "# Raw message too?\n\n- a) yes\n- b) with -d"], &ai);
    env.cake_env(&d, &["edit", "hint", "--blocked-by", "raw"], &ai);
    assert!(read_item(&d, "step").contains("owner: "), "owner inherited");
    assert_eq!(ids(&["ready", "--assignee", "claude-code"]), vec!["step"], "parent waits, hint blocked");
    assert!(env.cake_err(&d, &["edit", "step", "--blocked-by", "sync"]).contains("deadlock") || env.cake_err(&d, &["edit", "step", "--blocked-by", "sync"]).contains("waits for it"));

    // step goes to review, its sibling continues once the question is answered
    env.cake_env(&d, &["review", "step", "-m", "named"], &ai);
    env.cake_ok(&d, &["done", "raw", "-m", "b) with -d"]);
    assert_eq!(ids(&["ready", "--assignee", "claude-code"]), vec!["hint"], "the answered question does not hold hint back");
    env.cake_ok(&d, &["edit", "step", "--comment", "shorter please"]);
    let step = read_item(&d, "step");
    assert!(step.contains("status: task\n") && step.contains("comment (") && step.contains("): shorter please\n"), "{}", step);

    // all tasks in it done: the parent is ready again, it does not close by itself
    env.cake_ok(&d, &["done", "step", "hint"]);
    assert!(read_item(&d, "sync").contains("status: task\n"), "{}", read_item(&d, "sync"));
    assert_eq!(ids(&["ready"]), vec!["sync"]);
    env.cake_ok(&d, &["note", "sync"]);
    assert!(!read_item(&d, "sync").contains("status:"));
}

#[test]
fn agents_see_their_tasks_and_stop_when_reviews_are_full() {
    let env = Env::new();
    let d = env.plain_store();
    let ai = [("AI_AGENT", "claude-code")];
    let agent_ready = || {
        let out = env.cake_env(&d, &["ready", "--json"], &ai);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    env.cake_ok(&d, &["add", "a", "--task", "--assignee", "ai", "-m", "# a"]);
    env.cake_ok(&d, &["add", "b", "--task", "--assignee", "claude-code", "-m", "# b"]);
    env.cake_ok(&d, &["add", "c", "--task", "--assignee", "me", "-m", "# c"]);
    env.cake_ok(&d, &["add", "r", "--task", "--assignee", "codex", "-m", "# r"]);
    env.cake_ok(&d, &["review", "r"]);
    assert_eq!(agent_ready(), vec!["a", "b"], "not the user's task");

    std::fs::write(d.join(".cake/config.hjson"), "{ max_review: 1 }").unwrap();
    assert!(agent_ready().is_empty());
    let out = env.cake_env(&d, &["start", "a", "--json"], &ai);
    assert!(String::from_utf8_lossy(&out.stdout).contains("waiting_for_review"));
    assert_eq!(json_ids(&env, &d, &["ready"]), vec!["a", "b", "c"], "the user still sees all ready work");

    std::fs::write(d.join(".cake/config.hjson"), "{ max_review: -1 }").unwrap();
    assert_eq!(agent_ready(), vec!["a", "b"]);

    // without a limit in the store the user's own one counts
    std::fs::write(d.join(".cake/config.hjson"), "{}").unwrap();
    assert_eq!(agent_ready(), vec!["a", "b"], "off by default");
    let user = env.path("config/cake/config.hjson");
    let text = std::fs::read_to_string(&user).unwrap();
    assert!(text.contains("max_review: -1"));
    std::fs::write(&user, text.replace("max_review: -1", "max_review: 1")).unwrap();
    assert!(agent_ready().is_empty());
    std::fs::write(d.join(".cake/config.hjson"), "{ max_review: 2 }").unwrap();
    assert_eq!(agent_ready(), vec!["a", "b"], "the store wins");
}

#[test]
fn ready_shows_your_own_your_agents_and_open_tasks() {
    let env = Env::new();
    let d = env.plain_store();
    std::fs::write(d.join(".cake/config.hjson"), "{ max_review: 1 }").unwrap();
    let (jul, anna) = ([("CAKE_AUTHOR", "jul")], [("CAKE_AUTHOR", "anna")]);
    let jul_ai = [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code")];
    let anna_ai = [("CAKE_AUTHOR", "anna"), ("AI_AGENT", "codex")];
    let run = |e: &[(&str, &str)], args: &[&str]| {
        let out = env.cake_env(&d, args, e);
        assert!(out.status.success(), "{:?}: {}", args, stderr(&out));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let ready = |e: &[(&str, &str)], more: &[&str]| {
        let v: serde_json::Value = serde_json::from_str(&run(e, &[&["ready", "--json"], more].concat())).unwrap();
        let mut ids: Vec<String> = v["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect();
        ids.sort();
        ids.join(" ")
    };
    run(&jul, &["add", "goal", "--note", "--owner", "me", "-m", "# goal"]);
    run(&jul, &["add", "jul-ai", "--task", "--assignee", "ai", "-m", "# j"]);
    run(&jul, &["add", "to-anna", "--task", "--assignee", "anna", "-m", "# t"]);
    run(&anna, &["add", "anna-ai", "--task", "--assignee", "ai", "-m", "# a"]);
    run(&anna, &["add", "below", "--task", "-p", "goal", "--assignee", "ai", "-m", "# b"]);
    run(&jul, &["add", "open", "--task", "--assignee", "ai", "--owner", "-", "-m", "# o"]);
    assert!(!read_item(&d, "open").contains("owner:"));

    assert_eq!(ready(&jul, &[]), "below jul-ai open");
    assert_eq!(ready(&jul_ai, &[]), "below jul-ai open");
    assert_eq!(ready(&anna, &[]), "anna-ai open to-anna");
    assert_eq!(ready(&anna_ai, &[]), "anna-ai open");
    assert_eq!(ready(&jul, &["-A"]), "anna-ai below jul-ai open to-anna");
    assert_eq!(ready(&jul, &["--assignee", "anna"]), "to-anna");
    assert!(run(&jul, &["ready"]).contains("2 more with others: cake ready -A"));

    // whoever starts an open task keeps it, also while it is paused
    run(&jul_ai, &["start", "open"]);
    assert!(read_item(&d, "open").contains("owner: jul\n"));
    assert_eq!(ready(&anna_ai, &[]), "anna-ai");
    assert_eq!(ready(&jul, &[]), "below jul-ai", "an agent works on it");
    run(&jul_ai, &["stop", "open"]);
    assert_eq!(ready(&anna_ai, &[]), "anna-ai");
    assert_eq!(ready(&jul, &[]), "below jul-ai open", "paused: your agents can go on");

    // started without an assignee: yours
    run(&anna, &["add", "free", "--task", "--owner", "-", "-m", "# f"]);
    assert_eq!(ready(&jul, &[]), "below free jul-ai open");
    run(&anna, &["start", "free"]);
    let free = read_item(&d, "free");
    assert!(free.contains("owner: anna\n") && free.contains("assignee: anna\n"), "{}", free);

    // only your own reviews stop your agents
    run(&anna, &["review", "anna-ai"]);
    assert_eq!(ready(&anna_ai, &[]), "");
    assert_eq!(ready(&jul_ai, &[]), "below jul-ai open");
}

#[test]
fn drop_archives_a_subtree_and_back_restores_it() {
    let env = Env::new();
    let d = env.plain_store();
    let items = d.join(".cake/items");
    env.cake_ok(&d, &["add", "plan", "--task", "-m", "# plan"]);
    env.cake_ok(&d, &["add", "open", "--task", "-p", "plan", "-m", "# open"]);
    env.cake_ok(&d, &["add", "ready", "--task", "--assignee", "ai", "-p", "plan", "-m", "# finished"]);
    env.cake_ok(&d, &["add", "know", "--note", "-p", "plan", "-m", "# know"]);
    env.cake_ok(&d, &["add", "other", "--task", "--blocked-by", "plan", "-m", "# other"]);
    env.cake_ok(&d, &["review", "ready"]);
    env.cake_ok(&d, &["start", "open"]);

    assert!(env.cake_err(&d, &["drop"]).contains("drop needs 1 argument"));
    let out = json_value(&env, &d, &["drop", "plan", "-m", "no longer needed"]);
    assert_eq!((out["items"][0]["status"].as_str(), out["items"][0]["archived"].as_bool()), (Some("dropped"), Some(true)));
    for f in ["plan", "plan/open", "plan/ready", "plan/know"] {
        assert!(items.join(format!("archive/{}.md", f)).is_file(), "{}", f);
    }
    assert!(read_item(&d, "plan").contains("no longer needed"));
    assert!(!read_item(&d, "open").contains("/\n"), "its timer stopped");
    assert_eq!(json_ids(&env, &d, &["ls"]), vec!["other"]);
    assert_eq!(json_ids(&env, &d, &["ready"]), vec!["other"], "a dropped item blocks nothing");
    let mut gone = json_ids(&env, &d, &["ls", "--archive", "--status", "dropped"]);
    gone.sort();
    assert_eq!(gone, vec!["know", "open", "plan", "ready"], "with what lies below");

    env.cake_ok(&d, &["archive", "--back", "plan"]);
    assert!(!items.join("archive").exists());
    assert!(read_item(&d, "ready").contains("status: review\n") && read_item(&d, "open").contains("status: task\n"));
    assert_eq!(json_ids(&env, &d, &["ls", "--paused"]), vec!["open"]);

    // reopened or made a note: only the item itself
    env.cake_ok(&d, &["drop", "plan"]);
    env.cake_ok(&d, &["reopen", "open"]);
    assert!(items.join("plan/open.md").is_file() && items.join("archive/plan/ready.md").is_file(), "with the plan above it");
    env.cake_ok(&d, &["drop", "other"]);
    env.cake_ok(&d, &["note", "other"]);
    assert!(items.join("other.md").is_file() && !read_item(&d, "other").contains("closed:"));
}

#[test]
fn stats_count_the_time_of_dropped_items() {
    let env = Env::new();
    let d = env.plain_store();
    let now = chrono_now();
    env.cake_ok(&d, &["add", "x", "--task", "-m", "# x"]);
    let file = d.join(".cake/items/x.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("owner:", &format!("time:\n  jul:\n    - {}/{}\nowner:", now.0, now.1), 1)).unwrap();
    env.cake_ok(&d, &["drop", "x"]);
    let out = env.cake_env(&d, &["stats", "--period", "year", "--json"], &[("CAKE_AUTHOR", "jul")]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["stores"][0]["stats"]["you"].as_i64().or(v["stores"][0]["stats"]["numbers"]["you"].as_i64()), Some(60), "{}", v);
}

/// a minute that ended two seconds ago
fn chrono_now() -> (String, String) {
    let end = chrono::Local::now() - chrono::Duration::seconds(2);
    let f = |t: chrono::DateTime<chrono::Local>| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    (f(end - chrono::Duration::seconds(60)), f(end))
}

#[test]
fn give_hands_an_item_over_and_stops_your_timers() {
    let env = Env::new();
    let d = env.plain_store();
    let (jul, ai) = ([("CAKE_AUTHOR", "jul")], [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code")]);
    for (e, args) in [(&jul[..], &["add", "x", "--task", "-m", "# x"][..]), (&jul, &["start", "x"]), (&ai, &["start", "x"]), (&jul, &["give", "x", "anna"])] {
        let out = env.cake_env(&d, args, e);
        assert!(out.status.success(), "{:?}: {}", args, stderr(&out));
    }
    let x = read_item(&d, "x");
    assert!(x.contains("owner: anna\n") && x.contains("assignee: anna\n") && !x.contains("/\n"), "{}", x);
    assert!(env.cake_err(&d, &["give", "x"]).contains("give needs 2 arguments"));
}

#[test]
fn only_the_work_of_others_needs_a_review() {
    let env = Env::new();
    let d = env.plain_store();
    let (jul, anna) = ([("CAKE_AUTHOR", "jul")], [("CAKE_AUTHOR", "anna")]);
    let ai = [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code")];
    let run = |e: &[(&str, &str)], args: &[&str]| {
        let out = env.cake_env(&d, args, e);
        assert!(out.status.success(), "{:?}: {}", args, stderr(&out));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let status = |id: &str, s: &str| assert!(read_item(&d, id).contains(&format!("status: {}\n", s)), "{}", read_item(&d, id));

    for id in ["own", "agents", "annas", "mixed"] {
        run(&jul, &["add", id, "--task", "-m", "# x"]);
    }
    run(&jul, &["start", "own"]);
    assert!(run(&jul, &["review", "own", "-m", "all in"]).contains("Your own work needs no review"));
    status("own", "done");
    assert!(read_item(&d, "own").contains("all in"));
    run(&ai, &["review", "agents"]);
    status("agents", "review");
    run(&anna, &["review", "annas"]);
    status("annas", "review");
    // an agent worked on it, whoever says it is finished
    run(&ai, &["start", "mixed"]);
    run(&jul, &["review", "mixed"]);
    status("mixed", "review");
}

#[test]
fn only_the_owner_closes_a_task_and_notes_cannot_be_done() {
    let env = Env::new();
    let d = env.plain_store();
    let (jul, anna) = ([("CAKE_AUTHOR", "jul")], [("CAKE_AUTHOR", "anna")]);
    let ai = [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code")];
    let run = |e: &[(&str, &str)], args: &[&str]| {
        let out = env.cake_env(&d, args, e);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), stderr(&out)))
    };
    let status = |id: &str, s: &str| assert!(read_item(&d, id).contains(&format!("status: {}\n", s)), "{}", read_item(&d, id));
    for id in ["a", "b", "plan"] {
        run(&jul, &["add", id, "--task", "-m", "# x"]);
    }
    run(&jul, &["add", "step", "--task", "-p", "plan", "-m", "# x"]);
    run(&jul, &["add", "free", "--task", "-m", "# x"]);
    run(&jul, &["edit", "free", "--owner", "-"]);

    let (ok, out) = run(&anna, &["done", "a", "-m", "all in"]);
    assert!(ok && out.contains("a waits for a review by jul: only the owner closes a task."), "{}", out);
    status("a", "review");
    assert!(read_item(&d, "a").contains("all in"));
    assert!(run(&anna, &["done", "a"]).0, "again: still in review");
    status("a", "review");
    assert!(run(&ai, &["done", "a"]).0, "an agent closes for its person");
    status("a", "done");
    assert!(run(&anna, &["done", "a"]).0);
    status("a", "done");
    assert!(run(&anna, &["done", "free"]).0, "nobody owns it");
    status("free", "done");

    // the owner is away: take it over
    run(&anna, &["give", "b", "anna"]);
    run(&anna, &["done", "b"]);
    status("b", "done");

    // a plan given to anna with a step of jul's stays open
    run(&jul, &["edit", "plan", "--owner", "anna"]);
    let (ok, out) = run(&anna, &["done", "plan", "step"]);
    assert!(!ok && out.contains("plan cannot be closed, tasks in it are open: step"), "{}", out);
    status("plan", "task");
    status("step", "task");

    run(&jul, &["add", "idea", "--note", "-m", "# idea"]);
    for cmd in ["done", "review"] {
        let (ok, out) = run(&jul, &[cmd, "idea"]);
        assert!(!ok && out.contains("idea is a note and cannot be done. Make it a task (cake task idea) or drop it (cake drop idea)."), "{}", out);
    }
    assert!(!read_item(&d, "idea").contains("status:"));
}

#[test]
fn only_the_owner_drops_removes_or_hands_over_a_task() {
    let env = Env::new();
    let d = env.plain_store();
    let (jul, anna) = ([("CAKE_AUTHOR", "jul")], [("CAKE_AUTHOR", "anna")]);
    let run = |e: &[(&str, &str)], args: &[&str]| {
        let out = env.cake_env(&d, args, e);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), stderr(&out)))
    };
    for id in ["a", "b", "c", "plan"] {
        run(&jul, &["add", id, "--task", "-m", "# x"]);
    }
    run(&jul, &["add", "step", "--task", "-p", "plan", "-m", "# x"]);
    run(&anna, &["add", "own", "--task", "-m", "# x"]);

    // drop: someone else's task is taken over first
    let (ok, out) = run(&anna, &["drop", "a", "-m", "not needed"]);
    assert!(!ok && out.contains("Nothing dropped: a belongs to jul. Ask jul, or take it over first: cake give a me."), "{}", out);
    assert!(read_item(&d, "a").contains("status: task\n") && !read_item(&d, "a").contains("closed:"));
    run(&anna, &["give", "a", "me"]);
    assert!(run(&anna, &["drop", "a", "-m", "not needed"]).0, "hers now");
    let a = read_item(&d, "a");
    assert!(a.contains("closed:") && a.contains("owner jul → anna (anna)"), "{}", a);
    // a tree with someone else's task in it too
    run(&jul, &["edit", "plan", "--owner", "anna", "--assignee", "anna"]);
    let (ok, out) = run(&anna, &["drop", "plan"]);
    assert!(!ok && out.contains("Nothing dropped: tasks of others are in plan: step (jul). Ask them, or take each over first: cake give step me."), "{}", out);
    assert!(!read_item(&d, "plan").contains("closed:"));
    assert!(run(&anna, &["drop", "own"]).0, "her own");

    // rm: only your own items and ones nobody owns
    let (ok, out) = run(&anna, &["rm", "b"]);
    assert!(!ok && out.contains("b belongs to jul, nothing removed. Drop it instead: cake drop b -m WHY."), "{}", out);
    run(&jul, &["edit", "c", "--owner", "-"]);
    assert!(run(&anna, &["rm", "c"]).0, "nobody owns it");

    // the owner: only its owner changes it, cake give is open and logged
    let (ok, out) = run(&anna, &["edit", "b", "--owner", "anna"]);
    assert!(!ok && out.contains("Only jul changes the owner of b. To take it over: cake give b me."), "{}", out);
    assert!(read_item(&d, "b").contains("owner: jul\n"));
    assert!(run(&anna, &["give", "b", "me"]).0);
    let b = read_item(&d, "b");
    assert!(b.contains("owner: anna\n") && b.contains("owner jul → anna (anna)"), "{}", b);
    assert!(run(&anna, &["edit", "b", "--owner", "jul"]).0, "the owner hands it on");
}

#[test]
fn a_note_comes_back_to_the_inbox_on_its_due_date() {
    let env = Env::new();
    let d = env.plain_store();
    let inbox = || {
        let mut v = json_ids(&env, &d, &["inbox"]);
        v.sort();
        v
    };
    for (id, due) in [("now", "today"), ("old", "2020-01-01"), ("later", "tomorrow"), ("again", "2020-01-01"), ("run", "today"), ("gone", "today")] {
        env.cake_ok(&d, &["add", id, "--note", "--due", due, "-m", "# x"]);
    }
    assert_eq!(inbox(), ["again", "gone", "now", "old", "run"]);
    assert_eq!(json_ids(&env, &d, &["ls", "--status", "note"]), ["later"]);
    assert!(!read_item(&d, "now").contains("status:"), "nothing written by coming back");

    // sorting it removes the date
    env.cake_ok(&d, &["task", "now"]);
    env.cake_ok(&d, &["note", "old"]);
    env.cake_ok(&d, &["start", "run"]);
    env.cake_ok(&d, &["drop", "gone"]);
    for id in ["now", "old", "run"] {
        assert!(!read_item(&d, id).contains("due:"), "{}", read_item(&d, id));
    }
    env.cake_ok(&d, &["edit", "again", "--due", "+3d"]);
    assert!(inbox().is_empty());
    // a note that would come back early keeps its date, a task too
    env.cake_ok(&d, &["task", "later"]);
    assert!(read_item(&d, "later").contains("due:"));
    env.cake_ok(&d, &["add", "t", "--task", "--due", "today", "-m", "# t"]);
    env.cake_ok(&d, &["review", "t"]);
    assert!(read_item(&d, "t").contains("due:"));
}

#[test]
fn start_names_what_a_task_waits_for() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "q", "--task", "-m", "# q"]);
    env.cake_ok(&d, &["add", "x", "--task", "--blocked-by", "q", "-m", "# x"]);
    let out = env.cake_ok(&d, &["start", "x"]);
    assert!(out.contains("x waits for q.") && out.contains("1 started."), "{}", out);
    env.cake_ok(&d, &["done", "q"]);
    env.cake_ok(&d, &["stop", "x"]);
    assert!(!env.cake_ok(&d, &["start", "x"]).contains("waits for"));
}

#[test]
fn a_task_stays_open_while_a_task_in_it_is_open() {
    let env = Env::new();
    let d = env.plain_store();
    let status = |id: &str, s: &str| assert!(read_item(&d, id).contains(&format!("status: {}\n", s)), "{}", read_item(&d, id));
    let ready = || json_ids(&env, &d, &["ready"]);

    // a task counts through notes, an inbox item and a note do not
    env.cake_ok(&d, &["add", "plan", "--task", "-m", "# plan"]);
    env.cake_ok(&d, &["add", "idea", "-p", "plan", "-m", "# idea"]);
    env.cake_ok(&d, &["add", "doc", "--note", "-p", "plan", "-m", "# doc"]);
    assert_eq!(ready(), vec!["plan"]);
    env.cake_ok(&d, &["add", "step", "--task", "-p", "doc", "-m", "# step"]);
    assert_eq!(ready(), vec!["step"]);
    for args in [["done", "plan"], ["review", "plan"]] {
        assert!(env.cake_err(&d, &args).contains("plan cannot be closed, tasks in it are open: step"));
    }
    status("plan", "task");

    // the last one closed: ready again, not closed
    env.cake_ok(&d, &["done", "step"]);
    status("plan", "task");
    assert_eq!(ready(), vec!["plan"]);
    env.cake_ok(&d, &["done", "plan"]);
    status("plan", "done");

    // a task opened again, sorted from the inbox, added or moved in opens it
    let reopens = |args: &[&str], step: &str| {
        let out = env.cake_ok(&d, args);
        assert!(out.contains(&format!("plan is open again: {} in it is open.", step)), "{:?}: {}", args, out);
        status("plan", "task");
        env.cake_ok(&d, &["done", "plan", step]);
        status("plan", "done");
    };
    reopens(&["reopen", "step"], "step");
    reopens(&["task", "idea"], "idea");
    reopens(&["add", "new", "--task", "-p", "doc", "-m", "# new"], "new");
    env.cake_ok(&d, &["add", "box", "--note", "-m", "# box"]);
    env.cake_ok(&d, &["add", "deep", "--task", "-p", "box", "-m", "# deep"]);
    reopens(&["edit", "box", "--parent", "plan"], "deep");

    // a dropped task is out of the way, drop takes the whole tree
    env.cake_ok(&d, &["reopen", "step"]);
    env.cake_ok(&d, &["drop", "step"]);
    env.cake_ok(&d, &["done", "plan"]);
    env.cake_ok(&d, &["reopen", "deep"]);
    env.cake_ok(&d, &["drop", "plan"]);
    assert!(json_ids(&env, &d, &["ls"]).is_empty());
}

#[test]
fn assignees_are_checked_against_the_store_config() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "t", "--task", "-m", "# t"]);
    env.cake_ok(&d, &["edit", "t", "--assignee", "anyone"]);
    std::fs::write(d.join(".cake/config.hjson"), "{ people: [\"bob\"], agents: [\"local\"] }").unwrap();
    assert!(env.cake_err(&d, &["edit", "t", "--assignee", "anyone"]).contains("unknown assignee 'anyone'"));
    // someone who used the store needs no entry
    assert!(env.cake_env(&d, &["add", "x", "--task", "-m", "# x"], &[("CAKE_AUTHOR", "anna")]).status.success());
    env.cake_ok(&d, &["edit", "t", "--assignee", "anna"]);
    env.cake_ok(&d, &["edit", "t", "--assignee", "local"]);
    env.cake_ok(&d, &["edit", "t", "--assignee", "-"]);
    assert!(!read_item(&d, "t").contains("assignee:"));
}

#[test]
fn ls_filters_by_text_status_and_blockers() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "aaa", "--todo", "-m", "# Worktree sync"]);
    env.cake_ok(&d, &["add", "bbb", "-m", "# Design notes"]);
    env.cake_ok(&d, &["add", "ccc", "--todo", "--blocked-by", "aaa", "-m", "# TUI"]);
    env.cake_ok(&d, &["add", "ddd", "-m", "# old"]);
    env.cake_ok(&d, &["done", "ddd"]);

    let ids = |args: &[&str]| json_ids(&env, &d, args);
    assert_eq!(ids(&["ls", "-s", "WORKTREE"]), vec!["aaa"]);
    assert_eq!(ids(&["ls", "--status", "inbox"]), vec!["bbb"]);
    assert_eq!(ids(&["ls", "--status", "done"]), vec!["ddd"]);
    assert_eq!(ids(&["ls", "--ready"]), vec!["aaa"]);
    assert_eq!(ids(&["ls", "--blocked"]), vec!["ccc"]);
    assert!(env.cake_err(&d, &["ls", "--status", "closed"]).contains("unknown status"));
}

#[test]
fn block_unblock_and_ready() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "aaa", "--todo", "--prio", "2", "-m", "# a"]);
    env.cake_ok(&d, &["add", "bbb", "--todo", "--prio", "1", "-m", "# b"]);
    env.cake_ok(&d, &["add", "ccc", "--todo", "-m", "# c"]);
    env.cake_ok(&d, &["add", "nnn", "-m", "# a note"]);

    env.cake_ok(&d, &["edit", "ccc", "--blocked-by", "aaa,bbb"]);
    assert!(read_item(&d, "ccc").contains("blocked_by: [\"[[aaa]]\", \"[[bbb]]\"]\n"));
    assert!(env.cake_err(&d, &["edit", "aaa", "--blocked-by", "ccc"]).contains("cycle"));

    assert_eq!(json_ids(&env, &d, &["ready"]), vec!["aaa", "bbb"], "prio 2 first, no blocked, no notes");

    env.cake_ok(&d, &["done", "aaa"]);
    env.cake_ok(&d, &["edit", "ccc", "--blocked-by", "~bbb"]);
    assert!(json_ids(&env, &d, &["ready"]).contains(&"ccc".to_string()));
}

#[test]
fn show_takes_an_id_or_a_file() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "aaa", "-m", "# item title"]);
    std::fs::write(d.join("README.md"), "# readme title\n").unwrap();

    assert!(env.cake_ok(&d, &["show", "aaa"]).contains("item title"));
    assert!(env.cake_ok(&d, &["show", "README.md"]).contains("readme title"));
    assert!(env.cake_err(&d, &["show", "nope"]).contains("no item id or file"));
}

#[test]
fn help_exits_zero_and_usage_errors_fail() {
    let env = Env::new();
    let d = env.plain_store();
    assert!(env.cake_ok(&d, &["--help"]).contains("Usage: cake"));
    assert!(env.cake_ok(&d, &["help", "add"]).contains("--todo"));
    assert!(env.cake_err(&d, &["bogus"]).contains("unrecognized subcommand"));
}

#[test]
fn by_records_the_creator_and_agents_tag_commits() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);

    let out = env.cake_env(&a, &["add", "mine", "-m", "# mine"], &[("CAKE_AUTHOR", "jul")]);
    assert!(out.status.success());
    let out = env.cake_env(&a, &["add", "ai", "-m", "# ai"], &[("AI_AGENT", "claude-code_2-1-308_agent")]);
    assert!(out.status.success());
    let out = env.cake_env(&a, &["done", "mine"], &[("AI_AGENT", "claude-code_x")]);
    assert!(out.status.success());

    assert!(read_item(&a, "mine").contains("\nby: jul\n"));
    assert!(read_item(&a, "ai").contains("\nby: claude-code\n"));
    let log = git(&a.join(".cake"), &["log", "--format=%s", "-3"]);
    assert_eq!(log, "cake done mine [claude-code]\ncake add ai -m # ai [claude-code]\ncake add mine -m # mine");

    let out = env.cake_ok(&a, &["ls", "--by", "claude-code"]);
    assert!(out.contains("ai") && !out.contains("mine"), "{}", out);
    env.cake_ok(&a, &["add", "plain", "-m", "# x"]);
    assert!(read_item(&a, "plain").contains("\nby: "), "falls back to git user or $USER");
}

#[test]
fn edit_with_message_replaces_only_the_body() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "--todo", "-t", "x", "-m", "# old"]);
    env.cake_stdin(&d, &["edit", "a", "-m", "-"], "# new\n\nbody\n");
    let a = read_item(&d, "a");
    assert!(a.contains("status: task\ntags: [x]\n"), "{}", a);
    assert!(a.ends_with("---\n# new\n\nbody\n"), "{}", a);
    assert!(env.cake_err(&d, &["edit", "nope", "-m", "x"]).contains("not found"));
}

#[test]
fn higher_prio_comes_first() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "two", "--todo", "--prio", "2", "-m", "# two"]);
    env.cake_ok(&d, &["add", "ten", "--todo", "--prio", "10", "-m", "# ten"]);
    env.cake_ok(&d, &["add", "none", "--todo", "-m", "# none"]);
    assert_eq!(json_ids(&env, &d, &["ready"]), vec!["ten", "two", "none"]);
}

#[test]
fn edit_sets_and_clears_priority_and_due() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "a", "--todo", "-m", "# a"]);
    env.cake_ok(&d, &["edit", "a", "--prio", "1", "--due", "2026-10-30"]);
    let a = read_item(&d, "a");
    assert!(a.contains("due: 2026-10-30\n") && a.contains("prio: 1\n"), "{}", a);
    assert!(env.cake_err(&d, &["edit", "a", "--prio", "1", "--due", "soon"]).contains("due"));
    assert!(read_item(&d, "a").contains("prio: 1\n"), "nothing written on error");
    env.cake_ok(&d, &["edit", "a", "--prio", "0", "--due", "-"]);
    let a = read_item(&d, "a");
    assert!(!a.contains("prio:") && !a.contains("due:") && a.ends_with("# a"), "{}", a);
}

#[test]
fn parallel_commands_wait_for_the_lock_and_all_commit() {
    let env = Env::new();
    let a = env.repo("a");
    env.cake_ok(&a, &["init"]);
    for i in 0..20 {
        let (x, y) = (format!("a{}", i), format!("b{}", i));
        std::thread::scope(|s| {
            let t1 = s.spawn(|| env.cake(&a, &["add", &x, "--todo", "-m", "# x"]));
            let t2 = s.spawn(|| env.cake(&a, &["edit", "a0", "--tag", &format!("t{}", i)]));
            let t3 = s.spawn(|| env.cake(&a, &["add", &y, "--todo", "-m", "# y"]));
            for out in [t1.join().unwrap(), t3.join().unwrap()] {
                assert!(out.status.success(), "{}", stderr(&out));
            }
            let tag = t2.join().unwrap();
            assert!(tag.status.success() || i == 0, "{}", stderr(&tag)); // a0 may not exist yet
        });
    }
    let store = a.join(".cake");
    assert_eq!(git(&store, &["status", "--porcelain"]), "", "everything committed");
    assert_eq!(std::fs::read_dir(store.join("items")).unwrap().count(), 40);
    let a0 = read_item(&a, "a0");
    assert!((1..20).all(|i| a0.contains(&format!("t{}", i))), "no lost tag: {}", a0);
}

#[test]
fn agent_sessions_are_recorded_on_changed_items() {
    let env = Env::new();
    let d = env.plain_store();
    let run = |args: &[&str], s: &str| {
        let out = env.cake_env(&d, args, &[("CAKE_SESSION", s)]);
        assert!(out.status.success(), "{}", stderr(&out));
    };
    run(&["add", "x", "--todo", "-m", "# x"], "s1");
    run(&["edit", "x", "--tag", "a"], "s1");
    run(&["done", "x"], "s2");
    env.cake_ok(&d, &["edit", "x", "--tag", "b"]);
    assert!(read_item(&d, "x").contains("\nsessions: [s1, s2]\n"), "{}", read_item(&d, "x"));
}

#[test]
fn aliases_from_defaults_user_and_store_config() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "r", "--task", "--assignee", "codex", "-m", "# to review"]);
    env.cake_ok(&d, &["review", "r"]);
    env.cake_ok(&d, &["add", "i", "--note", "-m", "# idea"]);
    env.cake_ok(&d, &["add", "c", "-p", "i", "-m", "# child"]);

    let ids = |args: &[&str]| {
        let out = env.cake_ok(&d, args);
        ["r", "i", "c"]
            .into_iter()
            .filter(|id| out.lines().any(|l| l.split_whitespace().any(|w| w == *id)))
            .collect::<Vec<_>>()
    };
    for gone in ["check", "do", "todo"] {
        assert!(env.cake_err(&d, &[gone, "r"]).contains("unrecognized subcommand"), "{}", gone);
    }
    assert_eq!(ids(&["inbox"]), vec!["c"], "i is a note");

    let user = env.path("config/cake/config.hjson");
    let cfg = std::fs::read_to_string(&user).unwrap().replace("aliases: {}", "aliases: {mine: \"ls -s idea\"}");
    std::fs::write(&user, cfg).unwrap();
    assert_eq!(ids(&["mine"]), vec!["i", "c"], "ls shows children of matches");
    std::fs::write(d.join(".cake/config.hjson"), "{ aliases: { mine: \"ls -s child\" } }").unwrap();
    assert_eq!(ids(&["mine"]), vec!["c"], "store config wins");

    assert!(env.cake_ok(&d, &["--help"]).contains("mine     ls -s child"));
    assert_eq!(ids(&["--fields", "status", "mine"]), vec!["c"], "a global option's value is no command");
    std::fs::write(d.join(".cake/config.hjson"), "{ aliases: { ls: \"ls -s child\" } }").unwrap();
    assert_eq!(ids(&["ls"]), vec!["c"], "built-in overridden");
}

#[test]
fn status_shows_your_timers_others_ready_and_configured_tags() {
    let env = Env::new();
    let d = env.plain_store();
    let jul = [("CAKE_AUTHOR", "jul")];
    // an agent runs cake for jul: the user stays jul
    let agent = [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code_x")];
    let other = [("CAKE_AUTHOR", "bob")];
    let run = |args: &[&str], e: &[(&str, &str)]| {
        let out = env.cake_env(&d, args, e);
        assert!(out.status.success(), "{}", stderr(&out));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    assert_eq!(run(&["status"], &jul), "", "nothing to show");
    run(&["add", "ab", "--todo", "-m", "# a task with a rather long title"], &jul);
    run(&["add", "cd", "--todo", "-m", "# c"], &other);
    run(&["start", "ab"], &jul);
    run(&["start", "cd"], &other);
    run(&["add", "ef", "--todo", "-m", "# e"], &jul);
    run(&["add", "rv", "--task", "--assignee", "ai", "-m", "# r"], &other);
    run(&["review", "rv"], &other);
    assert_eq!(run(&["status"], &agent), "▶ ab a task with a rather lon… 0h00 · ▶ 1 others · ready 2 · review 1\n");

    let user = env.path("config/cake/config.hjson");
    let cfg = std::fs::read_to_string(&user).unwrap().replace(
        "status: [\"mine\", \"others\", \"ready\", \"today\", \"week\", \"streak\", \"review\"]",
        "status: [\"ready\", \"review\"]",
    );
    std::fs::write(&user, cfg).unwrap();
    assert_eq!(run(&["status"], &jul), "ready 2 · review 1\n");
    let json: serde_json::Value = serde_json::from_str(&run(&["status", "--json"], &jul)).unwrap();
    assert_eq!((json["user"].as_str(), json["others"].as_u64(), json["ready"].as_u64()), (Some("jul"), Some(1), Some(2)));
    assert_eq!(json["tags"]["review"], 1);
}

#[test]
fn ls_is_a_tree_and_hides_closed_items() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "p", "--todo", "-t", "x", "-m", "# parent"]);
    env.cake_ok(&d, &["add", "a", "--todo", "-p", "p", "--prio", "1", "-m", "# first"]);
    env.cake_ok(&d, &["add", "b", "-p", "p", "--note", "-m", "# note"]);
    env.cake_ok(&d, &["add", "c", "--todo", "-p", "a", "-m", "# deep"]);
    env.cake_ok(&d, &["add", "z", "--todo", "-m", "# closed"]);
    env.cake_ok(&d, &["done", "z"]);

    assert_eq!(
        env.cake_ok(&d, &["ls"]),
        "○ p parent #x\n├─ ○ a first\n│  └─ ○ c deep\n└─ · b note\n"
    );
    assert!(env.cake_ok(&d, &["ls", "-A"]).contains("✓ z closed"));
    assert_eq!(env.cake_ok(&d, &["ls", "-t", "x"]).lines().count(), 4, "children of matches");
    assert_eq!(env.cake_ok(&d, &["ls", "a"]), "○ a first\n└─ ○ c deep\n");
}

#[test]
fn show_has_a_meta_line_and_lists_children() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "t", "--todo", "-t", "x", "--prio", "1", "-m", "# task\n\n- bullet"]);
    env.cake_ok(&d, &["add", "n", "-p", "t", "-m", "# review note"]);
    let out = env.cake_ok(&d, &["show", "t"]);
    let first = out.lines().next().unwrap();
    assert!(first.starts_with("*t* · task · #x · by ") && first.contains(" · prio 1"), "{}", first);
    assert!(out.ends_with("- bullet\n\n◇ n review note\n"), "{}", out);
}

#[test]
fn piping_one_cake_command_into_another_does_not_deadlock() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "x", "-m", "# old"]);
    let bin = env!("CARGO_BIN_EXE_cake");
    for _ in 0..2 {
        // a deadlock fails the test after 5s instead of hanging it
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("(sleep 0.2; {b} show x --json) | jq -r .items[0].body | sed s/old/new/ | {b} edit x -m -", b = bin))
            .current_dir(&d)
            .env("XDG_CONFIG_HOME", env.path("config"))
            .env("XDG_DATA_HOME", env.path("data"))
            .env_remove("AI_AGENT")
            .env_remove("CAKE_SESSION")
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() > deadline {
                child.kill().ok();
                panic!("pipe deadlocked");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
    }
    assert!(read_item(&d, "x").contains("---\n# new"), "{}", read_item(&d, "x"));
}

#[test]
fn empty_content_is_refused() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "x", "-m", "# keep"]);
    assert!(env.cake_err(&d, &["edit", "x", "-m", "  "]).contains("Empty content"));
    assert!(env.cake_err(&d, &["add", "y", "-m", ""]).contains("Empty content"));
    assert!(read_item(&d, "x").ends_with("# keep"));
}

#[test]
fn id_prefixes_work_everywhere_and_ls_shows_short_ids() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "kmnpqr", "--todo", "-m", "# parent"]);
    env.cake_ok(&d, &["add", "abcdef", "--todo", "-p", "km", "-m", "# one"]);
    env.cake_ok(&d, &["add", "abxyzq", "--todo", "--blocked-by", "abc", "-m", "# two"]);
    // roots in creation order (ties by id): the two may fall into different seconds
    let ls = env.cake_ok(&d, &["ls"]);
    assert!(ls.contains("○ abx two\n") && ls.contains("○ km parent\n└─ ○ abc one\n") && ls.lines().count() == 3, "{}", ls);

    env.cake_ok(&d, &["done", "abc"]);
    env.cake_ok(&d, &["mv", "abx", "km"]);
    env.cake_ok(&d, &["edit", "km", "--blocked-by", "abx"]);
    assert!(read_item(&d, "abcdef").contains("status: done"));
    assert!(read_item(&d, "abxyzq").contains("parent: \"[[kmnpqr]]\""));
    assert!(read_item(&d, "kmnpqr").contains("blocked_by: [\"[[abxyzq]]\"]"));
    assert!(env.cake_ok(&d, &["show", "km"]).starts_with("*kmnpqr*"));

    let err = env.cake_err(&d, &["task", "ab"]);
    assert!(err.contains("ab matches abcdef, abxyzq"), "{}", err);
    let out = env.cake(&d, &["task", "ab", "--json"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"ambiguous_id\""));
}

#[test]
fn mine_selects_your_items_with_what_grew_under_them() {
    let env = Env::new();
    let d = env.plain_store();
    // the user is git user.name (or $USER); the agent only sets AI_AGENT
    let jul: [(&str, &str); 0] = [];
    let agent = [("AI_AGENT", "claude-code_x")];
    let run = |args: &[&str], e: &[(&str, &str)]| {
        let out = env.cake_env(&d, args, e);
        assert!(out.status.success(), "{}", stderr(&out));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    run(&["add", "id", "-m", "# idea"], &jul);
    run(&["add", "pl", "-p", "id", "-m", "# plan"], &agent);
    run(&["add", "dc", "-t", "doc", "-m", "# doc"], &agent);
    // the agent runs cake for jul: --mine still means jul's items
    assert_eq!(run(&["ls", "--mine"], &agent), "◇ id idea\n└─ ◇ pl plan\n");
}

#[test]
fn rename_by_prefix_keeps_tree_and_blockers() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "qwxyzk", "--todo", "-m", "# goal"]);
    env.cake_ok(&d, &["add", "kid", "--todo", "-p", "qw", "-m", "# kid"]);
    env.cake_ok(&d, &["add", "other", "--todo", "--blocked-by", "qw", "-m", "# other, see [[qwxyzk]]"]);
    env.cake_ok(&d, &["rename", "qw", "agents"]);
    assert!(env.cake_err(&d, &["rename", "agents", "kid"]).contains("already exists"));
    assert_eq!(env.cake_ok(&d, &["ls"]), "○ ag goal\n└─ ○ ki kid\n○ ot other, see [[agents]]\n");
    assert!(read_item(&d, "other").contains("[[agents]]"));
}

#[test]
fn archive_moves_old_closed_subtrees_and_show_still_finds_them() {
    let env = Env::new();
    let d = env.plain_store();
    let items = d.join(".cake/items");
    env.cake_ok(&d, &["add", "cli", "--note", "-m", "# cli"]);
    env.cake_ok(&d, &["add", "old", "--todo", "-p", "cli", "-m", "# old work"]);
    env.cake_ok(&d, &["add", "sub", "--todo", "-p", "old", "-m", "# sub"]);
    env.cake_ok(&d, &["add", "doc", "--note", "-p", "old", "-m", "# doc"]);
    env.cake_ok(&d, &["add", "mixed", "--todo", "-p", "cli", "-m", "# mixed"]);
    env.cake_ok(&d, &["add", "kid", "-p", "mixed", "-m", "# kid"]);
    env.cake_ok(&d, &["done", "sub", "old", "mixed"]);
    // closed just now: not older than 3 months
    assert_eq!(json_value(&env, &d, &["archive"])["archived"], serde_json::json!([]));
    // a closed parent with an inbox item in it stays; notes go along
    let dry = json_value(&env, &d, &["archive", "--older", "0d", "--dry-run"]);
    assert_eq!(dry["archived"], serde_json::json!(["doc", "old", "sub"]));
    assert!(items.join("cli/old.md").is_file());
    let out = json_value(&env, &d, &["archive", "--older", "0d"]);
    assert_eq!(out["archived"], serde_json::json!(["doc", "old", "sub"]));
    assert!(items.join("archive/cli/old.md").is_file());
    assert!(items.join("archive/cli/old/sub.md").is_file());
    assert!(!items.join("cli/old").exists());
    assert_eq!(env.cake_ok(&d, &["ls", "-A"]), "· cl cli\n└─ ✓ mi mixed\n   └─ ◇ ki kid\n");
    assert!(env.cake_ok(&d, &["ls", "--archive"]).contains("old work"));
    assert!(env.cake_ok(&d, &["show", "ol"]).contains("old work"));
    assert!(env.cake_err(&d, &["add", "old", "-m", "# again"]).contains("archive"));
    assert!(env.cake_err(&d, &["add", "archive", "-m", "# reserved"]).contains("reserved"));
    // opened again: back among the open items
    env.cake_ok(&d, &["set", "task", "old"]);
    assert!(items.join("cli/old.md").is_file());
    assert!(env.cake_ok(&d, &["ls"]).contains("old work"));
}

#[test]
fn estimate_round_trips_and_clears() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "work", "--todo", "--est", "2h30m", "-m", "# Work"]);
    assert!(read_item(&d, "work").contains("estimate: 2h30m"));
    assert_eq!(json_value(&env, &d, &["show", "work"])["items"][0]["estimate"], 9000);
    assert!(env.cake_ok(&d, &["show", "work"]).contains("est 2h30m"));
    assert!(env.cake_err(&d, &["edit", "work", "--est", "soon"]).contains("estimate"));
    env.cake_ok(&d, &["edit", "work", "--est", "-"]);
    assert!(!read_item(&d, "work").contains("estimate"));
}

#[test]
fn stats_sum_configured_formulas() {
    let env = Env::new();
    let d = env.plain_store();
    std::fs::create_dir_all(env.path("config/cake")).unwrap();
    std::fs::write(
        env.path("config/cake/config.hjson"),
        r#"{ stats: { sums: [ { name: "tokens", of: "tokens_in + tokens_out" }, { name: "double", of: "tokens * 2" } ] } }"#,
    )
    .unwrap();
    env.cake_ok(&d, &["add", "t", "--todo", "-m", "# task"]);
    env.cake_ok(&d, &["edit", "t", "--set", "tokens_in=11", "--set", "tokens_out=9"]);
    env.cake_ok(&d, &["done", "t"]);
    let v = json_value(&env, &d, &["stats", "--period", "week"]);
    let s = &v["stores"][0]["stats"];
    assert_eq!(s["sums"]["tokens"], 20.0);
    assert_eq!(s["sums"]["double"], 40.0);
    let table = env.cake_ok(&d, &["stats", "--period", "week"]);
    assert!(table.contains("tokens") && table.contains("double"), "{}", table);
}

#[test]
fn status_shows_the_week_and_the_streak() {
    let env = Env::new();
    let d = env.plain_store();
    let now = chrono::Local::now();
    let at = |days: i64, m: i64| (now - chrono::Duration::days(days) - chrono::Duration::minutes(m)).to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    // a minute of work today (also right after midnight) and yesterday
    let item = format!("---\nid: w\nstatus: task\ntime:\n  jul:\n    - {}/{}\n    - {}/{}\n---\n# Work\n", at(1, 2), at(1, 1), at(0, 1), at(0, 0));
    std::fs::write(d.join(".cake/items/w.md"), item).unwrap();
    let out = String::from_utf8_lossy(&env.cake_env(&d, &["status"], &[("CAKE_AUTHOR", "jul")]).stdout).to_string();
    assert!(out.contains("streak 2 d") && out.contains("week "), "{}", out);
}

#[test]
fn stats_count_done_items_per_item_and_period() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "g", "--note", "-m", "# area"]);
    env.cake_ok(&d, &["add", "sub", "--task", "-p", "g", "-m", "# subgoal"]);
    env.cake_ok(&d, &["add", "t", "--todo", "-p", "sub", "-m", "# task"]);
    env.cake_ok(&d, &["add", "top", "--task", "-m", "# alone"]);
    env.cake_ok(&d, &["done", "top"]);
    env.cake_ok(&d, &["done", "t"]);
    let v = json_value(&env, &d, &["stats", "--period", "week"]);
    let s = &v["stores"][0]["stats"];
    assert_eq!(v["period"], "week");
    assert_eq!(s["done"], 2);
    let mut ids: Vec<&str> = s["groups"].as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap()).collect();
    ids.sort();
    assert_eq!(ids, ["", "g"], "a top item without others counts as other");
    let v = json_value(&env, &d, &["stats", "-p", "g"]);
    let s = &v["stores"][0]["stats"];
    assert_eq!((s["done"].as_i64(), s["groups"][0]["id"].as_str()), (Some(1), Some("sub")), "subgoals stay visible");
    assert!(env.cake_err(&d, &["stats", "-p", "week"]).contains("--period week"));
    assert!(env.cake_err(&d, &["stats", "--period", "decade"]).contains("no period"));
    assert!(env.cake_ok(&d, &["stats"]).contains("streak 1 d"));
}

#[test]
fn commits_attach_on_review_and_edit() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "work", "--todo", "-m", "# Work"]);
    env.cake_ok(&d, &["review", "work", "--commit", "abc123,def456", "-m", "changed: x"]);
    env.cake_ok(&d, &["edit", "work", "--commit", "abc123,0aa"]);
    let v = json_value(&env, &d, &["show", "work"]);
    assert_eq!(v["items"][0]["commits"], serde_json::json!(["abc123", "def456", "0aa"]));
    assert!(read_item(&d, "work").contains("commits: [abc123, def456, 0aa]"));
    assert!(env.cake_ok(&d, &["show", "work"]).contains("commits abc123 def456 0aa"));
}

#[test]
fn rules_lists_the_rules_on_the_way_up() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "all", "--note", "-t", "rule", "-m", "# no new dependencies"]);
    env.cake_ok(&d, &["add", "paper", "--note", "-t", "goal", "-m", "# paper"]);
    env.cake_ok(&d, &["add", "other", "--note", "-t", "goal", "-m", "# other goal"]);
    env.cake_ok(&d, &["add", "cite", "--note", "-t", "rule", "-p", "paper", "-m", "# cite every system"]);
    env.cake_ok(&d, &["add", "elsewhere", "--note", "-t", "rule", "-p", "other", "-m", "# not for the paper"]);
    env.cake_ok(&d, &["add", "fix", "--task", "-p", "paper", "-m", "# fix a claim"]);
    // the top level, the path down to fix and the children of each: other is
    // a top-level goal, elsewhere sits off the path
    let mut ids = json_ids(&env, &d, &["rules", "fix"]);
    ids.sort();
    assert_eq!(ids, ["all", "cite"], "no goals");
    let mut ids = json_ids(&env, &d, &["ls", "-t", "rule/goal", "--along", "fix"]);
    ids.sort();
    assert_eq!(ids, ["all", "cite", "other", "paper"], "matches only, no children");
    assert_eq!(json_ids(&env, &d, &["ls", "-t", "rule/goal", "-p", "other"]), ["elsewhere"], "either tag");
    assert_eq!(json_ids(&env, &d, &["rules"]), ["all"], "without an id: the top level");
    assert!(env.cake_ok(&d, &["rules", "fi"]).contains("cite every system"), "a prefix, plain text");
    assert!(env.cake_err(&d, &["rules", "nope"]).contains("nope"));

    // a dir linked to a goal: without an id the rules for that goal
    let dir = env.path("paper-repo");
    std::fs::create_dir_all(&dir).unwrap();
    env.cake_ok(&dir, &["--store", d.to_str().unwrap(), "init", "--parent", "paper"]);
    let mut ids = json_ids(&env, &dir, &["rules"]);
    ids.sort();
    assert_eq!(ids, ["all", "cite"]);
    assert_eq!(json_ids(&env, &dir, &["rules", "--wide"]), ["all"], "the top level");
}

#[test]
fn fields_trim_the_json_to_the_named_keys() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "one", "--task", "-t", "x", "-m", "# one"]);
    let v = json_value(&env, &d, &["ls", "--fields", "status,tags"]);
    let item = v["items"][0].as_object().unwrap();
    let mut keys: Vec<&str> = item.keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["id", "status", "tags"]);
}

#[test]
fn new_for_and_diff_come_from_the_store_history() {
    let env = Env::new();
    let d = env.repo("a");
    env.cake_ok(&d, &["init"]);
    let agent = [("AI_AGENT", "bot")];
    let ok = |args: &[&str], envs: &[(&str, &str)]| {
        let out = env.cake_env(&d, args, envs);
        assert!(out.status.success(), "{:?}: {}", args, String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    ok(&["add", "mine", "--task", "-m", "# mine"], &agent);
    ok(&["add", "quiet", "--task", "-m", "# quiet"], &agent);
    ok(&["add", "users", "--task", "-m", "# users"], &[]);
    ok(&["edit", "mine", "--comment", "please rename"], &[]);
    let ids = |who: &str| -> Vec<String> {
        let v: serde_json::Value = serde_json::from_str(&ok(&["ls", "--new-for", who, "--json"], &[])).unwrap();
        let mut ids: Vec<String> = v["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect();
        ids.sort();
        ids
    };
    assert_eq!(ids("bot"), ["mine"], "the user commented after the agent's change");
    assert_eq!(ids("ai"), ["mine"]);
    assert!(ids("me").is_empty(), "the user changed nothing after the user");
    ok(&["edit", "users", "--prio", "2"], &agent);
    assert_eq!(ids("me"), ["users"]);
    // the agent's diff since its last change shows the comment
    let v: serde_json::Value = serde_json::from_str(&ok(&["show", "mine", "--diff", "--json"], &agent)).unwrap();
    let diff = v["items"][0]["diff"].as_str().unwrap();
    assert!(diff.contains("+") && diff.contains("please rename"), "{}", diff);
    let v: serde_json::Value = serde_json::from_str(&ok(&["show", "quiet", "--diff", "--json"], &agent)).unwrap();
    assert_eq!(v["items"][0]["diff"], "", "nothing since the agent's change");
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let v: serde_json::Value = serde_json::from_str(&ok(&["show", "quiet", "--diff", &today, "--json"], &[])).unwrap();
    assert!(v["items"][0]["diff"].as_str().unwrap().contains("+# quiet"), "since the start of today: the whole new file");
    assert!(env.cake_err(&d, &["show", "quiet", "--diff", "+3d"]).contains("future"));
}

#[test]
fn a_new_store_has_a_commented_config_and_cake_config_store_opens_it() {
    let env = Env::new();
    let d = env.repo("a");
    env.cake_ok(&d, &["init"]);
    let file = d.join(".cake/config.hjson");
    assert!(std::fs::read_to_string(&file).unwrap().contains("// max_review: 8"), "written at init, the limit only as an example");
    // an older store without one: `cake config store` writes the template
    std::fs::remove_file(&file).unwrap();
    let cfg = env.path("config").join("cake/config.hjson");
    let text = std::fs::read_to_string(&cfg).unwrap();
    let text = text.lines().map(|l| if l.trim_start().starts_with("editor:") { "  editor: true" } else { l }).collect::<Vec<_>>().join("\n");
    std::fs::write(&cfg, text).unwrap();
    env.cake_ok(&d, &["config", "store"]);
    assert!(std::fs::read_to_string(&file).unwrap().contains("-1 off"));
    let out = env.cake(&d, &["config", "store", "--json"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stdout).contains("editor"));
}

#[test]
fn claude_code_guard_briefs_the_session_and_refuses_edits_in_the_store() {
    let env = Env::new();
    let d = env.plain_store();
    env.cake_ok(&d, &["add", "q", "--task", "--assignee", "me", "-m", "# Which way?"]);
    env.cake_ok(&d, &["add", "w", "--task", "--blocked-by", "q", "-m", "# Work"]);
    env.cake_ok(&d, &["add", "idea", "-m", "# idea"]);
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_cake")).parent().unwrap().to_path_buf();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skill/hooks/claude-code-guard.py");
    let run = |input: String| -> String {
        let mut child = std::process::Command::new("python3")
            .arg(&script)
            .env("PATH", &path)
            .env("XDG_CONFIG_HOME", env.path("config"))
            .env("XDG_DATA_HOME", env.path("data"))
            .env_remove("AI_AGENT")
            .env_remove("CAKE_STORE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), input.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    let start = run(format!("{{\"hook_event_name\":\"SessionStart\",\"cwd\":\"{}\"}}", d.display()));
    assert!(start.contains("Load the cake skill") && start.contains("questions for you: q") && start.contains("inbox: 1 to sort"), "{}", start);
    assert!(!start.contains("Rules that apply"), "{}", start);

    // a dir only linked to the store, also below it: same, with its rules
    env.cake_ok(&d, &["add", "paper", "--note", "-m", "# Paper"]);
    env.cake_ok(&d, &["add", "cite", "--note", "-t", "rule", "-p", "paper", "-m", "# Cite every system\n\nthe text"]);
    let linked = env.path("paper-repo");
    std::fs::create_dir_all(linked.join("src")).unwrap();
    let session = |dir: &std::path::Path| run(format!("{{\"hook_event_name\":\"SessionStart\",\"cwd\":\"{}\"}}", dir.display()));
    assert!(session(&linked).is_empty(), "no store, no link");
    env.cake_ok(&linked, &["--store", d.to_str().unwrap(), "init", "--parent", "paper"]);
    for dir in [linked.clone(), linked.join("src")] {
        let start = session(&dir);
        assert!(start.contains("Load the cake skill") && start.contains("- Cite every system") && !start.contains("the text"), "{}", start);
    }
    let file = d.join(".cake/items/w.md");
    let deny = run(format!("{{\"hook_event_name\":\"PreToolUse\",\"cwd\":\"{}\",\"tool_input\":{{\"file_path\":\"{}\"}}}}", d.display(), file.display()));
    assert!(deny.contains("\"deny\""), "{}", deny);
    let other = run(format!("{{\"hook_event_name\":\"PreToolUse\",\"cwd\":\"{}\",\"tool_input\":{{\"file_path\":\"{}\"}}}}", d.display(), d.join("main.rs").display()));
    assert!(other.trim().is_empty());
}

#[test]
fn everyone_has_their_own_timer_on_an_item() {
    let env = Env::new();
    let d = env.plain_store();
    let jul = [("CAKE_AUTHOR", "jul")];
    let claude = [("CAKE_AUTHOR", "jul"), ("AI_AGENT", "claude-code_x")];
    let bo = [("CAKE_AUTHOR", "bo")];
    let run = |args: &[&str], e: &[(&str, &str)]| {
        let out = env.cake_env(&d, args, e);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), stderr(&out)))
    };
    run(&["add", "a", "--task", "-m", "# a"], &jul);
    assert!(run(&["start", "a"], &claude).0);
    let (ok, out) = run(&["start", "a"], &bo);
    assert!(ok && out.contains("runs also for jul/claude-code"), "{}", out);
    assert!(read_item(&d, "a").contains("time:\n  jul/claude-code:\n    - "), "{}", read_item(&d, "a"));
    // jul has no timer there: stops the own agent's, never bo's
    assert!(run(&["stop", "a"], &jul).0);
    let (ok, out) = run(&["stop", "a"], &jul);
    assert!(!ok && out.contains("runs only for bo"), "{}", out);
    assert!(run(&["stop"], &bo).1.contains("1 stopped"));
    assert!(!read_item(&d, "a").contains("/\n"));
    // the log says whose agent it was
    run(&["log", "add", "--start", "10", "--end", "20", "--who", "claude-code", "--kind", "agent"], &jul);
    let log = std::fs::read_dir(d.join(".cake/log")).unwrap().next().unwrap().unwrap().path();
    assert!(std::fs::read_to_string(log).unwrap().contains("\"who\":\"jul/claude-code\""));
}

#[test]
fn stats_of_all_stores_know_you_by_each_stores_git_name() {
    let env = Env::new();
    let (a, b) = (env.repo("a"), env.repo("b"));
    for (repo, name) in [(&a, "jul"), (&b, "Julius A")] {
        git(repo, &["config", "user.name", name]);
        env.cake_ok(repo, &["init"]);
        env.cake_ok(repo, &["add", "x", "--task", "-m", "# x"]);
        env.cake_ok(repo, &["start", "x"]);
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let v = json_value(&env, &a, &["stats", "--all"]);
    let stats = v["stores"].as_array().unwrap().iter().map(|s| &s["stats"]).filter(|s| s["you"].as_i64() > Some(0));
    assert_eq!(stats.filter(|s| s["others"] == 0).count(), 2, "{}", v);
}
