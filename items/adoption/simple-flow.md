---
id: simple-flow
status: task
tags: [idea, collab]
parent: "[[adoption]]"
created: 2026-12-17T17:24:32+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: sevenuz
owner: sevenuz
prio: 6
---
# Simpler states and workflow for manual stores

Context: the full flow (inbox, note or task, doing, review, done, assignee and owner, review brake) fits agents doing work for the user. Two people tracking their own tasks need less: add, do, done.

Why: the number of states is the main thing a new user has to learn.

Change (proposal, to decide): one store setting for the status of new items, `new: task` (default `inbox`), committed with the store so the whole team shares it. `cake add` then creates a task. `cake done` already closes a task directly, so the daily flow is add and done. Doing and review stay available and keep their meaning, agents still hand in for review.

To check: what the form shows when inbox and review are empty, and whether a plan whose children are all done should still go to review in such a store.

Done when: decided with the user; then a task to build it.

Not: freely named states as in Emacs Org mode (`TODO NEXT WAIT | DONE`): ready, timer, score, review brake and form modules all depend on what a state means, every store would need its own explanation, and agents could not rely on the skill. A tag such as `waiting` covers own labels.
