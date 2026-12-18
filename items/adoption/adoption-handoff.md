---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2]
---
# Adoption and collaboration: handoff

State (2026-12-19): cake is being made ready for several people in one store. Built and waiting for the user's review: sync-merge, time-who, ready-who, sync-ask, simple-flow, rule-parts (and the older layout-format, layout-reformat). The six rules are agreed and in the README, but cake does not enforce all of them yet. All tests passed at the last code change (d9b2df8); the live cake is built from it.

Next: the user reviews; then build [[rule-owner]], [[note-due]], [[no-goal-tag]]. The design with all edge cases is [[six-rules]]. After that ls-find and short-help, quickstart last.

Open questions, ask these first:

- How to keep subgoals visible: stats for any item, grouped by its children? (proposed)
- May `osdi` and `xurkat` in phd become tasks? Not before the user says so.

Careful:

- Nothing is pushed or synced: the commits from 37be61f on and the stores are local. The file format changed twice (time per participant; states doing and dropped gone). Every other machine and the colleague need the new cake before anyone syncs.
- All five stores are migrated. Backups: `~/.local/state/cake-backup-2026-12-18` and `~/.local/state/cake-backup-2026-12-18-states`.
- 8 reviews wait, the limit: `cake ready` gives agents nothing and `cake start` refuses until the user reviewed some.
- The skill still describes goals and the old handoff rules; it changes with the tasks above.


