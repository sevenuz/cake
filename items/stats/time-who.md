---
id: time-who
status: done
tags: [collab]
parent: "[[stats]]"
created: 2026-12-18T20:38:37+01:00
by: claude-code
commits: [6615c37, 6515c84]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
closed: 2026-12-19T00:31:22+01:00
assignee: claude-code
owner: sevenuz
prio: 9
estimate: 1h
time:
  sevenuz/claude-code:
    - 2026-12-18T20:38:38+01:00/2026-12-18T20:42:06+01:00
    - 2026-12-18T20:44:53+01:00/2026-12-18T20:44:53+01:00
tokens_in: 10
tokens_out: 16850
tokens_cache_read: 1178779
tokens_cache_write: 42841
---
# Tracked time per participant

Context: an item's tracked time is a list of intervals without a name. Stats guess the person from the assignee, so a colleague's work counts as one of your agents', and two people cannot run a timer on one item.

Why: in a shared store nobody can see who spent which time.

Decided (user, 2026-12-18): one list per participant in the item header, without the session (the header and the session log already record sessions):

```yaml
time:
  jul:
    - 2026-12-18T10:00:00+01:00/2026-12-18T11:00:00+01:00
  jul/claude-code:
    - 2026-12-18T10:05:00+01:00/2026-12-18T10:40:00+01:00
```

- A person is their name, an agent is `<person>/<agent>`; the session log uses the same names.
- Everyone has their own running timer on an item. Two parallel runs of one person's same agent on one item share a timer.
- `cake stop` stops your own timer; on an item where only your agents run, theirs. Never someone else's.
- Stats: you, your agents, and others (other people and their agents).
- Sync joins the lists per participant.
- A one-off script moves all stores to the new format; who it was comes from the assignee.

Done when: two people track time on one item at once, sync keeps both, and stats show a colleague under others; all stores of the user are migrated.

Not: a name on every interval (repeats it); reading the old format.

## Log
- 2026-12-18 changed: time per participant in items, session log, stats, timeline, form and hook; five stores migrated; try: cake start on one item as two people, cake stats
