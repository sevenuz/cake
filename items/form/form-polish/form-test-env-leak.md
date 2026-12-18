---
id: form-test-env-leak
status: done
parent: "[[form-polish]]"
created: 2026-11-14T22:49:48+01:00
by: claude-code
commits: [1ba1b77]
sessions: [cce3e92b-a15e-4436-ae00-939981d6ff10, eb1412a2-56ac-4478-9717-6ebac99000ac, 1ed9be18-ebbd-4e14-8abc-cf08798df82d]
closed: 2026-11-21T13:35:08+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-11-21T01:57:54+01:00/2026-11-21T02:01:48+01:00
tokens_in: 9
tokens_out: 1783
tokens_cache_read: 950237
tokens_cache_write: 3466
---
# Form tests pick up the developer's git name and session

- why: the scenario test (tests/form_scenarios.py) runs cake with the developer's environment; owner comes from the git user name and the agent session id from CLAUDE_CODE_SESSION_ID, so results depend on who runs it
- seen: a review item got owner sevenuz instead of jul and failed to show in the review module; worked around by setting the owner by hand
- fix: the test env sets the user explicitly and removes session and agent variables (GIT_*, CLAUDE_CODE_SESSION_ID, CAKE_SESSION)
- done when: the test passes the same with another git user and inside a Claude session; the manual owner workaround is gone

## Log
- 2026-11-21 changed: the form scenarios get their own git config (user jul), no AI_AGENT, CAKE_SESSION, CLAUDE_CODE_SESSION_ID or CAKE_STORE (also in the tmux runs); the manual owner workaround is gone; passes inside a Claude session. try: cargo test --test form
