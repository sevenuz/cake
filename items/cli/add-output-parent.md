---
id: add-output-parent
status: done
parent: "[[cli]]"
created: 2026-11-19T14:01:38+01:00
by: sevenuz
commits: [a619506]
sessions: [1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9]
closed: 2026-12-15T00:50:35+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-15T00:34:17+01:00/2026-12-15T00:35:19+01:00
tokens_out: 669
tokens_cache_read: 225421
tokens_cache_write: 913
---
i added a new item:

jul@jul-ux303ub:~/git/gekkofs(jathenst/pointertrick)$ cake add -t goal -m"# Design doc of current GekkoFS" --due 11.12
xurkat · inbox · #goal · by sevenuz · created 2026-11-19 13:59 · due 2026-12-11 · parent gekkofs

Design doc of current GekkoFS
xurkat → gekkofs





what i dont like here is the last line, the relation. its already in the header and it looks like it would be content of the note

## Log
- 2026-11-20 comment (claude-code): plan (triage): plain cake add output ends after the header and body; the 'id → parent' line goes, the parent stays in the header; done when: the CLI test for add shows no relation line.
- 2026-12-15 changed: cake add no longer prints 'id → parent' after the item, the parent stays in the header; try: cake add x -p <goal> -m '# x'
