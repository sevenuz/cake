---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2, 89a5befd-b71b-407d-9782-a6052d24c2d3, 0bc469b9-160a-4067-8c10-5d27dd2f6b69]
---
# Adoption and collaboration: handoff

State (2026-12-19, end of day): cake is being made ready for several people in one store. All six rules are built. Waiting for the user's review: [[rules-alias]], [[review-limit]], [[hook-linked]], [[plan-pace]], [[rule-owner]], [[note-due]], [[no-goal-tag]]. All tests passed, the live cake is built from 72911dd.

Next: merge the Mac's work into the phd store (see Careful), before anything is synced. Then [[ls-find]] and [[overview-focus]] need a decision on the design, [[short-help]] and [[tui-keymap]] can be built, quickstart last. The design with all edge cases is [[six-rules]].

How to work: read [[rule-propose]] first. The user wants to discuss before anything changes.

Decided (2026-12-19):

- No term "part". A task that contains tasks may be called a plan; that is a word, not a type.
- Stats for any item, grouped by its children, are built with no-goal-tag.
- `osdi` and `xurkat` in phd are tasks now. Both dates have passed (8 and 11 December), nobody is assigned.

Open questions:

- `cake review` refuses while a task in it is still to do. The agent added this without asking. Keep it?
- The README example labels two tasks "a goal" and "a subgoal". Remove the labels?
- New dates for `osdi` and `xurkat`?
- Review time and blocking tasks in the plan dates: [[plan-reviews]], for later.
- `cake note <id>` on a task with open tasks says nothing. The agent would leave it so.
- The skill tells agents to list what is new with `-A`: about 100 rows, nearly all closed items. Shorten?

- `cake drop`, `cake rm` and `status: done` written in the editor get around rule 4 (only the owner closes). Close these ways?
- Due dates with a time (`L` with 30m or 2h)? The format allows it, the inbox looks only at the day.

Careful:

- 2026-12-20, on the Mac (air): the cake store merged origin; phd and bala were migrated there with the same rules as the other stores (time per participant, agents as `<person>/<agent>` in the session log, dropped items archived), bala after taking github's 3 new commits. Backups: `~/.local/state/cake-backup-2026-12-20`. Nothing pushed yet.
- Once phd is pushed, the other machine merges its own migrated phd with it; changes made the same way on both sides merge without a conflict.
- bala: github is its one remote (user, 2026-12-20). The other machine's bala on gitlab (18-19 Dec, already migrated) is merged into the Mac's bala; nothing pushed. gordofreemo needs the new cake before the push; the other machine switches its bala to github.
- habitats_tcc and the global store have no published store branch.


