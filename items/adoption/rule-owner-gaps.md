---
id: rule-owner-gaps
status: review
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-21T00:33:22+01:00
by: claude-code
commits: [912f74d, afcd299]
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
assignee: claude-code
owner: sevenuz
estimate: 3h
time:
  sevenuz/claude-code:
    - 2026-12-21T00:49:16+01:00/2026-12-21T00:55:40+01:00
    - 2026-12-21T01:04:44+01:00/2026-12-21T01:07:16+01:00
tokens_in: 52
tokens_out: 18805
tokens_cache_read: 5169740
tokens_cache_write: 31396
---
# Owner rule: close the ways around it

Context: rule 4 says only the owner closes a task. `cake done` and the form keep to it, but five other ways do not (found 2026-12-20, see [[six-rules]]).

Why: in a shared store a colleague or an agent can close, delete or take over someone else's task without the owner seeing it.

Decided (user, 2026-12-21), with the messages to confirm before building:

- `cake drop` on someone else's task is refused (user, 2026-12-21: no drop requests, a log line nobody would see): "Nothing dropped: bobs belongs to bob. Ask bob, or take it over first: cake give bobs me." Taking it over is the second thought, and the ownership move stays in the log and in git.
- `cake drop` of a tree with others' open tasks in it is refused too: "Nothing dropped: tasks of others are in plan: step (jul). Ask them, or take each over first: cake give step me."
- `cake rm` only removes your own items and ones nobody owns. Message: "bobs belongs to bob, nothing removed. Drop it instead: cake drop bobs -m WHY."
- Only the owner changes the owner (`cake edit --owner`, the form, the editor). Message: "Only bob changes the owner of bobs. To take it over: cake give bobs me." `cake give` stays open to everyone and writes a log line `owner bob → alice (alice)`, so the owner sees it.
- The editor goes through the same checks, see [[edit-fields]].
- `cake sync`: a task closed in a pulled commit by someone who is not its owner is reported in the sync notes: "bobs was closed by carol, not by its owner bob." It only reports; the limit of comparing git authors is [[sync-author]].

Edge cases: the owner's agents act for the owner (as with `cake done`). Items without an owner: anyone closes, drops and removes them.

Done when: each of the five ways has a test in tests/commands.rs that a non-owner cannot close, remove or take over a task without the owner seeing it.

## Log
- 2026-12-21 changed: cake drop on someone else's task makes it a drop request in their review (log line 'drop request (who): why'), a tree with others' open tasks is refused; cake rm only own items and ones nobody owns; --owner (also in the editor and form) only by the owner, cake give stays open and logs 'owner X → Y (who)'; cake sync reports 'X was closed by Y, not by its owner Z' (author of the pulled commit); tests in tests/commands.rs and tests/sync.rs; try: CAKE_AUTHOR=anna cake drop <your task> -m why
- 2026-12-21 changed: cake drop on someone else's task, or on a tree with others' open tasks, is refused with a hint to cake give; drop requests removed; try: CAKE_AUTHOR=anna cake drop <your task>
