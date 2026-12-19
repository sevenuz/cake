---
id: plan-reviews
status: task
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T01:10:08+01:00
by: claude-code
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
assignee: sevenuz
owner: sevenuz
---
# Plan dates: review time and tasks that block a colleague

Context: the plan dates follow past timers since [[plan-pace]]. Three points were left open in chat on 2026-12-19.

Why: each can make the dates too late.

**1. How long does a review count?** The plan takes the usual wait until a review is closed as working time of the reviewer. In the phd store that is about 98 minutes each; the plan for `osdi` has 49 reviews, so they alone add over 3 days.

- a) 15 minutes per review (recommended)
- b) leave it

**2. Is your task that blocks a colleague a question?** The plan treats every task of yours that blocks someone else as a question to you: it uses your usual answer time, not the estimate.

- a) only when it blocks an agent's task (recommended)
- b) leave it

**3. One agent with several timers looks like several agents.** An agent with timers on 8 tasks for an hour counts as 8 tasks at once, each an hour long. The end is about right for independent tasks, but the bars are too long and tasks that wait for each other end too late. In the stores of 2026-12-19 timers overlap only 3 to 7%.

- a) split the time where timers of the same agent session overlap: 8 tasks in an hour are one agent with 7.5 minutes each, 8 sessions are still 8 agents (recommended)
- b) leave it

Done when: all three are decided, built and covered by tests, and "Plan dates" in docs/states.md says the same.
