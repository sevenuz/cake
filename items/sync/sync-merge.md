---
id: sync-merge
status: doing
tags: [git, collab]
parent: "[[sync]]"
created: 2026-10-27T12:30:10+01:00
by: claude-code
sessions: [69b1d969-f2c3-4f41-b58d-a996441f99e2, 81954e9f-9185-4d55-a366-5581de2aacd6, eb1412a2-56ac-4478-9717-6ebac99000ac, 1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: claude-code
owner: sevenuz
prio: 10
estimate: 30m
time:
  - 2026-12-18T19:58:01+01:00/
---
# Merge driver for sync conflicts

Context: two people who change the same item between syncs often get a git conflict, also when the changes have nothing to do with each other. Checked 2026-12-18 with two clones: a tag against a close, and two comments on one item, both stop the sync with conflict markers.

Why: normal teamwork breaks `cake sync`, and markers in the header make the item unreadable for cake until someone repairs it by hand.

Change (proposal, open points below): cake merges item files itself. `cake sync` calls `git merge` with `-c merge.cake.driver=…` (its own binary, a hidden subcommand `cake merge-driver BASE OURS THEIRS`) and `-c core.attributesFile=…` (item files use that driver). Nothing is written to the store or the git config, so nobody has to set anything up beyond a current cake. Checked with git 2.56: works, also when one side moved the file.

Header, per field (a field only one side changed takes that side):

- `tags`, `blocked_by`, `commits`, `sessions`: adds and removes of both sides apply.
- `status` and `closed` together: closed wins over open; both closed: the later one; both open: the one further along (inbox, task, doing, review). A closed item has no running timer.
- `time`: union by start; the same start stopped on one side: stopped. At most one running interval, always last (the parser requires it).
- numbers in free fields (tokens): the increases of both sides are added. Free lists: like `tags`.
- other fields (`assignee`, `owner`, `due`, `deadline`, `prio`, `estimate`, `parent`, free text), changed differently: the side that syncs second wins, and sync prints the value it replaced.
- `id`, `created`, `by`: never change.

Body:

- below `## Log`: entries of both sides are kept, new ones sorted by date. If a side edited old entries, the normal text merge is used.
- above `## Log`: `git merge-file`. Only an overlap there leaves markers, in the body only, so the header stays readable. The error names the item and the next step.

Edge cases:

- removed on one side, changed on the other (git does not call the driver): the changed item stays, sync says so.
- two different items created with the same id (no base, different `created`): a conflict, never blended.
- moved under two different parents: a conflict at first; solve it only if it happens.
- a file that does not parse: the normal text merge.
- someone with an older cake, or a plain `git merge`: text merge as today, no damage.

Done when: the two-clone scenarios in tests/sync.rs (tag/done, comment/comment, time/time, remove/tag, done/start) sync without a conflict, an overlapping body edit still conflicts, and each field rule has a unit test.

Not: driver setup in `cake init` or a committed `.gitattributes` (every clone would need a step); automatic resolution of overlapping body text (loses someone's words); rebase (rewrites history).
