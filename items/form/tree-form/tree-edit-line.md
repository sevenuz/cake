---
id: tree-edit-line
status: dropped
parent: "[[tree-form]]"
blocked_by: ["[[tree-widget]]", "[[edit-line-fields]]"]
created: 2026-11-14T11:59:44+01:00
by: claude-code
sessions: [9dc30da3-12f6-4942-83f6-605fbb210d3a, cce3e92b-a15e-4436-ae00-939981d6ff10, eb1412a2-56ac-4478-9717-6ebac99000ac, 0282881a-f64f-4b2f-ba4d-30f5d674e657]
closed: 2026-11-14T21:11:23+01:00
assignee: ai
owner: sevenuz
time:
  sevenuz/claude-code:
    - 2026-11-14T12:16:16+01:00/2026-11-14T12:16:16+01:00
tokens_in: 1
tokens_out: 386
tokens_cache_read: 71621
tokens_cache_write: 478
---
# Edit line under the hovered entry

- why: values are set in table columns now; the user wants to see and set them right under the item they are on
- what: under the hovered editable row one line `status · who:ai · prio – · due – · deadline –`; current values filled in
- keys: the existing value keys (t/n/dd/x, w, p, :due, :deadline) write into the line; no field cursor, the line only shows the values
- sort: who starts with config `sort_who` (default "ai") when an item becomes a task
- done when: values set from the line land in the store; sort_who in config template; test with sort_who "-"

changed: edit line under the cursor row in sort: status · who · prio · due · deadline, set values in the hint color, unset as –; t/n/dd/w/p and :due :deadline :who :prio set them; a field on an inbox item makes it a task; config sort_who (default ai, - nobody, me, a name) in the template; scenario test with sort_who -; commits: 21ed863; try: cake form sort, t on an inbox item: task ai

comment (sevenuz, 2026-11-14): that needs to be discussed

comment (claude-code, 2026-11-14): decided in chat: dropped, the details box shows the fields ([[tree-rows-design]])
