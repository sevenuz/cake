---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
---
# Adoption and collaboration: handoff

State (2026-12-18): cake is being made ready for several people in one store. Built and waiting for the user's review: sync-merge, time-who, ready-who, sync-ask, simple-flow (and the older layout-format, layout-reformat). The six rules are agreed and in the README, but cake does not enforce all of them yet. All tests passed at the last code change (9c114d6); the live cake is built from it.

Next: the user reviews; then build [[rule-parts]], [[rule-owner]], [[note-due]], [[no-goal-tag]]. The design with all edge cases is [[six-rules]]. After that ls-find and short-help, quickstart last.

Open questions, ask these first:

- How to keep subgoals visible: stats for any item, grouped by its children? (proposed)
- May `osdi` and `xurkat` in phd become tasks? Not before the user says so.

Careful:

- Nothing is pushed or synced: the commits from 37be61f on and the stores are local. The file format changed twice (time per participant; states doing and dropped gone). Every other machine and the colleague need the new cake before anyone syncs.
- All five stores are migrated. Backups: `~/.local/state/cake-backup-2026-12-18` and `~/.local/state/cake-backup-2026-12-18-states`.
- At 8 waiting reviews `cake ready` gives agents nothing; 7 wait now.
- The skill still describes goals, automatic review of parents and the old handoff rules; it changes with the tasks above.
