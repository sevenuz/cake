---
id: ls-id-header
status: done
parent: "[[cli]]"
created: 2026-11-14T01:57:36+01:00
by: sevenuz
commits: [a619506, c4e3299]
sessions: [cce3e92b-a15e-4436-ae00-939981d6ff10, eb1412a2-56ac-4478-9717-6ebac99000ac, 0282881a-f64f-4b2f-ba4d-30f5d674e657, 1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9]
closed: 2026-12-15T00:50:35+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-12-15T00:34:17+01:00/2026-12-15T00:35:19+01:00
tokens_in: 16
tokens_out: 684
tokens_cache_read: 225439
tokens_cache_write: 925
---
cake ls and others: the id is not differentiable anymore from the header

comment (claude-code, 2026-11-14): plan (triage): ids get their own look like jj/git: the unique prefix bold in a fixed id color, the rest of the id dim, then the title; never the grey of headers and tags; same in ls, ready, status, show; done when: ids stand out in a dark and a light theme; test on the plain-text output

## Log
- 2026-11-20 comment (claude-code): merged in: id-prefix-header (user): mark the shortest unique prefix of the id everywhere a whole id is shown, also in the header cake add prints for a new item.
- 2026-12-15 changed: in color ls/ready/show/add show the whole id, the unique prefix bold in the new theme color id (default #83a598), the rest dim; the header line of show/add/edit has the id marked and the rest dim; plain output (pipes) unchanged; try: cake ls, cake show <id> after cargo build --release
- 2026-12-15 comment (claude-code): whole id in one color, only the valid prefix bold; dim rest was confusing
- 2026-12-15 changed: the whole id in the id color, only the unique prefix bold; try: cake ls
