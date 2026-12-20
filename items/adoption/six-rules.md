---
id: six-rules
tags: [doc, collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2, 0bc469b9-160a-4067-8c10-5d27dd2f6b69]
---
# Six rules: decisions and design

Context: cake is to be explained by a few rules a new user reads in the README, each with a yes or no answer and enforced by cake. Agreed in chat on 2026-12-18; the README lists them (section "The rules").

Decided:

1. If it can be finished, it is a task. Otherwise it is a note.
2. Any item can contain others. A task cannot be closed while a task in it is open.
3. New items wait in the inbox until someone sorts them.
4. The assignee does a task, only the owner closes it.
5. Starting a task nobody has makes it yours.
6. On its due date, a note comes back to the inbox.

Goals go as a concept. Of the 12 items tagged `goal`, 10 are areas that never end (notes containing items) and 2 can be finished (tasks with tasks in them). The tag may stay as a label, but no tag means anything to the core. Only the alias `cake rules` filters by the tag `rule`.

Subgoals: a task in a task, at any depth, each with its own date. The user worries that subgoals get lost. What does get lost is the time per nested goal in the stats, which would group by the top item of the tree. Agreed on 2026-12-19: stats for any item, grouped by its children (`cake stats -p gekkofs`, and opening a group in the dashboard).

Edge cases:

- Rule 2 looks through notes: a task in a note in a task counts. Today only direct children count. Items in the inbox and notes do not count.
- A parent whose tasks are all closed is ready again, it does not close or go to review by itself. This replaces `settle`, also the behaviour of commit 9c114d6.
- `cake done` with open tasks in it fails and names them. `cake drop` still takes the whole tree. A new open task in a closed one opens it again.
- Sync: one side closes a task, the other adds a task to it. `cake sync` opens the task again and says so.
- `cake done` by a person who is not the owner sends the task to review. The owner's agents act for the owner, so "ok <id>" in chat and then `cake done` by the agent keeps working. Closing without an ok stays a rule in the skill.
- If the owner is away: take the task over with `cake give <id> me`, then close it.
- `cake done` on a note fails: make it a task or drop it.
- `cake start` on a blocked task names what it waits for.
- Tasks with tasks in them and without assignee (14 in phd) are always in the form's inbox today. They belong there only when those are closed.

Not covered by the rules:

- Blockers, order, review limit: explained in the docs.
- Waiting for someone outside cake: a due date on the task.
- Ongoing duties: a note that contains tasks.
- Repeating tasks: left out until someone needs them.

Answered on 2026-12-19:

- `osdi` and `xurkat` (phd store) are tasks now.
- Stats per item as above: yes, built with [[no-goal-tag]].

Answered on 2026-12-21:

- Rule 1: `cake note` on a task with open tasks in it stays as it is: the note only holds them, nothing is lost.
- Rule 2: `cake review` keeps refusing while a task in it is still open: unfinished work is not ready for review.
- Rule 3: the wording stays for now ("New stateless items wait in the inbox" was considered, not clearer). `cake add --task/--note` sorts an item while adding it.
- Rule 4: all ways around it get closed: [[rule-owner-gaps]], and every field in the editor goes through the command checks: [[edit-fields]].
- Rule 6: due and deadline get a time of day in general: [[due-time]].

Not:

- The word "part" for a task in a task: one more term besides item, task and note (2026-12-19).
- A tag or the tree deciding what a goal is (implies dates, stats and exceptions).
- A `flow` setting per store: it was built and removed again.

