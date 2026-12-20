---
id: scrollbars
status: done
parent: "[[tree-form]]"
created: 2026-11-15T17:36:37+01:00
by: claude-code
sessions: [eb1412a2-56ac-4478-9717-6ebac99000ac, 0282881a-f64f-4b2f-ba4d-30f5d674e657]
closed: 2026-11-15T19:48:42+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-11-15T17:37:45+01:00/2026-11-15T17:39:58+01:00
tokens_in: 7
tokens_out: 2647
tokens_cache_read: 607118
tokens_cache_write: 4021
---
# Scrollbars on the tree and the details box

- why: long trees and long texts scroll without showing where you are
- what: a scrollbar on the right of the tree and of the details box (and help overlay) when their content is longer than the room
- done when: scrollbar only on overflow, thumb follows the cursor/scroll; render test; checked in tmux

changed: scrollbar at the right of the tree and on the box's right border, only when the content is longer than the room; thumb of the focused pane in the hint color; help overlay not yet (it does not scroll, see help-per-module); test; commits: 1fb0799; try: cake, all tab, tab into a long text

comment (claude-code, 2026-11-15): thumb barely visible: wider indicator, no track line, more expressive color; focus color more visible

changed (comment): thumb is a full block █, no track line; the focused pane (box border and title, tree cursor, its thumb) in the bold color (yellow) and bold, the other thumb in the hint color; commits: 06aea0c; try: cake, all, tab
