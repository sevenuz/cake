---
id: docs-states
status: done
parent: "[[cli]]"
created: 2026-11-19T14:02:30+01:00
by: sevenuz
commits: [14e4576]
sessions: [1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9]
closed: 2026-12-15T00:50:35+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-15T00:34:17+01:00/2026-12-15T00:35:19+01:00
tokens_out: 669
tokens_cache_read: 225421
tokens_cache_write: 913
---
if i create a new item with cake add, is it a note automatically or do i always have to add --note?

we need docs defining exactly the cake state machine and params

## Log
- 2026-11-20 comment (claude-code): plan (triage): docs/states.md next to docs/stores.md: every status, who moves an item between them, what cake add creates without --task/--note (inbox), ready and review rules, with commands; done when: the user approved a short sample and it is committed.
- 2026-12-15 changed: docs/states.md (statuses and how items get there, add defaults, assignee/owner, ready, comments, timer, order and prio), linked from the README; try: read docs/states.md
