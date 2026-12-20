---
id: sync-author
status: task
tags: [collab]
parent: "[[sync]]"
created: 2026-12-21T00:59:10+01:00
by: claude-code
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
assignee: claude-code
owner: sevenuz
estimate: 2h
---
# Sync report: closer by cake user, not git author

Context: since 912f74d `cake sync` reports a task that pulled commits closed when its owner did not close it ("one was closed by carol, not by its owner jul", [[rule-owner-gaps]]). It takes the closer from the git author of the last pulled commit on the item and compares it with the owner, which is a cake user name.

Why: both names are the same only while nobody sets `user:` in their cake config. With `user: jul` and git name "Julius Athenstaedt", every task jul closes on one machine is reported on the other as closed by someone else.

Change, to agree first: options are (a) cake commits under the cake user name (`git -c user.name=<user>` on its own commits), (b) the closer is written into the item when it is closed (a `closed_by` header field), (c) the report maps git names to cake users through the store config `people`.

Done when: a test with `user:` set differing from the git name syncs a task its owner closed without a report, and one closed by someone else with one.
