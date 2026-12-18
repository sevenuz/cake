---
id: ls-find
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-17T17:24:31+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: sevenuz
owner: sevenuz
prio: 8
---
# Find notes and tasks in cake ls without flags

Context: a new user could not find their note with `cake ls`: notes are mixed into the tree and only `--status note` filters them. The query syntax of [[tui-filter-design]] (`is:note #doc @me`) is too unusual for a CLI.

Why: finding what you wrote is the first thing a new user tries.

Change (proposal, to decide): positional words as in common CLIs. A first word that names a kind filters by it: `cake ls notes`, `cake ls tasks`, `cake ls inbox`, `cake ls review`, `cake ls done`. Other words search title and body: `cake ls notes paper`. Flags stay for the rest (`-t`, `-p`, `--mine`). The TUI filter keeps its own prompt syntax, but the same words work there too.

Done when: decided with the user; then a task to build it.

Not: the `is:`/`#`/`@` tokens on the command line (shell quoting, unusual).
