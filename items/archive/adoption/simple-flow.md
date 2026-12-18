---
id: simple-flow
status: review
tags: [idea, collab]
parent: "[[adoption]]"
created: 2026-12-17T17:24:32+01:00
by: claude-code
commits: [58d73e7, 9c114d6]
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
closed: 2026-12-19T00:32:13+01:00
assignee: sevenuz
owner: sevenuz
prio: 6
time:
  sevenuz/claude-code:
    - 2026-12-18T22:14:29+01:00/2026-12-18T22:22:56+01:00
    - 2026-12-18T22:37:36+01:00/2026-12-18T22:41:06+01:00
tokens_in: 32
tokens_out: 28967
tokens_cache_read: 4625715
tokens_cache_write: 68041
---
# Flow per store: which states people and agents use

Context: the full flow (inbox, task, doing, review, done, assignee and owner, review brake) fits agents doing work for the user. Two people tracking their own tasks need less: add, do, done.

Why: the number of states is the main thing a new user has to learn.

Decided (user, 2026-12-18): the flow is configurable per store, the default stays as it is now.

Change (proposal, to confirm): the store config, shared by the team, lists the states in use, separately for people and agents:

```hjson
flow: {
  people: [task, done]
  agents: [task, doing, review, done]
}
```

- The names and their meaning stay fixed; a store only leaves states out. Default for both: inbox, task, doing, review, done.
- New items get the first state of whoever adds them.
- A state left out is skipped: `cake review` by a person in the store above closes the item.
- Notes and dropped always exist. `task` and `done` cannot be left out.
- A plan whose children are all closed goes to review if an agent worked on one of them, else it follows the people's flow.
- The form shows no module for a state nobody uses.

Done when: the proposal is confirmed; then tasks to build it.

Not: freely named states as in Emacs Org mode: ready, timer, score, review brake and form modules depend on what a state means, and agents could not rely on the skill. A tag such as `waiting` covers own labels.

## Log
- 2026-12-18 comment (claude-code): agreed in chat 2026-12-18: the status doing goes, running and paused come from the tracked time; stores migrate once, together with the flow setting. Dropped is still being discussed: cake drop archives at once, stats count the archive, agents no longer revert commits of dropped items.
- 2026-12-18 changed: states doing and dropped are gone (running/paused from the timer, cake drop archives with everything below, cake archive --back restores), stats count the archive, flow in the store config leaves out inbox/review for people or agents, cake give <id> <who>, aliases take $1 $2; try: cake ls --paused, cake drop, cake give, flow in cake config --store
- 2026-12-18 changed: no flow setting; own work is done without a review, work of agents and other people goes to the owner, parents follow the same rule and stay open when reopened; try: cake review on a task you did yourself
