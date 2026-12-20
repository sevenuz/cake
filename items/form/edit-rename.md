---
id: edit-rename
status: task
parent: "[[form]]"
created: 2026-12-20T23:28:32+01:00
by: claude-code
assignee: ai
owner: gordofreemo
estimate: 1h30m
time:
  gordofreemo/claude-code:
    - 2026-12-20T23:29:41+01:00/
---
# Edit in the editor: id change renames, errors stay

Context: `e` in the form and the dashboard runs `cake edit <id>`, which opens the whole item file in the editor. A save that changes `id:` is refused with "Changing the id is not supported." and nothing is written. The form then redraws at once and wipes the message, so the whole edit seems to vanish, and the id looks "renamed back" (happened on uyzuwn, 2026-12-20).

Why: the editor shows `id:` as an editable field and it is the natural place to rename; any refused edit started from the form or the dashboard is lost without a word.

Change: a save from the editor that changes `id:` applies the other changes first, then renames the item the same way `cake rename` does (children, blockers, [[links]] and goal links in stores.json follow), with its message "uyzuwn is now x-y.". A new id that already exists or is not a valid id: refused, nothing written. When a command run from the form or the dashboard fails (`e`, `a`, the form from the dashboard), the screen stays until a key, with the line "press any key to return to cake"; a command that succeeds returns at once as now.

Done when: changing `id:` in the editor renames the item with its links; a taken or invalid id leaves the item untouched with the message readable on screen; tests in the CLI tests for both.

Not: a header closed by `--- ` with a trailing space is still read as no header, so the whole edit becomes the body (axrbfb in SAE_experiments, 2026-12-20, repaired by hand); separate fix if wanted.
