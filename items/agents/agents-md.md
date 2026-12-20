---
id: agents-md
status: done
parent: "[[agents]]"
created: 2026-11-18T17:14:29+01:00
by: claude-code
commits: [5490a50]
sessions: [0282881a-f64f-4b2f-ba4d-30f5d674e657, e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
closed: 2026-11-18T21:56:06+01:00
assignee: claude-code
owner: sevenuz
estimate: 30m
time:
  sevenuz/claude-code:
    - 2026-11-18T17:14:29+01:00/2026-11-18T17:14:55+01:00
tokens_in: 12
tokens_out: 5036
tokens_cache_read: 1230362
tokens_cache_write: 7474
---
# Dev rules: AGENTS.md instead of the skill

Context: rules for developing cake (git history, tests, live binary) went into the cake skill, which is also used on other machines and for other stores; some lived only in one machine's agent memory.

Why: the skill should only say how to use cake; rules for working on cake belong to the repo.

Change: AGENTS.md at the repo root (CLAUDE.md imports it) with the dev rules; the skill keeps a generic git line; dev rules leave the agent memory.

Done when: the skill has no cake-dev rule and AGENTS.md has them all.

## Log
- 2026-11-18 changed: AGENTS.md (principles, git, before a commit, live binary, TUI checks), CLAUDE.md imports it; the skill's git line is generic now (the repo's rules, else commit on the current branch); try: read AGENTS.md
