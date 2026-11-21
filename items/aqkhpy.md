---
id: aqkhpy
status: inbox
created: 2026-11-21T16:07:57+01:00
by: sevenuz
---
you ran another python after cake:

Bash(cake rules osdi --json | python3 -c "
  import json,sys
  for i in json.load(sys.stdin)['items']: print('=====',i['id'],i['title']); print(i.get('body','')[:4000])" | sed -n '/osdi-workflow/,$p')

explain and what are we doing with it? it seems like it could be avoided with --fields
