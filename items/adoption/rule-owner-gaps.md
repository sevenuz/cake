---
id: rule-owner-gaps
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-21T00:33:22+01:00
by: claude-code
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
assignee: claude-code
owner: sevenuz
estimate: 3h
time:
  sevenuz/claude-code:
    - 2026-12-21T00:49:16+01:00/
---
# Owner rule: close the ways around it

Context: rule 4 says only the owner closes a task. `cake done` and the form keep to it, but five other ways do not (found 2026-12-20, see [[six-rules]]).

Why: in a shared store a colleague or an agent can close, delete or take over someone else's task without the owner seeing it.

Decided (user, 2026-12-21), with the messages to confirm before building:

- `cake drop` on someone else's task: it goes to the owner's review as a drop request; the reason is a log line `drop request (alice): <why>`. The owner drops it (`cake drop`) or reopens it (`cake task`). Message: "bobs goes to bob as a drop request: only the owner closes a task."
- `cake rm` only removes your own items and ones nobody owns. Message: "bobs belongs to bob, nothing removed. Drop it instead: cake drop bobs -m WHY."
- Only the owner changes the owner (`cake edit --owner`, the form, the editor). Message: "Only bob changes the owner of bobs. To take it over: cake give bobs me." `cake give` stays open to everyone and writes a log line `owner bob → alice (alice)`, so the owner sees it.
- The editor goes through the same checks, see [[edit-fields]].
- `cake sync`: a task closed in a pulled commit by someone who is not its owner is reported in the sync notes: "bobs was closed by carol, not by its owner bob." Open: also move it back to review (stricter)?

Edge cases: the owner's agents act for the owner (as with `cake done`). Items without an owner: anyone closes, drops and removes them. `cake drop` of a tree: each task in it that belongs to someone else becomes a drop request, the rest is dropped.

Done when: each of the five ways has a test in tests/commands.rs that a non-owner cannot close, remove or take over a task without the owner seeing it.
