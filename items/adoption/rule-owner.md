---
id: rule-owner
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: claude-code
owner: sevenuz
prio: 9
---
# Only the owner closes a task, notes cannot be done

Context: rules 1 and 4 in [[six-rules]]. Today any person can close any task, and `cake done` works on notes.

Why: a colleague can close your task without you checking it.

Change: `cake done` by another person goes to the owner's review; `cake done` on a note fails and says what to do; `cake start` on a blocked task names what it waits for.

Done when: tests with two people and an agent of the owner, docs and skill updated.
