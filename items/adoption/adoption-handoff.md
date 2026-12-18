---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2]
---
# Adoption and collaboration: handoff

State (2026-12-19): cake is being made ready for several people in one store. Rule 2 is built and accepted (rule-parts): a task stays open while a task in it is open. Waiting for the user's review: sync-merge, time-who, ready-who, sync-ask, simple-flow, layout-format, layout-reformat. All tests passed at bec41fb, the live cake is built from it.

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
- Should the skill tell agents to read the rules at every session start, and should the session-start hook hand them over? Today the skill asks for it, nothing enforces it.
- `cake note <id>` on a task with open tasks says nothing. The agent would leave it so.
- The skill tells agents to list what is new with `-A`: about 100 rows, nearly all closed items. Shorten?

Careful:

- Nothing is pushed or synced: the commits from 37be61f on and the stores are local. The file format changed twice (time per participant; states doing and dropped gone). Every other machine and the colleague need the new cake before anyone syncs.
- All five stores are migrated. Backups: `~/.local/state/cake-backup-2026-12-18` and `~/.local/state/cake-backup-2026-12-18-states`.
- At 8 waiting reviews `cake ready` gives agents nothing; 7 wait now, so one more task fits.
- The skill still describes goals and the old handoff rules; it changes with the tasks above.
