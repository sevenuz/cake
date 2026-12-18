---
id: plan-pace
status: task
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T00:59:35+01:00
by: claude-code
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-19T00:59:35+01:00/
---
# Plan dates from past timers

Context: the plan (gantt, critical path) works with estimates, around the clock. Agreed in chat on 2026-12-19.

Why: without a review limit it starts every unblocked agent task at once. Past timers show one agent task at a time, estimates far too long and minutes to hours of agent work per day.

Change: three numbers per store from the agents' timers of the last 30 days: tasks at once (average, rounded, at least 1; a review limit still caps it), length (estimate times the usual ratio of tracked time to estimate, from 5 done tasks on) and hours worked per day (work is spread over days). Without enough history: one task at a time, estimates as they are, no spreading.

Done when: tests cover each number and the case without history, docs say how the dates come about.

Not: the user's own tasks; there are no timers to learn from.
