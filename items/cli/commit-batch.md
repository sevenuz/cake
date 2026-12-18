---
id: commit-batch
status: task
parent: "[[cli]]"
created: 2026-12-17T17:53:55+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
assignee: sevenuz
owner: sevenuz
---
# Many item changes in one commit

Context: every change through cake is one git commit. The layout reformat (2026-12-17) edited 297 item bodies and made 297 commits across three stores, because `edit -m` takes one body for one item. The user asked earlier whether cake makes too many commits ([[commit-count]]).

Why: bulk changes by agents or scripts flood the history (and the form's news) with one commit per item, although git and the remote cope with the size.

Change (to design): a way to apply many changes as one commit, e.g. a `cake batch` that reads several commands (or JSON edits) from stdin and commits once, or a session env var that defers the commit to an explicit `cake commit`. Decide which one fits the CLI and agents best.

Done when: a design is agreed; then a task to build it.

Not: squashing history after the fact (rewrites what others may have pulled).
