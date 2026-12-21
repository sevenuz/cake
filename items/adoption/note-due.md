---
id: note-due
status: done
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:06:23+01:00
by: claude-code
commits: [2f128ac]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, 89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:31:04+01:00
assignee: claude-code
owner: sevenuz
prio: 8
time:
  sevenuz/claude-code:
    - 2026-12-19T01:17:57+01:00/2026-12-19T01:21:40+01:00
tokens_in: 20
tokens_out: 23717
tokens_cache_read: 2727328
tokens_cache_write: 90216
---
# Notes with a due date come back to the inbox

Context: the inbox asks for a decision now, and a note never comes back. In four stores 45 notes have no structural tag, two of them a date.

Why: often it is not clear yet whether an idea is a note or becomes a task.

Decided (user, 2026-12-18):

- A note with a due date comes back to the inbox on that day. There is no exception for goals: what can be finished is a task, see [[six-rules]]. Goal notes with a date (`osdi`, `xurkat` in phd) must be tasks first.
- The form gets the key L in the inbox: asks for a date, makes the item a note with it.
- Sorting it again (task, note, drop, L) removes the old date.
- The inbox stays shared by everyone in the store; the form shows who added an item when it was not you.
- Plain `cake add` keeps creating inbox items, also with an assignee, priority or date.

Done when: a note due today is in the form's inbox and in `cake inbox`; tests for L and for sorting it again.

Not: a field and a command of its own for later; an inbox per person; old notes coming back without a date.

## Log
- 2026-12-19 changed: a note that is due counts as inbox everywhere, L in the form's inbox asks for the date, sorting it removes the date; try: cake add --note --due today -m x, then cake
