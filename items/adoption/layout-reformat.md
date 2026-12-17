---
id: layout-reformat
status: doing
parent: "[[adoption]]"
blocked_by: ["[[layout-format]]"]
created: 2026-12-17T17:24:13+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
assignee: ai
owner: sevenuz
prio: 3
estimate: 1h
time:
  - 2026-12-17T17:46:39+01:00/
---
# Reformat existing agent items to the new layout

Context: all items written so far by agents use the old layout without blank lines between the fields (see [[layout-format]]).

Why: old items stay unreadable in a browser unless they are reformatted once.

Change: a one-off script, run with the normal cake CLI over all stores in stores.json and the global store (as AGENTS.md says for format changes): only items with `by` set to an agent, only the field lines above `## Log` get a blank line between them. Users' items stay untouched. The script is not committed to the repo.

Done when: every agent item in the user's stores reads as one paragraph per field; the script's dry run was checked by the user first.

Not: migration code in cake; touching the users' own text.
