---
id: hook-linked
status: done
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T00:53:37+01:00
by: claude-code
commits: [248517c]
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:31:53+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-19T00:53:37+01:00/2026-12-19T00:54:03+01:00
---
# Session-start hook in dirs linked to a store

Context: the Claude Code hook gives agents a brief of the store and the titles of its rules at session start.

Why: in a dir without its own `.cake` that is linked to a store (like gkfs_hybrid) it said nothing.

Change: the hook also looks up the link in `stores.json` and shows brief and rules of the linked item.

Done when: a test starts a session in a linked dir and below it.

## Log
- 2026-12-19 changed: brief and rule titles also in linked dirs; try: start a session in gkfs_hybrid
