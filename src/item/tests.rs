use crate::item::*;

const FULL: &str = r#"---
id: k3f9a2
status: review
tags: [cake, "two words"]
parent: "[[p0x7qe]]"
blocked_by: ["[[m2k8zz]]"]
related: ["[[a81hfq]]"]
created: 2026-10-22T09:12:00+02:00
closed: 2026-10-23T18:00:00+02:00
due: 2026-10-30
prio: 2
time:
  jul:
    - 2026-10-22T09:15:00+02:00/2026-10-22T10:40:00+02:00
  jul/codex:
    - 2026-10-22T14:00:00+02:00/
custom: kept
other: [1, 2]
---
# File per item

body
"#;

#[test]
fn full_item_parses_and_round_trips_with_utc_offset_normalized() {
    let item = Item::from_markdown(FULL, "x", 0).unwrap();
    assert_eq!(item.id(), "k3f9a2");
    assert_eq!(item.parent(), Some("p0x7qe"));
    assert!(item.is_started());
    let again = Item::from_markdown(&item.to_markdown(), "x", 0).unwrap();
    assert_eq!(again.to_markdown(), item.to_markdown());
    assert!(
        item.to_markdown().contains("related:\n- '[[a81hfq]]'\ncustom: kept\nother:"),
        "unknown keys keep their order: {}",
        item.to_markdown()
    );
    assert!(item.to_markdown().ends_with("---\n# File per item\n\nbody\n"));
}

#[test]
fn missing_frontmatter_uses_defaults() {
    let item = Item::from_markdown("just text\r\n", "stem", 42).unwrap();
    assert_eq!(item.id(), "stem");
    assert_eq!(item.timestamp(), 42);
    assert_eq!(item.content(), "just text\n");
    assert!(!item.to_markdown().contains("status:"), "no status = note");
}

#[test]
fn header_lines_may_end_in_spaces() {
    let item = Item::from_markdown("--- \nid: x\nstatus: task\n---\t\r\nbody\n", "stem", 0).unwrap();
    assert_eq!(item.id(), "x");
    assert_eq!(item.stored_status(), Some(Status::Task));
    assert_eq!(item.content(), "body\n");
    assert!(item.to_markdown().starts_with("---\nid: x\n"), "written with a plain ---");
    let empty = Item::from_markdown("---\n---\nbody\n", "stem", 0).unwrap();
    assert_eq!(empty.content(), "body\n");
}

#[test]
fn unclosed_header_is_told_apart() {
    assert!(super::unclosed_header("---\nid: x\nstatus: task\n--- x\nbody\n"));
    assert!(!super::unclosed_header("---\nid: x\n--- \nbody\n"));
    assert!(!super::unclosed_header("just text\n---\n"));
}

#[test]
fn yaml_errors_name_the_line_of_the_file() {
    let Err(e) = Item::from_markdown("---\nid: x\ntags: [a\nstatus: task\n---\n", "x", 0) else { panic!("parsed") };
    assert!(e.message.contains("at line 4 column"), "{}", e.message);
    assert!(e.message.contains("flow sequence at line 3 column 7"), "{}", e.message);
}

#[test]
fn malformed_known_field_is_an_error() {
    assert!(Item::from_markdown("---\nstatus: maybe\n---\n", "x", 0).is_err());
    assert!(Item::from_markdown("---\ntime: [nope]\n---\n", "x", 0).is_err());
}

#[test]
fn start_makes_a_task_and_stop_closes_interval() {
    let mut item = Item::new("id3".to_string(), vec![], None, vec![]);
    item.start("jul").unwrap();
    assert!(item.to_markdown().contains("status: task\n"));
    item.stop("jul").unwrap();
    assert!(!item.is_started() && item.is_paused());
}

#[test]
fn dropped_keeps_the_status_next_to_closed() {
    let mut item = Item::new("a".into(), vec![], None, vec![]);
    item.set_status(Status::Inbox);
    item.set_status(Status::Dropped);
    let text = item.to_markdown();
    assert!(text.contains("status: inbox\n") && text.contains("\nclosed: "), "{}", text);
    let mut item = Item::from_markdown(&text, "a", 0).unwrap();
    assert_eq!((item.status(), item.is_open()), (Some(Status::Dropped), false));
    item.restore();
    assert_eq!((item.status(), item.closed()), (Some(Status::Inbox), None));
    assert!(Item::from_markdown("---\nstatus: dropped\n---\n", "x", 0).is_err());
}

#[test]
fn done_stops_timer_and_sets_closed_reopen_clears_it() {
    let mut item = Item::new("a".into(), vec![], None, vec![]);
    item.start("jul").unwrap();
    item.set_status(Status::Done);
    assert!(!item.is_started());
    assert!(item.to_markdown().contains("status: done\n"));
    assert!(item.to_markdown().contains("\nclosed: "));

    item.set_status(Status::Task);
    assert!(!item.to_markdown().contains("closed:"));
    assert_eq!(item.status(), Some(Status::Task));
}

#[test]
fn status_parse_rejects_unknown() {
    assert_eq!(Status::parse("dropped"), Ok(Some(Status::Dropped)));
    assert_eq!(Status::parse("note"), Ok(None));
    assert!(Status::parse("closed").is_err());
}

#[test]
fn add_fields_validate_and_serialize() {
    let mut item = Item::new("a".into(), vec![], None, vec![]);
    assert!(item.set_due(Some("someday".into())).is_err());
    item.set_due(Some("tomorrow".into())).unwrap();
    assert!(item.due().unwrap().len() == 10, "stored as YYYY-MM-DD");
    item.set_due(Some("2026-10-30".into())).unwrap();
    item.set_due(Some("2026-10-30T12:00:00+01:00".into())).unwrap();
    assert!(item.set_priority(Some(0)).is_err());
    item.set_priority(Some(12)).unwrap();
    item.set_blocked_by(vec!["b".into()]);
    let md = item.to_markdown();
    assert!(!md.contains("status:"), "{}", md);
    assert!(md.contains("blocked_by: [\"[[b]]\"]\n"), "{}", md);
    assert!(md.contains("due: \"2026-10-30T12:00:00+01:00\"\nprio: 12\n"), "{}", md);
}

#[test]
fn title_and_json_fields() {
    let mut item = Item::from_markdown(FULL, "x", 0).unwrap();
    assert_eq!(item.title(), "File per item");
    let json = item.to_json();
    assert_eq!(json["status"], "dropped");
    assert_eq!(json["parent"], "p0x7qe");
    assert_eq!(json["running"], true);
    assert_eq!((json["time"][0]["who"].as_str(), json["time"][1]["who"].as_str()), (Some("jul"), Some("jul/codex")));
    assert_eq!(json["time"][0]["end"], "2026-10-22T10:40:00+02:00");
    assert!(json["time"][1]["end"].is_null());
    assert_eq!(json["fields"]["custom"], "kept");
    assert!(json["tracked_seconds"].as_i64().unwrap() > 85 * 60);

    item.set_content("\nplain first line\nmore".into());
    assert_eq!(item.title(), "plain first line");
    let note = Item::new("n".into(), vec![], None, vec![]);
    assert!(note.to_json()["status"].is_null());
}

#[test]
fn written_header_bytes_stay_the_same() {
    let item = Item::from_markdown(
        "---\nid: k3f9a2\nstatus: review\ntags: [cake, \"two words\", -dash]\nparent: \"[[p0x7qe]]\"\nblocked_by: [\"[[m2k8zz]]\", \"[[a b]]\"]\n\
         created: 2026-10-22T09:12:00+02:00\nby: jul\ncommits: [abc123]\nsessions: [s-1, \"s 2\"]\n\
         closed: 2026-10-23T18:00:00+02:00\ndue: 2026-10-30\ndeadline: 2026-11-30\nassignee: claude-code\nowner: jul\n\
         prio: 2\nestimate: 2h30m\ntime:\n  \"jul a\":\n    - 2026-10-22T09:15:00+02:00/2026-10-22T10:40:00+02:00\n\
         custom: kept\nlist: [1, two]\nnested: {a: 1}\n---\n# Title\n\nbody\n",
        "x",
        0,
    )
    .unwrap();
    let t = |s: &str| crate::util::format_timestamp(crate::util::parse_timestamp(s).unwrap());
    let want = format!(
        "---\nid: k3f9a2\nstatus: review\ntags: [cake, \"two words\", \"-dash\"]\nparent: \"[[p0x7qe]]\"\n\
         blocked_by: [\"[[m2k8zz]]\", \"[[a b]]\"]\ncreated: {}\nby: jul\ncommits: [abc123]\nsessions: [s-1, \"s 2\"]\n\
         closed: {}\ndue: 2026-10-30\ndeadline: 2026-11-30\nassignee: claude-code\nowner: jul\nprio: 2\n\
         estimate: 2h30m\ntime:\n  \"jul a\":\n    - {}/{}\ncustom: kept\nlist:\n- 1\n- two\nnested:\n  a: 1\n---\n# Title\n\nbody\n",
        t("2026-10-22T09:12:00+02:00"),
        t("2026-10-23T18:00:00+02:00"),
        t("2026-10-22T09:15:00+02:00"),
        t("2026-10-22T10:40:00+02:00"),
    );
    assert_eq!(item.to_markdown(), want);
    let note = Item::from_markdown("---\nid: n\ncreated: 2026-10-22T09:12:00+02:00\n---\n", "x", 0).unwrap();
    assert_eq!(note.to_markdown(), format!("---\nid: n\ncreated: {}\n---\n", t("2026-10-22T09:12:00+02:00")));
}

#[test]
fn header_values_are_read_leniently() {
    let item = Item::from_markdown(
        "---\nid: 123\nby: true\nowner: 7\ntags: \"a, b ,c\"\nsessions: [1, x]\ncommits: abc, def\n\
         blocked_by: \"[[x]], y\"\ndue: 2026-10-30\nparent: \"[[p]]\"\nestimate: 90\n---\n",
        "stem",
        5,
    )
    .unwrap();
    assert_eq!(item.id(), "123");
    assert_eq!(item.by().map(String::as_str), Some("true"));
    assert_eq!(item.owner().map(String::as_str), Some("7"));
    assert_eq!(item.tags(), &["a", "b", "c"]);
    assert_eq!(item.sessions(), &["1", "x"]);
    assert_eq!(item.commits(), &["abc", "def"]);
    assert_eq!(item.blocked_by(), &["x", "y"]);
    assert_eq!(item.parent(), Some("p"));
    assert_eq!(item.timestamp(), 5, "no created: the fallback");
    assert!(Item::from_markdown("---\nprio: high\n---\n", "x", 0).is_err());
    assert!(Item::from_markdown("---\ntags: {a: 1}\n---\n", "x", 0).is_err());
    assert!(Item::from_markdown("---\nid: [a]\n---\n", "x", 0).is_err());
}
