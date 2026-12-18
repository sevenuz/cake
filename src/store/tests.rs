use super::*;
use crate::item::Status;

fn empty_store() -> Store {
    Store::new(Path::new("/definitely/does/not/exist/cake-store-test")).unwrap()
}

fn item(id: &str, parent: Option<&str>, children: Vec<&str>) -> Item {
    Item::new(
        id.to_string(),
        children.into_iter().map(String::from).collect(),
        parent.map(String::from),
        vec![],
    )
}

#[test]
fn new_returns_empty_store_for_missing_dir() {
    assert!(empty_store().get().is_empty());
}

#[test]
fn add_links_parent_and_derived_child_relations() {
    let mut store = empty_store();
    store.add(item("parent", None, vec![]));
    store.add(item("child", Some("parent"), vec![]));

    assert!(store
        .get_item("parent")
        .unwrap()
        .children()
        .contains(&"child".to_string()));
}

#[test]
fn add_with_children_sets_their_single_parent() {
    let mut store = empty_store();
    store.add(item("old", None, vec![]));
    store.add(item("c", Some("old"), vec![]));
    store.add(item("new", None, vec!["c"]));

    assert_eq!(store.get_item("c").unwrap().parent(), Some("new"));
    assert!(store.get_item("old").unwrap().children().is_empty());
}

#[test]
fn remove_unlinks_relations() {
    let mut store = empty_store();
    store.add(item("parent", None, vec![]));
    store.add(item("child", Some("parent"), vec![]));

    store.remove("child").unwrap();

    assert!(store.get_item("parent").unwrap().children().is_empty());
}

#[test]
fn check_existence_rejects_reference_to_missing_parent() {
    let store = empty_store();
    assert!(store
        .check_existence(&item("orphan", Some("ghost"), vec![]), false)
        .is_err());
}

#[test]
fn check_existence_rejects_duplicate_id_when_not_editing() {
    let mut store = empty_store();
    store.add(item("dup", None, vec![]));
    assert!(store.check_existence(&item("dup", None, vec![]), false).is_err());
}

#[test]
fn check_existence_allows_known_id_when_editing() {
    let mut store = empty_store();
    store.add(item("known", None, vec![]));
    assert!(store.check_existence(&item("known", None, vec![]), true).is_ok());
}

#[test]
fn edit_replaces_item_and_keeps_children() {
    let mut store = empty_store();
    store.add(item("p", None, vec![]));
    store.add(item("c", Some("p"), vec![]));

    let mut update = item("p", None, vec![]);
    update.append_tags(vec!["new".to_string()]);
    store.edit(update);

    let p = store.get_item("p").unwrap();
    assert_eq!(p.tags(), &vec!["new".to_string()]);
    assert_eq!(p.children(), &vec!["c".to_string()]);
    assert_eq!(store.get_item("c").unwrap().parent(), Some("p"));
}

#[test]
fn move_item_reparents_and_detaches() {
    let mut store = empty_store();
    store.add(item("a", None, vec![]));
    store.add(item("b", None, vec![]));
    store.add(item("c", Some("a"), vec![]));

    store.move_item("c", Some("b")).unwrap();
    assert!(store.get_item("a").unwrap().children().is_empty());
    assert_eq!(store.get_item("b").unwrap().children(), &vec!["c".to_string()]);
    assert_eq!(store.get_item("c").unwrap().parent(), Some("b"));

    store.move_item("c", None).unwrap();
    assert!(store.get_item("b").unwrap().children().is_empty());
    assert!(store.get_item("c").unwrap().parent().is_none());
}

#[test]
fn rename_fixes_children_blockers_links_and_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::new(dir.path()).unwrap();
    s.add(item("goal", None, vec![]));
    s.add(item("kid", Some("goal"), vec![]));
    let mut other = item("other", None, vec![]);
    other.set_blocked_by(vec!["goal".into()]);
    other.set_content("# other\n\nsee [[goal]] and [[goalie]]".into());
    s.add(other);
    s.save().unwrap();
    assert!(s.rename("goal", "kid").is_err(), "taken");
    assert!(s.rename("nope", "x").is_err());
    s.rename("goal", "agents").unwrap();
    s.save().unwrap();
    let s = Store::new(dir.path()).unwrap();
    assert!(s.get_item("goal").is_none());
    assert_eq!(s.get_item("kid").unwrap().parent(), Some("agents"));
    assert_eq!(s.get_item("agents").unwrap().children(), &vec!["kid".to_string()]);
    let o = s.get_item("other").unwrap();
    assert_eq!(o.blocked_by(), &vec!["agents".to_string()]);
    assert!(o.content().contains("[[agents]] and [[goalie]]"), "{}", o.content());
    assert!(dir.path().join("items/agents/kid.md").exists() && !dir.path().join("items/goal.md").exists() && !dir.path().join("items/goal").exists());
}

#[test]
fn expected_work_is_the_estimate_else_the_median_of_done_tasks() {
    let mut s = empty_store();
    for (id, secs) in [("a", 600), ("b", 3600), ("c", 7200), ("quick", 30)] {
        let mut i = item(id, None, vec![]);
        i.set_status(Status::Done);
        i.set_assignee(Some("claude-code".into()));
        i.add_time("jul", vec![0, secs]);
        s.add(i);
    }
    let mut open = item("open", None, vec![]);
    open.set_status(Status::Task);
    open.set_assignee(Some("claude-code".into()));
    s.add(open.clone());
    assert_eq!(s.expected("open"), Some((3600, true)));
    assert_eq!(s.item_json("open").unwrap()["inherited"]["estimate"], 3600);
    open.set_estimate(Some("2h30m".into())).unwrap();
    s.edit(open);
    assert_eq!(s.expected("open"), Some((9000, false)));
    // the user's own work has no history here
    let mut mine = item("mine", None, vec![]);
    mine.set_status(Status::Task);
    mine.set_assignee(Some("jul".into()));
    mine.set_owner(Some("jul".into()));
    s.add(mine);
    assert_eq!(s.expected("mine"), None);
}

#[test]
fn priority_and_deadline_come_from_the_nearest_parent() {
    let mut s = empty_store();
    let mut goal = item("goal", None, vec![]);
    goal.set_priority(Some(3)).unwrap();
    goal.set_deadline(Some("2026-12-01".into())).unwrap();
    s.add(goal);
    s.add(item("plan", Some("goal"), vec![]));
    let mut low = item("low", Some("plan"), vec![]);
    low.set_priority(Some(1)).unwrap();
    s.add(low);
    s.add(item("task", Some("plan"), vec![]));
    s.add(item("alone", None, vec![]));
    assert_eq!(s.effective_priority("goal"), Some((3, false)));
    assert_eq!(s.effective_priority("task"), Some((3, true)));
    assert_eq!(s.effective_priority("low"), Some((1, false)), "own value wins");
    assert_eq!(s.effective_priority("alone"), None);
    assert_eq!(s.effective_deadline("task"), Some(("2026-12-01".to_string(), true)));
    let now = s.get_item("task").unwrap().timestamp();
    assert!(s.score("task", now) > s.score("alone", now));
    assert!(s.score("task", now) > s.score("low", now));
    assert_eq!(s.item_json("task").unwrap()["inherited"]["priority"], 3);
    assert!(s.item_json("goal").unwrap().get("inherited").is_none());
}

#[test]
fn move_item_refuses_cycles_and_unknown_ids() {
    let mut store = empty_store();
    store.add(item("a", None, vec![]));
    store.add(item("b", Some("a"), vec![]));
    store.add(item("c", Some("b"), vec![]));

    assert!(store.move_item("a", Some("c")).is_err());
    assert!(store.move_item("a", Some("a")).is_err());
    assert!(store.move_item("a", Some("x")).is_err());
    assert!(store.move_item("x", None).is_err());
    assert!(store.get_item("a").unwrap().parent().is_none());
}

#[test]
fn block_adds_once_and_refuses_cycles() {
    let mut store = empty_store();
    for id in ["a", "b", "c"] {
        store.add(item(id, None, vec![]));
    }
    store.block("a", &["b".into()]).unwrap();
    store.block("a", &["b".into(), "c".into()]).unwrap();
    store.block("b", &["c".into()]).unwrap();
    assert_eq!(store.get_item("a").unwrap().blocked_by(), &vec!["b".to_string(), "c".to_string()]);

    assert!(store.block("c", &["a".into()]).is_err(), "c <- b <- a");
    assert!(store.block("a", &["a".into()]).is_err());
    assert!(store.block("a", &["x".into()]).is_err());

    store.unblock("a", &["b".into()]).unwrap();
    assert_eq!(store.get_item("a").unwrap().blocked_by(), &vec!["c".to_string()]);
}

#[test]
fn blocks_follow_block_unblock_rename_and_remove() {
    let mut s = empty_store();
    for id in ["a", "b", "c"] {
        s.add(item(id, None, vec![]));
    }
    s.block("a", &["c".into()]).unwrap();
    s.block("b", &["c".into()]).unwrap();
    assert_eq!(s.blocks("c"), ["a", "b"]);
    s.unblock("a", &["c".into()]).unwrap();
    assert_eq!(s.blocks("c"), ["b"]);
    s.rename("b", "bb").unwrap();
    assert_eq!(s.blocks("c"), ["bb"]);
    s.rename("c", "cc").unwrap();
    assert_eq!(s.blocks("cc"), ["bb"]);
    assert!(s.blocks("c").is_empty());
    s.remove("bb").unwrap();
    assert!(s.blocks("cc").is_empty());
}

#[test]
fn prefixes_resolve_and_short_ids_are_unique() {
    let mut store = empty_store();
    for id in ["abcdef", "abxyzq", "kmnpqr", "x"] {
        store.add(item(id, None, vec![]));
    }
    assert_eq!(store.resolve("km").unwrap(), "kmnpqr");
    assert_eq!(store.resolve("abc").unwrap(), "abcdef");
    assert_eq!(error::code(store.resolve("ab").unwrap_err().as_ref()), "ambiguous_id");
    assert_eq!(store.resolve("k").unwrap(), "k", "too short, stays unknown");
    assert_eq!(store.resolve("x").unwrap(), "x", "exact match");
    assert_eq!(store.resolve_list("km, abx").unwrap(), "kmnpqr,abxyzq");
    let short = store.short_ids();
    assert_eq!((short["abcdef"].as_str(), short["abxyzq"].as_str()), ("abc", "abx"));
    assert_eq!((short["kmnpqr"].as_str(), short["x"].as_str()), ("km", "x"));
}

#[test]
fn ancestors_walk_up_and_stop_at_cycles() {
    let mut store = empty_store();
    store.add(item("a", None, vec![]));
    store.add(item("b", Some("a"), vec![]));
    store.add(item("c", Some("b"), vec![]));
    let up: Vec<&String> = store.ancestors("c").map(|i| i.id()).collect();
    assert_eq!(up, ["b", "a"]);
    assert!(store.is_ancestor("a", "c") && store.is_ancestor("c", "c") && !store.is_ancestor("c", "a"));
    assert_eq!(store.ancestors("x").count(), 0);
    // a cycle (only possible on disk) ends the walk
    store.get_item_mut("a").unwrap().set_parent(Some("c".into()));
    let up: Vec<&String> = store.ancestors("c").map(|i| i.id()).collect();
    assert_eq!(up, ["b", "a"], "stops before c again");
}

#[test]
fn descendants_terminate_on_a_cycle() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::new(dir.path()).unwrap();
    store.add(item("a", Some("b"), vec![]));
    store.add(item("b", Some("a"), vec![]));
    store.save().unwrap();
    let store = Store::new(dir.path()).unwrap();

    let below: Vec<&String> = store.descendants("a").iter().map(|i| i.id()).collect();
    assert_eq!(below, ["b"]);
}

#[test]
fn descendants_stop_at_max_depth() {
    let mut store = empty_store();
    let n = MAX_DEPTH + 5;
    for i in 0..=n {
        let parent = if i > 0 { Some((i - 1).to_string()) } else { None };
        store.add(Item::new(i.to_string(), vec![], parent, vec![]));
    }

    let below = store.descendants("0");
    assert_eq!(below.len(), MAX_DEPTH - 1);
    assert_eq!(below[0].id(), "1", "depth first from the top");
}

#[test]
fn save_and_reload_round_trips_items_and_deletes_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::new(dir.path()).unwrap();
    store.add(item("p", None, vec![]));
    store.add(item("c", Some("p"), vec![]));
    store.add(item("gone", None, vec![]));
    store.get_item_mut("c").unwrap().set_content("# hi\n".to_string());
    store.save().unwrap();
    store.remove("gone").unwrap();
    assert_eq!(store.save().unwrap(), vec![dir.path().join("items/gone.md")]);

    let reloaded = Store::new(dir.path()).unwrap();
    assert_eq!(reloaded.get().len(), 2);
    assert_eq!(reloaded.get_item("p").unwrap().children(), &vec!["c".to_string()]);
    assert_eq!(reloaded.get_item("c").unwrap().to_markdown(), store.get_item("c").unwrap().to_markdown());
}

#[test]
fn children_live_in_a_directory_next_to_the_parent_and_move_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let items = dir.path().join("items");
    let mut store = Store::new(dir.path()).unwrap();
    store.add(item("p", None, vec![]));
    store.add(item("c", Some("p"), vec![]));
    store.add(item("g", Some("c"), vec![]));
    store.add(item("q", None, vec![]));
    store.save().unwrap();
    assert!(items.join("p.md").is_file());
    assert!(items.join("p/c/g.md").is_file());

    store.move_item("c", Some("q")).unwrap();
    let mut touched = store.save().unwrap();
    touched.sort();
    assert_eq!(
        touched,
        vec![items.join("p/c/g.md"), items.join("p/c.md"), items.join("q/c/g.md"), items.join("q/c.md")]
    );
    assert!(!items.join("p").exists(), "empty directory is pruned");
    assert!(items.join("q/c/g.md").is_file());

    let reloaded = Store::new(dir.path()).unwrap();
    assert_eq!(reloaded.get_item("g").unwrap().parent(), Some("c"));
    assert_eq!(reloaded.get_item("q").unwrap().children(), &vec!["c".to_string()]);
}

#[test]
fn directory_decides_the_parent_and_flat_stores_migrate_on_write() {
    let dir = tempfile::tempdir().unwrap();
    let items = dir.path().join("items");
    std::fs::create_dir_all(items.join("p")).unwrap();
    std::fs::write(items.join("p.md"), "---\nid: p\n---\np\n").unwrap();
    std::fs::write(items.join("old.md"), "---\nid: old\nparent: '[[p]]'\n---\nold\n").unwrap();
    std::fs::write(items.join("p/moved.md"), "---\nid: moved\n---\nmoved\n").unwrap();
    std::fs::create_dir_all(items.join("orphan")).unwrap();
    std::fs::write(items.join("orphan/lost.md"), "---\nid: lost\n---\nlost\n").unwrap();

    let mut store = Store::new(dir.path()).unwrap();
    assert_eq!(store.get_item("moved").unwrap().parent(), Some("p"));
    assert!(store.get_item("lost").unwrap().parent().is_none());
    assert!(store.save().unwrap().is_empty(), "reads write nothing");

    store.touch("p");
    store.save().unwrap();
    assert!(items.join("p/old.md").is_file());
    assert!(items.join("lost.md").is_file());
    assert!(!items.join("orphan").exists());
}

#[test]
fn only_changed_items_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::new(dir.path()).unwrap();
    store.add(item("p", None, vec![]));
    store.add(item("c", Some("p"), vec![]));
    store.save().unwrap();
    assert!(store.get_item_mut("nope").is_none());
    assert!(store.save().unwrap().is_empty(), "an unknown id marks nothing");
    let mut p = store.get_item("p").unwrap().clone();
    p.set_content("# p\n".into());
    store.edit(p);
    assert_eq!(store.save().unwrap(), vec![dir.path().join("items/p.md")], "children stay as they are");
}

#[test]
fn foreign_file_is_read_leniently_and_not_rewritten_on_load() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("items")).unwrap();
    let path = dir.path().join("items/buy milk.md");
    std::fs::write(&path, "buy milk\n").unwrap();

    let mut store = Store::new(dir.path()).unwrap();
    assert_eq!(store.get_item("buy milk").unwrap().content(), "buy milk\n");
    assert!(store.save().unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "buy milk\n");
}

#[test]
fn save_without_changes_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::new(&dir.path().join("store")).unwrap();
    assert!(store.save().unwrap().is_empty());
    assert!(!dir.path().join("store").exists());
}

#[test]
fn new_except_skips_given_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("items")).unwrap();
    std::fs::write(dir.path().join("items/ok.md"), "ok\n").unwrap();
    let broken = dir.path().join("items/broken.md");
    std::fs::write(&broken, "---\n<<<<<<< HEAD\nid: [\n").unwrap();

    assert!(Store::new(dir.path()).unwrap().get_item("broken").is_some());
    let store = Store::new_except(dir.path(), &[broken]).unwrap();
    assert!(store.get_item("ok").is_some());
    assert!(store.get_item("broken").is_none());
}
