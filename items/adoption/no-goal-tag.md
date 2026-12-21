---
id: no-goal-tag
status: done
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-18T23:46:34+01:00
by: claude-code
commits: [72911dd]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253, d4cbba22-55e7-4ce8-840e-8af432e71bf2, 89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:31:30+01:00
assignee: claude-code
owner: sevenuz
prio: 7
time:
  sevenuz/claude-code:
    - 2026-12-19T01:21:40+01:00/2026-12-19T01:24:11+01:00
tokens_in: 10
tokens_out: 3906
tokens_cache_read: 1657842
tokens_cache_write: 16388
---
# Goals without a special tag

Context: stats and the plan treat notes tagged `goal` in a special way, see [[six-rules]].

Why: a tag should only be a label.

Change: stats group by the top item of the tree, and `cake stats -p <id>` groups by the children of any item, so subgoals stay visible; a group opens the same way in the dashboard (agreed 2026-12-19). Also: the plan shows every task with a date, `cake rules` lists only notes tagged `rule`. Check the skill: it uses goal notes for filing, handoffs and rules.

Done when: nothing in the core reads the tag `goal`, and the time per nested goal shows in `cake stats -p` and the dashboard.

## Log
- 2026-12-19 changed: stats per top item, cake stats -p <id> per item in it, the pie opens items with Enter, notes are not in the plan, skill and docs follow; try: cake stats -p adoption --period month
