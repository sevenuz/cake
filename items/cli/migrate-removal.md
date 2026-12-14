---
id: migrate-removal
status: doing
parent: "[[cli]]"
created: 2026-12-15T00:47:21+01:00
by: claude-code
sessions: [035d564d-a24a-4461-aca6-587f1e2d60f9]
assignee: claude-code
owner: sevenuz
time:
  - 2026-12-15T00:47:21+01:00/
---
# Migrations out of the code

Context: cake had five migrations: `cake migrate` (workflow tags, token usage, prio), the automatic move of old store layouts into `.cake/`, and reading `status: todo` and the old `priority` key.
Why: the user is the only user and all their stores are on the current format; the code only costs upkeep.
Change: remove `cake migrate`, the layout move, and the read conversions for `todo` and `priority`; the `--todo` flag and the `todo` alias (set task) stay, they are input names, not file formats.
Done when: no migration code left, tests pass, all stores still load.
Not: keeping migrations for other users (there are none). Rule for later format changes: migrate the user's stores, then delete the migration in the same round.
