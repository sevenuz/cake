---
id: rule-owner
status: done
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
commits: [d430fa0]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, 89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:30:25+01:00
assignee: claude-code
owner: sevenuz
prio: 9
time:
  sevenuz/claude-code:
    - 2026-12-19T01:15:45+01:00/2026-12-19T01:17:57+01:00
tokens_in: 6
tokens_out: 7525
tokens_cache_read: 638432
tokens_cache_write: 29629
---
# Only the owner closes a task, notes cannot be done

Context: rules 1 and 4 in [[six-rules]]. Today any person can close any task, and `cake done` works on notes.

Why: a colleague can close your task without you checking it.

Change: `cake done` by another person goes to the owner's review; `cake done` on a note fails and says what to do; `cake start` on a blocked task names what it waits for.

Done when: tests with two people and an agent of the owner, docs and skill updated.

## Log
- 2026-12-19 changed: cake done by someone else goes to the owner's review, done and review on a note fail with what to do, cake start names open blockers; try: cake done <a note>
