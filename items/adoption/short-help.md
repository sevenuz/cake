---
id: short-help
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-17T17:24:31+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: ai
owner: sevenuz
prio: 7
estimate: 2h
---
# Short help: basics on -h, everything on --help

Context: `cake ls -h` lists about 25 selectors and `cake add -h` 15 options; a new user cannot see which ones matter.

Why: the first look at the help decides whether cake feels simple.

Change: clap's `hide_short_help` on the advanced options: `ls -h` shows search, tag, status, parent, mine and all; `add -h` shows message, note, task, parent and tag. `--help` keeps the full list and says so on the last line of `-h`.

Done when: `-h` of ls, add, edit and set fits on one screen; tests cover that `--help` still lists every option.
