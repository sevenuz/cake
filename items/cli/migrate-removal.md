---
id: migrate-removal
status: done
parent: "[[cli]]"
created: 2026-12-15T00:47:21+01:00
by: claude-code
commits: [604e658]
sessions: [035d564d-a24a-4461-aca6-587f1e2d60f9, e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
closed: 2026-12-15T00:50:35+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-15T00:47:21+01:00/2026-12-15T00:50:02+01:00
tokens_in: 30
tokens_out: 7918
tokens_cache_read: 2609933
tokens_cache_write: 19261
---
# Migrations out of the code

Context: cake had five migrations: `cake migrate` (workflow tags, token usage, prio), the automatic move of old store layouts into `.cake/`, and reading `status: todo` and the old `priority` key.

Why: the user is the only user and all their stores are on the current format; the code only costs upkeep.

Change: remove `cake migrate`, the layout move, and the read conversions for `todo` and `priority`; the `--todo` flag and the `todo` alias (set task) stay, they are input names, not file formats.

Done when: no migration code left, tests pass, all stores still load.

Not: keeping migrations for other users (there are none). Rule for later format changes: migrate the user's stores, then delete the migration in the same round.

## Log
- 2026-12-15 changed: removed cake migrate (workflow, usage, prio), the automatic old-layout move, and reading status todo, kind and priority; habitats_tcc's 7 todo items rewritten as task first; --todo flag and todo alias stay (input names); AGENTS.md rule: format changes migrate the stores once, no migration code stays; all 5 stores load with the release build; try: cake ls in each store
