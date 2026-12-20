---
id: review-limit
status: done
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T00:53:37+01:00
by: claude-code
commits: [248517c]
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:31:57+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-19T00:53:37+01:00/2026-12-19T00:54:03+01:00
---
# Review limit off by default, also in your own config

Context: agents got no new work while 8 items waited for review. Agreed in chat on 2026-12-19.

Why: a new user's agents stop for a reason the user never set.

Change: `max_review` is off by default (-1). It can be set in your own config for all stores and in a store's config, which wins. New stores get it only as a commented example. The 8 in the bala store is removed.

Done when: tests cover the default and both configs, docs and skill say the same.

## Log
- 2026-12-19 changed: off by default, own config or store config sets it, the 8 in bala is commented out; try: cake config
