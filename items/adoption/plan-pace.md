---
id: plan-pace
status: done
tags: [cli]
parent: "[[adoption]]"
created: 2026-12-19T00:59:35+01:00
by: claude-code
commits: [6b80a12]
sessions: [89a5befd-b71b-407d-9782-a6052d24c2d3]
closed: 2026-12-21T00:32:40+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-19T00:59:35+01:00/2026-12-19T01:05:36+01:00
tokens_in: 24
tokens_out: 21905
tokens_cache_read: 1963482
tokens_cache_write: 48913
---
# Plan dates from past timers

Context: the plan (gantt, critical path) works with estimates, around the clock. Agreed in chat on 2026-12-19.

Why: without a review limit it starts every unblocked agent task at once. Past timers show one agent task at a time, estimates far too long and minutes to hours of agent work per day.

Change: three numbers per person and store from the timers of the person's agents in the last 30 days: tasks at once (average, rounded, at least 1; a review limit still caps it), length (estimate times the usual ratio of tracked time to estimate, from 5 done tasks on) and hours worked per day (work is spread over days). Without enough history: one task at a time, estimates as they are, no spreading.

With several people in a store: an agent task follows the agents of its owner. Each person does one task at a time. The owner reviews what someone else did, in their own lane.

Fixed on the way: tasks waiting for review were planned as work a second time.

Done when: tests cover each number, the case without history and two people; docs say how the dates come about.

Not: learning from people's own timers; there are hardly any.

## Log
- 2026-12-19 changed: plan dates follow past timers per person, see Plan dates in docs/states.md; try: the targets view of the gantt in the phd dashboard
