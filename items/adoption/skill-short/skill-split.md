---
id: skill-split
status: task
parent: "[[skill-short]]"
created: 2026-12-17T17:24:31+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
assignee: ai
owner: sevenuz
prio: 3
estimate: 2h
---
# Skill split: core file plus triage on demand

Context: the cake skill (`skill/SKILL.md`) is about 18 KB and every session loads all of it, though most sessions only capture, look up and work on a few items.

Why: a long skill costs tokens in every session and buries the rules that matter in chat.

Change: `SKILL.md` keeps the rules, item layout, names, tree, states, chat mode and a short command list. The agent run, gardening and question items move to `triage.md` next to it, loaded only for triage and agent runs. The harness adapter section shrinks to a pointer to `hooks/README.md`. Wording gets shorter where it repeats itself.

Done when: `SKILL.md` is at most half its size, `triage.md` holds the whole agent run, and a triage run with the alias still follows every step.
