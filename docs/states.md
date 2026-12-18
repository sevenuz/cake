# States

Every item has one status, or none: an item without a status is a note.

```
 cake add ──► inbox ──(you sort it)──► note | task
                                              │
                      task ──review──► review ──done──► done
                        ▲                 │
                        └──── comment ◄───┘
```

| status | meaning | how it gets there |
|---|---|---|
| `inbox` | new, not sorted yet | `cake add` without `--task` or `--note` |
| none (note) | knowledge, an idea, a goal, a rule; nothing to do | `cake add --note`, `cake note <id>` |
| `task` | to do or in progress | `cake add --task`, `cake do <id>`, `cake start <id>`, a comment on work in `review` |
| `review` | finished, the owner checks it | `cake review <id>`, or by itself (below) |
| `done` | finished and accepted | `cake done <id>` |

Whether someone works on a task follows from its tracked time: it is **running** while a timer runs, and **paused** when there is time on it but no timer. `cake ls --started` and `cake ls --paused` list them.

`cake set <status> <ids>` sets any status directly. `-m TEXT` adds a line to the item's `## Log`.

## Dropping

`cake drop <id> -m "why"` is for what won't be done. The item and everything below it move to the archive, and their timers stop. Views skip the archive, stats count it.

- `cake ls --archive --status dropped` lists dropped items, `cake show <id>` finds them.
- `cake archive --back <id>` brings an item back as it was.
- `cake archive` without an id moves subtrees that were done long ago.

## A shorter flow

A store can leave out `inbox` and `review`, separately for people and agents, in its config (`cake config --store`):

```hjson
flow: {
  people: ["task", "done"]
  agents: ["inbox", "task", "review", "done"]
}
```

Without `inbox`, new items are tasks right away. Without `review`, `cake review` closes the item. A plan whose children are all closed goes to review if an agent tracked time in it, else it follows the flow for people. `task` and `done` cannot be left out.

## What `cake add` creates

- `cake add -m "# Title"` creates an **inbox** item. Sorting the inbox is up to you: in the form (`cake`), or with `cake do`, `cake note` and `cake drop`.
- `--task` creates a task. Its owner is you, or the owner of its parent.
- `--note` creates a note.

## Who: assignee and owner

- `assignee` (`--assignee WHO`) does the work.
- `owner` (`--owner WHO`) checks it in `review` and closes it.
- The owner also decides whose agents may take an `ai` task: only theirs. A task without owner (`--owner -`) is open to everyone's.
- New tasks take over the owner of their parent, so a goal you own stays with you and your agents.
- `WHO` is `me` (you), `ai` (any agent), a person or an agent name, or `-` for nobody.

## Ready

A task is **ready** when:

- it is a `task`,
- none of its `blocked_by` items is open, and
- it has no open work children.

`cake ready` lists the ready tasks you can take, by score:

- **you** see tasks assigned to you, and those you own or nobody owns. Tasks for another person are left out: cake knows everyone who owns an item or tracked time in the store, and those named in `people` (store config). `cake ready -A` lists everyone's, `--assignee WHO` someone's.
- **an agent** sees tasks assigned to it or to `ai` that its person owns or nobody owns.
- while someone else's timer runs on a task, it is not listed.

`cake start` makes a task without owner yours, and one without assignee too. A paused task therefore stays with you, and your agents can continue it. `cake give <id> anna` hands it over: anna becomes assignee and owner, your timer stops. With `cake edit <id> --assignee anna`, anna does it and you still check it. To give it back to everyone: `--owner -`. If two people start the same open task before a sync, `cake sync` reports it.

While `max_review` items you own or nobody owns (store config, default 8, -1 turns it off) wait in `review`, `cake ready` gives your agents nothing and `cake start` refuses.

A task with work children is a plan. When all of its children are closed, the plan goes to `review` by itself.

## Comments

`cake edit <id> --comment TEXT` adds `comment (<who>, <date>): TEXT` to the item's `## Log`. If the item was in `review`, it goes back to `task` for its assignee.

## Timer

`cake start` starts your timer, `cake stop` stops it. `cake review`, `cake done` and `cake drop` stop every running timer on the item.

Time is kept per participant: a person by name, an agent as `<person>/<agent>`. Several can track time on one item at once. `cake stop <id>` stops your own timer, or your agents' where you have none, never someone else's.

```yaml
time:
  jul:
    - 2026-12-18T10:00:00+01:00/2026-12-18T11:00:00+01:00
  jul/claude-code:
    - 2026-12-18T10:05:00+01:00/2026-12-18T10:40:00+01:00
```

`cake stats` and the dashboard count your time, your agents' time and, where other people work in the store, theirs under `others`.

## Order

`ls`, `ready` and the form show items by score, highest first. Points come from:

- the deadline and the due date (closer is more),
- the items waiting on this one (`blocked_by`),
- the priority,
- the age.

The priority is a number, and a higher number comes first: `--prio 3` comes before `--prio 1`, and any number works. A child without its own priority takes the nearest parent's. Each step is worth `score.per_prio` points (default 10).
