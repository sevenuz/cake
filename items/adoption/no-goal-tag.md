---
id: no-goal-tag
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2]
assignee: claude-code
owner: sevenuz
prio: 7
---
# Goals without a special tag

Context: stats and the plan treat notes tagged `goal` in a special way, see [[six-rules]].

Why: a tag should only be a label.

Change: stats group by the top item of the tree, and `cake stats -p <id>` groups by the children of any item, so subgoals stay visible; a group opens the same way in the dashboard (agreed 2026-12-19). Also: the plan shows every task with a date, `cake rules` lists only notes tagged `rule`. Check the skill: it uses goal notes for filing, handoffs and rules.

Done when: nothing in the core reads the tag `goal`, and the time per nested goal shows in `cake stats -p` and the dashboard.
