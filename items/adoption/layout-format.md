---
id: layout-format
status: doing
parent: "[[adoption]]"
created: 2026-12-17T17:24:13+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
assignee: ai
owner: sevenuz
prio: 3
estimate: 1h
time:
  - 2026-12-17T17:43:38+01:00/
---
# Item layout: one paragraph per field

Context: the layout in the skill and in [[wf-layout]] puts `Context:`, `Why:`, `Change:`, `Done when:` and `Not:` on consecutive lines. Markdown joins consecutive lines into one paragraph, so every renderer (browser, markdown viewers) shows the fields as one long blob.

Why: items written by agents are hard to read outside the raw file, which is what new users see first.

Change: a blank line between the fields in the skill's layout and example, and in [[wf-layout]]. Check how the form and the dashboard render bodies and that they keep the paragraphs. Decide whether the labels get bold (`**Why:**`) or stay plain.

Done when: an item written by the new layout shows one paragraph per field in a markdown viewer and in the form.

Not: an autoformatter in cake (users keep their own style).
