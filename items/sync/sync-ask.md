---
id: sync-ask
status: done
tags: [collab]
parent: "[[sync]]"
created: 2026-12-18T20:28:18+01:00
by: claude-code
commits: [9c89964]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
closed: 2026-12-19T00:31:54+01:00
assignee: ai
owner: sevenuz
prio: 9
estimate: 45m
time:
  sevenuz/claude-code:
    - 2026-12-18T22:02:20+01:00/2026-12-18T22:08:43+01:00
tokens_in: 22
tokens_out: 26416
tokens_cache_read: 1719257
tokens_cache_write: 73129
---
# Ask on a text conflict during sync

Context: `cake sync` merges nearly everything itself. A conflict is left when both sides changed the same lines of an item's text; today the user has to open the file and remove git's marker lines.

Why: a new user does not know git markers.

Decided (user, 2026-12-18): ask in the terminal, with useful output.

Change: for each conflicting place `cake sync` shows the item's title and id, who changed it when on each side, and both versions with the changed words marked, then asks with one key:

```
sync-merge · Merge driver for sync conflicts            1 of 2

yours    jul, today 18:40
  Done when: the two-clone test syncs without a conflict.
theirs   anna, today 17:12
  Done when: all sync scenarios pass.

[y]ours  [t]heirs  [b]oth  [e]dit  [q]uit, decide later
```

- `both` keeps yours, then theirs. `edit` opens the editor on that place.
- `quit` leaves the merge open as today; the next `cake sync` asks again. `cake sync --abort` still works.
- After the last answer the sync goes on by itself.
- With `--json` or without a terminal (agents): the conflict error as today.
- Two items with the same id: ask for a new id for yours, keep both.

Done when: a text conflict and a same-id conflict are solved without opening a file; tests for each key and for `--json`.

Not: deciding automatically (loses someone's words).

## Log
- 2026-12-18 changed: cake sync asks yours/theirs/both/edit per place, a new id when two new items share one, items moved by both sides merge; try: change the same line in two clones, then cake sync
