---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2, 89a5befd-b71b-407d-9782-a6052d24c2d3]
---
# Adoption and collaboration: handoff

State (2026-12-19): cake is being made ready for several people in one store. Rule 2 is built and accepted (rule-parts): a task stays open while a task in it is open. Waiting for the user's review: [[rules-alias]], [[review-limit]] (off by default, own config or store config), [[hook-linked]] (session-start hook in linked dirs), [[plan-pace]] (plan dates from past timers, per person). The live cake is built from 6b80a12, all tests passed.

Next: discuss [[rule-owner]] with the user, then build it after their go. Then [[note-due]], [[no-goal-tag]], ls-find and short-help, quickstart last. The design with all edge cases is [[six-rules]].

How to work: read [[rule-propose]] first. The user wants to discuss before anything changes.

Decided (2026-12-19):

- No term "part". A task that contains tasks may be called a plan; that is a word, not a type.
- Stats for any item, grouped by its children, are built with no-goal-tag.
- `osdi` and `xurkat` in phd are tasks now. Both dates have passed (8 and 11 December), nobody is assigned.

Open questions:

- `cake review` refuses while a task in it is still to do. The agent added this without asking. Keep it?
- The README example labels two tasks "a goal" and "a subgoal". Remove the labels?
- New dates for `osdi` and `xurkat`?
- The plan counts the usual wait until a review is closed as working time of the reviewer. Measure it differently?
- The plan treats a task of the user that blocks a colleague as a question, as if it blocked an agent. Change it?
- `cake note <id>` on a task with open tasks says nothing. The agent would leave it so.
- The skill tells agents to list what is new with `-A`: about 100 rows, nearly all closed items. Shorten?

Careful:

- Nothing is pushed or synced: the commits from 37be61f on and the stores are local. The file format changed twice (time per participant; states doing and dropped gone). Every other machine and the colleague need the new cake before anyone syncs.
- All five stores are migrated. Backups: `~/.local/state/cake-backup-2026-12-18` and `~/.local/state/cake-backup-2026-12-18-states`.
- The skill still describes goals and the old handoff rules; it changes with the tasks above.
