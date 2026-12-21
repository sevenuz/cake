---
id: due-time
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-21T00:33:31+01:00
by: claude-code
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
assignee: claude-code
owner: sevenuz
estimate: 3h
---
# Due and deadline with a time of day

Context: `due` and `deadline` hold a date (YYYY-MM-DD). The format would allow a time, but the inbox and the plan look only at the day.

Why: the user wants date and time for both in general (2026-12-21), e.g. a note back in the inbox at 15:00, a deadline at noon.

Change, to agree before building: a time is optional (`2026-12-21 15:00`), input as today plus a time (`tomorrow 15:00`, `fri 9:00`, `+2h`); without a time it means the whole day as today. A note comes back to the inbox at that time; the plan and gantt use it; views show the time only when there is one.

Open: the stored form (`2026-12-21 15:00` or ISO `2026-12-21T15:00`); what `L` in the form asks for; time zones between machines.

Done when: due and deadline with a time work in add, edit, the editor, the form, the inbox and the plan, each with a test.
