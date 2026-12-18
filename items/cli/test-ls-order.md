---
id: test-ls-order
status: task
parent: "[[cli]]"
created: 2026-12-17T17:53:55+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
assignee: ai
owner: sevenuz
prio: 2
estimate: 30m
---
# Flaky test: ls order of siblings made in the same second

Context: `ascii_style_replaces_every_special_character` in `tests/commands.rs` failed once in a full `cargo test` run (2026-12-17) and passed on four reruns. It compares the exact `cake ls -A` output of two children of one parent, `end` and `kid`, created right after each other.

Why: a test that fails at random hides real failures and blocks commits.

Change: find what orders siblings in `ls` (probably the created time, equal within one second) and make it deterministic, e.g. by id after the time; or make the test not depend on it if the order is meant to be by time only.

Done when: the order of siblings with the same created time is defined and tested; the test passes in 20 full runs.
