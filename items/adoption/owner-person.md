---
id: owner-person
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-21T01:10:35+01:00
by: claude-code
sessions: [0bc469b9-160a-4067-8c10-5d27dd2f6b69]
---
# Owner is a person: proposal

Context: an owner reviews and closes, so it has to be someone who answers. `--owner` takes any name today, also one nobody will ever answer for. No item in the user's stores has such an owner (2026-12-21).

Why: a task owned by a name nobody answers for can never be closed by its owner, and since [[rule-owner-gaps]] nobody else may close or drop it without taking it over.

Constraint (user, 2026-12-21): the core stays free of AI assumptions. No knowledge of agents, agent variables or agent names in this check.

Proposal: the check uses only what the store says about people, nothing about agents:

- With `people:` in the store config, an owner must be one of them. Message: "anna is not in people (store config); the owner is one of them: jul, sevenuz."
- A participant name `<person>/<x>` means "x working for person": it can be an assignee, never an owner, because the person answers for it. Message: "jul/x works for jul; the owner is jul."
- Without `people:`, any name is allowed, as today.

Not: guessing agents from AI_AGENT, the session log or a built-in list of agent names (an AI assumption in the core); refusing `ai` by name (same).

Open: should `cake init` or the first `give` to a new name suggest filling in `people:`?
