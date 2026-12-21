---
id: adoption-handoff
tags: [handoff]
parent: "[[adoption]]"
created: 2026-12-18T23:46:35+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2, 89a5befd-b71b-407d-9782-a6052d24c2d3, 0bc469b9-160a-4067-8c10-5d27dd2f6b69]
---
# Adoption and collaboration: handoff

State (2026-12-21, end of day): the six rules are built; the ways around rule 4 are closed. [[edit-fields]] is done: every field written in the editor goes through the checks of its command. [[rule-owner-gaps]] waits for the user's review: dropping or removing someone else's task is refused (take it over with `cake give` first, which is logged), only the owner changes the owner, `cake sync` reports tasks closed by someone else than their owner. Decisions on rules 1, 2, 3 and 6 are in [[six-rules]]. The live cake is built from afcd299 (main, not pushed).

Next: the user reviews [[rule-owner-gaps]]. Then agree on [[due-time]] (stored form, `L` in the form, time zones) and decide [[owner-person]] and [[sync-author]]. After that as before: [[ls-find]] and [[overview-focus]] need a design decision, [[short-help]] and [[tui-keymap]] can be built, [[quickstart]] last.

How to work: read [[rule-propose]] first. The user wants to discuss before anything changes.

Open questions:

- The skill does not mention yet that `cake drop` and `cake rm` refuse someone else's task (take it over with `cake give` first). Wording to agree, then one line in the skill.
- The README example labels two tasks "a goal" and "a subgoal". Remove the labels?
- New dates for `osdi` and `xurkat` (phd)?
- Review time and blocking tasks in the plan dates: [[plan-reviews]], for later.
- The skill tells agents to list what is new with `-A`: about 100 rows, nearly all closed items. Shorten?
- In phd, `split` and `split-table` were opened again by sync (rule 2): `split-nocache` in them is still open.

Careful:

- 2026-12-20/21, on the Mac (air): all stores are migrated and pushed: cake, phd (gitlab) and bala (github). bala's gitlab copy from the other machine (18-19 Dec) is merged in. Backups: `~/.local/state/cake-backup-2026-12-20`.
- The other machine: update cake before its next sync; its bala `.cake` should track github's `cake/main` instead of gitlab, then gitlab's `cake/main` can be deleted; its own migrated phd merges with the pushed one on the next sync (2 items without assignee may conflict on `time:`).
- gordofreemo (bala) needs the new cake: bala on github is in the new format.
- Code: local main has the PR #1 merge commit from origin (c4a0aa8, edit-rename by Andrew Geyko) plus b9c612c, 912f74d, afcd299; nothing of these three pushed.
- habitats_tcc and the global store have no published store branch.
