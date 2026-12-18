---
id: ready-who
status: done
tags: [collab]
parent: "[[stats]]"
created: 2026-12-18T21:50:52+01:00
by: claude-code
commits: [7cadaf0, 9c89964]
sessions: [3486ed8a-03dc-4296-9221-40e3c64ba253]
closed: 2026-12-19T00:30:15+01:00
assignee: claude-code
owner: sevenuz
prio: 10
time:
  sevenuz/claude-code:
    - 2026-12-18T21:50:52+01:00/2026-12-18T21:53:36+01:00
tokens_in: 6
tokens_out: 8705
tokens_cache_read: 297825
tokens_cache_write: 20400
---
# Ready list per person: own, own agents and open tasks

Context: `cake ready` shows a person everyone's tasks, and every agent sees all tasks assigned to `ai`, whoever owns them.

Why: with two people in a store both sides' agents take the same task, and a person cannot see what is theirs.

Decided (user, 2026-12-18): the owner decides whose agents may take a task; a person sees their own, their agents' and open tasks.

Change:

- An agent gets tasks assigned to it or to `ai` whose owner is its person or nobody.
- A person gets tasks assigned to them, and those they own or nobody owns, unless assigned to another person from the store config `people`. `cake ready -A` shows everyone's.
- A task is not ready for you while someone else's timer runs on it.
- `cake start` claims: a task without owner gets the starter's person as owner, one without assignee gets the starter. So a paused task stays with whoever began it, and their own agents can continue it.
- `cake add --owner -` creates an open task.
- The review brake counts only reviews you own or nobody owns. The dashboard's ai queue and the form's hint follow the same rule.
- Both sides claim the same open task before a sync: sync reports both owners.

Done when: tests with two people and their agents cover each rule.

Not: a separate setting for who may take what; syncing inside `cake start`, it would make every start wait for the network.

## Log
- 2026-12-18 changed: cake ready shows own, own agents' and open tasks (-A: everyone's), cake start claims open tasks, only your own reviews stop your agents; try: cake ready, cake ready -A
