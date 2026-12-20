---
id: quickstart
status: task
tags: [collab, doc]
parent: "[[adoption]]"
blocked_by: ["[[sync-merge]]", "[[ls-find]]", "[[short-help]]", "[[simple-flow]]", "[[tui-filter]]", "[[overview-focus]]", "[[rule-parts]]", "[[rule-owner]]", "[[note-due]]"]
created: 2026-12-18T19:48:17+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: ai
owner: sevenuz
prio: 1
estimate: 15m
---
# Quickstart in the README

Context: the README explains the install and lists features, but not the first steps.

Why: a new user has to guess how to write a first note, find it again and join a colleague's store.

Change: a short section after the install: add a note and a task, find them, close the task, join an existing store (`cake init` in the clone), share changes (`cake sync`).

Done when: every command in the section runs as printed in an empty store and in a second clone.

Not: before the items it waits for; they change the commands it shows.
