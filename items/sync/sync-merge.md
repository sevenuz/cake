---
id: sync-merge
status: done
tags: [git, collab]
parent: "[[sync]]"
created: 2026-10-27T12:30:10+01:00
by: claude-code
commits: [37be61f]
sessions: [69b1d969-f2c3-4f41-b58d-a996441f99e2, 81954e9f-9185-4d55-a366-5581de2aacd6, eb1412a2-56ac-4478-9717-6ebac99000ac, 1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9, 3486ed8a-03dc-4296-9221-40e3c64ba253]
closed: 2026-12-19T00:31:49+01:00
assignee: claude-code
owner: sevenuz
prio: 10
estimate: 30m
time:
  sevenuz/claude-code:
    - 2026-12-18T19:58:01+01:00/2026-12-18T20:03:51+01:00
tokens_in: 12
tokens_out: 25293
tokens_cache_read: 870289
tokens_cache_write: 59783
---
# Merge driver for sync conflicts

Context: two people who changed the same item between syncs often got a git conflict, also when the changes had nothing to do with each other.

Why: normal teamwork broke `cake sync`, and markers in the header made the item unreadable for cake.

Change: `cake sync` merges item files itself. It names its own hidden subcommand `merge-driver` as git's merge driver on the command line of that one merge, so nobody sets anything up beyond a current cake.

Header, per field (a field only one side changed takes that side):

- `tags`, `blocked_by`, `commits`, `sessions`, free lists: adds and removes of both sides apply.
- `status`: closed wins over open, the later close over the earlier, else the one further along.
- `time`: both sides are kept. At most one timer runs: with two, the one started first stays and sync says so.
- numbers in free fields (tokens): the increases of both sides are added.
- other fields changed on both sides: the side that syncs second wins, sync prints the value it did not keep.

Body: new entries under `## Log` of both sides stay, by date. Text above is merged by lines.

Still a conflict: both changed the same lines above the log, edited old log entries in an overlapping way, created two items with the same id, or moved one item under two parents.

Removed on one side and changed on the other: the changed item stays, sync says so.

Not: setup in `cake init` or a committed `.gitattributes`; automatic resolution of overlapping text; rebase.

## Log
- 2026-12-18 changed: cake sync merges items both sides changed; tests and clippy pass, release built; try: tag an item in one clone, close it in the other, cake sync in both
