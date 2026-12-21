---
id: rules-alias
status: done
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T00:41:21+01:00
by: claude-code
commits: [81b8793]
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:31:33+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-19T00:41:21+01:00/2026-12-19T00:43:27+01:00
tokens_in: 4
tokens_out: 3547
tokens_cache_read: 161503
tokens_cache_write: 9559
---
# Fewer aliases, rules that show what applies

Context: the default aliases and `cake rules` were reviewed in chat on 2026-12-19.

Why: `check`, `do` and `todo` repeat other commands. `cake rules` also lists goals, which hides the rules, and shows nothing in a dir linked to an item.

Change: the aliases `check`, `do` and `todo` are gone; use `cake ls --status review` and `cake task`. `cake rules` lists only notes tagged `rule`. Without an id in a linked dir it takes the linked item. The session-start hook for Claude Code names the titles of the rules, not their text.

Done when: tests cover it, docs and skill name only commands that exist.

## Log
- 2026-12-19 changed: aliases check, do and todo removed; cake rules lists only rules and follows the linked dir; the session-start hook names rule titles; try: cake rules
