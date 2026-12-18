---
id: note-due
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:06:23+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: claude-code
owner: sevenuz
prio: 8
---
# Notes with a due date come back to the inbox

Context: the inbox asks for a decision now, and a note never comes back. In four stores 45 notes have no structural tag, two of them a date.

Why: often it is not clear yet whether an idea is a note or becomes a task.

Decided (user, 2026-12-18):

- A note with a due date comes back to the inbox on that day. A goal does not, its date is a target. What makes a note a goal is being discussed (tag, or tasks below it).
- The form gets the key L in the inbox: asks for a date, makes the item a note with it.
- Sorting it again (task, note, drop, L) removes the old date.
- The inbox stays shared by everyone in the store; the form shows who added an item when it was not you.
- Plain `cake add` keeps creating inbox items, also with an assignee, priority or date.

Done when: a note due today is in the form's inbox and in `cake inbox`, a goal is not; tests for L and for sorting it again.

Not: a field and a command of its own for later; an inbox per person; old notes coming back without a date.
