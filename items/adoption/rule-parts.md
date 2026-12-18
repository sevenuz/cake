---
id: rule-parts
status: done
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
commits: [d9b2df8, 7f5f9dd, bec41fb]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2]
closed: 2026-12-19T00:07:13+01:00
assignee: claude-code
owner: sevenuz
prio: 9
time:
  sevenuz/claude-code:
    - 2026-12-19T00:01:06+01:00/2026-12-19T00:04:55+01:00
tokens_in: 20
tokens_out: 13076
tokens_cache_read: 1076085
tokens_cache_write: 88379
---
# Parts: a task stays open while a task in it is open

Context: rule 2 in [[six-rules]]. Today a task can be closed with open parts, and it finishes by itself when its last part closes.

Why: the rule in the README is not true yet.

Change: refuse closing with open parts, look through notes, ignore inbox items, no automatic finish, reopen on a new open part, also after a sync. Unassigned parents leave the form's inbox until their parts are closed.

Done when: tests cover each edge case listed in the design, and `docs/states.md` and the skill describe it.

## Log
- 2026-12-19 changed: closing a task with open parts fails and names them, at any depth and through notes; a parent no longer finishes by itself but is ready again; a new open part opens a closed parent, also after a sync; unassigned parents leave the form's inbox until their parts are closed. cake review also refuses while a part is still to do (not in the design). try: cake done <id> on a task with an open part

