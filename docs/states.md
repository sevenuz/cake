# States

Every item has one status, or none: an item without a status is a note.

```
 cake add ──► inbox ──(you sort it)──► note | task | dropped
                                             │
                      task ──start──► doing ──review──► review ──done──► done
                        ▲                                  │
                        └────────── comment ◄──────────────┘
```

| status | meaning | how it gets there |
|---|---|---|
| `inbox` | new, not sorted yet | `cake add` without `--task` or `--note` |
| none (note) | knowledge, an idea, a goal, a rule; nothing to do | `cake add --note`, `cake note <id>` |
| `task` | to do | `cake add --task`, `cake do <id>`, a comment on work in `doing` or `review` |
| `doing` | in progress, the timer runs | `cake start <id>` |
| `review` | finished, the owner checks it | `cake review <id>`, or by itself (below) |
| `done` | finished and accepted | `cake done <id>` |
| `dropped` | not done, and it won't be | `cake drop <id>` |

`cake set <status> <ids>` sets any status directly. `-m TEXT` adds a line to the item's `## Log`.

## What `cake add` creates

- `cake add -m "# Title"` creates an **inbox** item. Sorting the inbox is up to you: in the form (`cake`), or with `cake do`, `cake note` and `cake drop`.
- `--task` creates a task. Its owner is you, or the owner of its parent.
- `--note` creates a note.

## Who: assignee and owner

- `assignee` (`--assignee WHO`) does the work.
- `owner` (`--owner WHO`) checks it in `review` and closes it.
- `WHO` is `me` (you), `ai` (any agent), a person or an agent name, or `-` for nobody.

## Ready

A task is **ready** when:

- it is `task` or `doing`,
- none of its `blocked_by` items is open, and
- it has no open work children.

`cake ready` lists ready tasks by score. For an agent it lists only the tasks assigned to that agent or to `ai`. While `max_review` items (store config, default 8, -1 turns it off) wait in `review`, `cake ready` gives agents nothing and `cake start` refuses.

A task with work children is a plan. When all of its children are closed, the plan goes to `review` by itself.

## Comments

`cake edit <id> --comment TEXT` adds `comment (<who>, <date>): TEXT` to the item's `## Log`. If the item was in `doing` or `review`, it goes back to `task` for its assignee.

## Timer

`cake start` sets `doing` and starts the timer. `cake stop` stops the timer and the item stays `doing`. `cake review` and `cake done` stop a running timer.

## Order

`ls`, `ready` and the form show items by score, highest first. Points come from:

- the deadline and the due date (closer is more),
- the items waiting on this one (`blocked_by`),
- the priority,
- the age.

The priority is a number, and a higher number comes first: `--prio 3` comes before `--prio 1`, and any number works. A child without its own priority takes the nearest parent's. Each step is worth `score.per_prio` points (default 10). Stores from before this change used `priority: 1` (high) to `3` (low). cake reads those reversed, as `prio` 3 to 1, and writes `prio` from then on.
