---
id: rule-propose
tags: [rule]
created: 2026-12-19T00:29:32+01:00
by: claude-code
sessions: [d4cbba22-55e7-4ce8-840e-8af432e71bf2]
---
# Propose first, change after the user's go

Context: holds for every item in this store while the user is in the chat. Agreed on 2026-12-19, after an agent built more than was agreed and chose the wording alone.

Rule: before starting a task, show the user the planned behavior, the exact messages and wording, and everything that is not in the design. Change code, docs or items of the user only after their go for that task.

Rule: a question is not a go. Answer it and change nothing.

Rule: something not agreed comes up during the work: ask, do not build it and report it afterwards.

Rule: search first, then read only the functions and sections needed. No whole files, no full diffs, no lists with closed items.
