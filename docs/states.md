# States

Every item is in one of five states:

| state | meaning | how it gets there |
|---|---|---|
| `inbox` | new, not sorted yet, or a note that is due | `cake add` |
| note (no status) | knowledge, an idea, a goal, a rule; nothing to do | `cake add --note`, `cake note <id>` |
| `task` | to do or in progress | `cake add --task`, `cake task <id>`, `cake start <id>` |
| `review` | finished by someone other than the owner, who checks it | `cake review <id>`, or `cake done <id>` by someone else |
| `done` | finished and accepted | `cake done <id>` by the owner |

```
 cake add ──► inbox ──► note
                │
                └─────► task ──────────────────────► done
                          │ ▲                         ▲
                   review │ │ comment                 │
                          ▼ │                         │
                         review ──────────────────────┘
```

There is no state for work in progress. It follows from the timer: a task is **running** while one runs, and **paused** when time was tracked but no timer runs (`cake ls --started`, `cake ls --paused`). What won't be done is [dropped](#dropping) into the archive.

Only the owner closes a task: `cake done` by anyone else sends it to the owner's review. An agent closes for its person, and a task nobody owns can be closed by everyone. If the owner is away, take the task over first: `cake give <id> me`. A note cannot be done: make it a task or drop it.

`cake set <state> <ids>` does the same as the command named after the state. With `-m TEXT`, `set`, `done` and `review` add a line to the item's `## Log`.

## The usual ways through

**You do it yourself.** The timer is optional. Your own work needs no review: `cake review` closes it too.

```sh
cake add tax --task -m "# Tax return"
cake start tax
cake done tax
```

**You have an idea and sort it later.** `cake` opens the form, which goes through the inbox one by one.

```sh
cake add -m "# Try a standing desk"
cake
```

**An agent does it, you check it.**

```sh
cake add parser --task --assignee ai -m "# Faster parser"
# the agent: cake start parser … cake review parser -m "changed: …"
cake done parser                              # it is fine
cake edit parser --comment "also for CSV"     # or not: back to task
```

**An agent needs your decision.** It adds a task for you that blocks its own. Your answer closes the question, and the agent's task is ready again.

**You pass it to someone else.**

```sh
cake edit parser --assignee anna    # anna does it, you still check it
cake give parser anna               # anna's from now on, also for checking
```

**A task that contains tasks is a plan.** Add them with `-p <id>`. It stays open while a task in it is open, also one inside a note. After that it is ready again and you close it.

- `cake done plan step` closes both at once.
- `cake review` needs every task in it in `review` or closed.
- A new open task in a closed plan opens the plan again, also after `cake sync`.

**It won't be done.** `cake drop parser -m "the library does it now"`

## What `cake add` creates

- `cake add -m "# Title"` creates an **inbox** item. Sorting the inbox is up to you: in the form (`cake`), or with `cake task`, `cake note` and `cake drop`.
- `--task` creates a task. Its owner is you, or the owner of its parent.
- `--note` creates a note. With `--due` it comes back to the inbox on that day.

**Not sure yet what it becomes?** Press `L` in the form's inbox and give a date, or use `cake add --note --due 2w` and `cake edit <id> --due 2w`. The item is a note until that day and then shows up in the inbox again. Sorting it there (task, note, drop or a new date with `L`) removes the old date. The inbox is shared: the form shows who an item is from when it was not you.

## Who: assignee and owner

- `assignee` (`--assignee WHO`) does the work.
- `owner` (`--owner WHO`) checks it in `review` and closes it.
- The owner also decides whose agents may take an `ai` task: only theirs. A task without owner (`--owner -`) is open to everyone's.
- New tasks take over the owner of their parent, so what is in an item you own stays with you and your agents.
- `WHO` is `me` (you), `ai` (any agent), a person or an agent name, or `-` for nobody.

## Ready

A task is **ready** when:

- it is a `task`,
- none of its `blocked_by` items is open, and
- no task in it is open.

`cake ready` lists the ready tasks you can take, by score:

- **you** see tasks assigned to you, and those you own or nobody owns. Tasks for another person are left out: cake knows everyone who owns an item or tracked time in the store, and those named in `people` (store config). `cake ready -A` lists everyone's, `--assignee WHO` someone's.
- **an agent** sees tasks assigned to it or to `ai` that its person owns or nobody owns.
- while someone else's timer runs on a task, it is not listed.

`cake start` makes a task without owner yours, and one without assignee too. A paused task therefore stays with you, and your agents can continue it. `cake give <id> anna` hands it over: anna becomes assignee and owner, your timer stops. With `cake edit <id> --assignee anna`, anna does it and you still check it. To give it back to everyone: `--owner -`. Starting a task that is blocked works, and cake names what it waits for. If two people start the same open task before a sync, `cake sync` reports it.

While `max_review` items you own or nobody owns wait in `review`, `cake ready` gives your agents nothing and `cake start` refuses. The limit is off by default (`-1`); set it in your own config for all stores or in the store's config, which wins.

## Dropping

`cake drop <id> -m "why"` is for what won't be done. The item and everything below it move to the archive, and their timers stop. Views skip the archive, stats count it.

- `cake ls --archive --status dropped` lists dropped items, `cake show <id>` finds them.
- `cake archive --back <id>` brings an item back as it was.
- `cake archive` without an id moves subtrees that were done long ago.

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

`cake stats` and the dashboard count your time, your agents' time and, where other people work in the store, theirs under `others`. The time is listed per top item of the tree; `cake stats -p <id>` lists it per item in `<id>`, at any depth. In the dashboard's pie, Enter opens an item the same way and Backspace goes back.

## Order

`ls`, `ready` and the form show items by score, highest first. Points come from:

- the deadline and the due date (closer is more),
- the items waiting on this one (`blocked_by`),
- the priority,
- the age.

The priority is a number, and a higher number comes first: `--prio 3` comes before `--prio 1`, and any number works. A child without its own priority takes the nearest parent's. Each step is worth `score.per_prio` points (default 10).

## Plan dates

The targets view of the dashboard's gantt plans all open tasks from now on and compares the end with the deadline or due date. Notes are not in it: their due date only brings them back to the inbox.

A task is done by its assignee, without one by its owner, else by you. Each person does one task at a time, as long as its estimate. What someone else than the owner did then waits for the owner, who reviews one at a time, as long as their reviews usually take.

Agent tasks follow the pace of the owner's agents (yours for a task without owner), from their timers of the last 30 days in this store, or since their first timer if that is later:

- **Tasks at once:** the average while any agent worked, rounded, at least 1. `max_review` still limits it.
- **Length:** the estimate times the usual ratio of tracked time to estimate (the median of done tasks).
- **Hours per day:** the work is spread over days as before. With 2 hours of agent work per day, a task of 4 hours takes 2 days.

Each needs at least 5 timers, or 5 done tasks with an estimate. Without them agents do one task at a time, as long as estimated, around the clock. A task without an estimate counts as long as the median of done ones, else 1 hour. The length next to an item is work, its bar is calendar time.
