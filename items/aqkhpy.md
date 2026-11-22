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

and

Bash(cd ~/git/phd && cake show osdi-handoff --json | python3 -I -c "
  import json,sys
  b=json.load(sys.stdin)['items'][0]['body']
  old='(+ note [[e9-findings]]: cwd does not survive exec, mkfifo ENOTSUP, placeholder fds, most tools fail after cd into the mount), [[exp-iouring]], [[exp-fdtrace]]; clean data d6f9957 (fdtrace) still needs a cherry-pick onto main;'
  assert old in b
  b=b.replace(old,'(+ note [[e9-findings]]: cwd does not survive exec, FIFOs only with fuse_client -o fifo and node-local, placeholder fds, most tools fail after cd into the mount), [[exp-iouring]], [[exp-fdtrace]]; all clean data on gkfs_hybrid main (2026-11-22, not pushed); GekkoFS bugs from these runs under [[gkfs-bugs]];')
  b=b.replace('State (2026-11-21, PC)','State (2026-11-22, PC)')
  sys.stdout.write(b)" | cake edit osdi-handoff --json --fields id -m -)

explain and what are we doing with it? it seems like it could be avoided with --fields
