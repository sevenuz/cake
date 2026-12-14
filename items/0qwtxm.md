---
id: 0qwtxm
status: done
tags: [cli]
created: 2026-10-27T12:30:10+01:00
by: claude-code
sessions: [1ed9be18-ebbd-4e14-8abc-cf08798df82d, 035d564d-a24a-4461-aca6-587f1e2d60f9]
closed: 2026-10-27T12:50:16+01:00
prio: 2
---
# cake edit detects concurrent changes

cake edit opens the editor on a copy; if the item file changed meanwhile (Claude or another shell), merge with the merge driver logic or refuse instead of overwriting. Same working copy lost-update case from [[design-conflicts]].
