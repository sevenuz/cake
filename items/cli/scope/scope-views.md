---
id: scope-views
status: done
parent: "[[scope]]"
blocked_by: ["[[scope-link]]"]
created: 2026-11-18T16:15:24+01:00
by: claude-code
commits: [712f1cd]
sessions: [0282881a-f64f-4b2f-ba4d-30f5d674e657, e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
closed: 2026-11-18T22:30:22+01:00
assignee: sevenuz
owner: sevenuz
estimate: 2h
time:
  sevenuz:
    - 2026-11-18T17:15:22+01:00/2026-11-18T17:20:42+01:00
tokens_in: 60
tokens_out: 16414
tokens_cache_read: 6423992
tokens_cache_write: 24376
---
# Scope: ls, ready and form show the goal's subtree

Why: a session in a linked dir should see and work only on that goal.

Change: `ls`, `ready` and the form filter to the default goal's subtree; `--all` lifts it; `stats` stays store-wide.

Done when: tested in a linked dir with and without `--all`, and `cake ready` there gives only subtree tasks.

## Log
- 2026-11-18 changed: in a dir linked to a goal, ls and ready (also an agent's) show only the goal and what lies below; the form follows since it lists through ls; ls --wide lifts it (not --all: -A already means closed items); -p or ids pick something else; -g and the store's own dir unscoped; checked in tmux; try: cd a linked dir, cake ls, cake ls --wide
- 2026-11-18 discuss (sevenuz): do you think that this is good default behaviour or should we overwrite it in the config? but if someone wants it different, they can overwrite it to always use --all i guess
- 2026-11-18 answer: default stays scoped; a per-link setting is noted in [[scope-setting]]
