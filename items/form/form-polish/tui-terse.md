---
id: tui-terse
status: done
parent: "[[form-polish]]"
created: 2026-11-16T02:25:18+01:00
by: claude-code
commits: [b637502, 359c1f5]
sessions: [eb1412a2-56ac-4478-9717-6ebac99000ac, 0282881a-f64f-4b2f-ba4d-30f5d674e657]
closed: 2026-11-16T17:04:19+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-11-16T02:25:19+01:00/2026-11-16T02:29:22+01:00
tokens_in: 7
tokens_out: 6932
tokens_cache_read: 1792272
tokens_cache_write: 9392
---
# TUI texts: short and intuitive

- why: user finds some TUI texts verbose
- review option: 'not ok yet #discuss'; trim card hints, focus lines, overlay titles, empty-state notes
- done when: no TUI line explains more than it needs

changed: review option 'not ok yet #discuss'; shorter dump card/keys, filter note, empty states, gantt legends, overlay key lines, focus lines; try: cake

rework (user): too short in places: key lines name every key again (p pie, s stats, g gantt, q back), gantt legends and the path note in words
