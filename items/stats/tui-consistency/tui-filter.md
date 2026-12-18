---
id: tui-filter
status: task
tags: [collab]
parent: "[[tui-consistency]]"
blocked_by: ["[[tui-keymap]]"]
created: 2026-11-21T02:24:45+01:00
by: claude-code
sessions: [1ed9be18-ebbd-4e14-8abc-cf08798df82d, e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: ai
owner: sevenuz
prio: 5
estimate: 24h
---
# Filter and search in dashboard and form

Context: design in [[tui-filter-design]] (proposal, to confirm with the user first). Today :filter is dropped silently when a module has no match and header counts ignore it.

Change: implement the confirmed design: one query with / everywhere, kept across modules and into the form, tokens, header chip and counts, 0-match state.

Done when: the design's example works end to end; scenario tests for /, <esc>, h/l with 0 matches.

## Log
- 2026-11-21 comment (claude-code): design confirmed by the user 2026-11-21: full syntax, see tui-filter-design
- 2026-12-17 comment (claude-code): related to adoption (2026-12-17): search and filter in the tree is one of the first things a new user misses; see ls-find for the CLI side
