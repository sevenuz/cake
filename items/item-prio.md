---
id: item-prio
status: done
created: 2026-11-22T00:47:05+01:00
by: sevenuz
commits: [d0894b7, cd77671]
sessions: [035d564d-a24a-4461-aca6-587f1e2d60f9]
closed: 2026-12-15T00:50:35+01:00
assignee: claude-code
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-15T00:34:18+01:00/2026-12-15T00:35:19+01:00
tokens_out: 669
tokens_cache_read: 225421
tokens_cache_write: 913
---
i think currently its unintuitive: 1 high 3 low. i would make it just a number -> higher number, higher prio

## Log
- 2026-12-15 changed: prio is any number, higher first; files store prio instead of priority, old priority 1..3 is read as prio 3..1 and rewritten on the next change; score.per_prio (10 per step) replaces score.prio, your config's old 'prio: [30, 20, 10]' line is ignored and can go; form :prio takes any number, P still cycles 1..3; try: cake add x --task --prio 7, cake ready
- 2026-12-15 changed: cake migrate --only prio rewrites the old priority key as prio (dry run without --apply); applied to bala (3), cake (16), phd (51); try: cake migrate --only prio
