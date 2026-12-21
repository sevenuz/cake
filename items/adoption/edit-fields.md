---
id: edit-fields
status: done
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-21T00:33:22+01:00
by: claude-code
commits: [b9c612c]
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
closed: 2026-12-21T00:49:16+01:00
assignee: claude-code
owner: sevenuz
estimate: 4h
time:
  sevenuz/claude-code:
    - 2026-12-21T00:41:39+01:00/2026-12-21T00:46:36+01:00
tokens_in: 50
tokens_out: 17360
tokens_cache_read: 4303374
tokens_cache_write: 40547
---
# Editor: every header field through the command checks

Context: `cake edit <id>` without `-m` opens the whole file in the editor. Since 247cdcf a new `id:` there renames the item. Otherwise the edited item replaces the old one without the checks the commands do. Tested field by field in a throwaway store on 2026-12-20.

Why: the user wants every field changeable in the editor without breaking anything (2026-12-21).

Refused already, with a clear message: unknown status or `dropped`, `prio` not a number, `estimate` not a duration, `time` not per participant, `created` not a timestamp, an id that exists or is invalid, broken YAML, a parent that does not exist.

Broken today:

- `status: done` skips rule 4 (someone else's task is closed), rule 1 (a note becomes done) and rule 2 (a plan with open tasks is written as done, then opened again on the next load). `closed` is not set.
- Adding `closed:` drops the item silently; the file stays outside the archive.
- `owner:` is changeable by anyone; `assignee: me` and `ai` are written as they are instead of the names the commands store.
- `parent:` set to one of its own children: both items vanish from every view.
- `blocked_by:` takes the item itself, ids that do not exist, and cycles.
- `due:` and `deadline:` take any text (`tomorrow`, `whenever`); a due note with text never comes back to the inbox.
- `time:` takes invented intervals and a running timer of any participant.

Change: compare the edited header with the old one and apply each changed field through the code the command flags use: status through set/done/review/drop, owner and assignee through name resolution and the owner rule ([[rule-owner-gaps]]), parent through move (cycle check), blocked_by through block/unblock, due and deadline through the date parser. `closed` is not edited: done and drop set it. `time`: your own lists and your agents' can be corrected, a running interval cannot be added. Body, title, tags and free fields are taken as they are; typed free fields are checked against the store's field types. Any error: nothing is written, the message names the field, the edited text stays in the temp file as today.

Done when: a test per field in tests/commands.rs: each change from the list above either works like the command or is refused naming the field.

## Log
- 2026-12-21 changed: the editor applies each changed field through the code of its command (status, assignee, owner, due, deadline, parent, blocked_by, typed free fields); closed is refused, only your own and your agents' time can be corrected, no timer can be written; 6 unit tests in commands.rs; try: cake edit other, write status: done on a task with an open task in it, or parent: <one of its children>
