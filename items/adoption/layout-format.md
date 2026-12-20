---
id: layout-format
status: done
parent: "[[adoption]]"
created: 2026-12-17T17:24:13+01:00
by: claude-code
commits: [92e7c81]
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
closed: 2026-12-19T00:32:19+01:00
assignee: ai
owner: sevenuz
prio: 3
estimate: 1h
time:
  sevenuz/claude-code:
    - 2026-12-17T17:43:38+01:00/2026-12-17T17:46:39+01:00
tokens_in: 38
tokens_out: 8775
tokens_cache_read: 1713938
tokens_cache_write: 16407
---
# Item layout: one paragraph per field

Context: the layout in the skill and in [[wf-layout]] puts `Context:`, `Why:`, `Change:`, `Done when:` and `Not:` on consecutive lines. Markdown joins consecutive lines into one paragraph, so every renderer (browser, markdown viewers) shows the fields as one long blob.

Why: items written by agents are hard to read outside the raw file, which is what new users see first.

Change: a blank line between the fields in the skill's layout and example, and in [[wf-layout]]. Check how the form and the dashboard render bodies and that they keep the paragraphs. Decide whether the labels get bold (`**Why:**`) or stay plain.

Done when: an item written by the new layout shows one paragraph per field in a markdown viewer and in the form.

Not: an autoformatter in cake (users keep their own style).

## Log
- 2026-12-17 changed: blank line between fields in the skill layout and in wf-layout; labels stay plain; the form and show render line by line, so the blank lines show there too; try: cake show tui-filter
