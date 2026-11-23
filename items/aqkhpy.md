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

cd ~/git/phd && for i in gkfs-findings gkfs-placeholder gkfs-rpcdefine gkfs-rpcpool gkfs-bugs; do cake show $i --json --fields id,by,status,owner,assignee,body,children | python3 -I -c "
  import json,sys
  for it in json.load(sys.stdin)['items']:
      print('=====',it['id'],'by',it.get('by'),it.get('status'),'owner',it.get('owner'),'children',it.get('children')); print(it.get('body','')[:1800])"; done)
===== gkfs-findings by claude-code None owner None children []
# GekkoFS findings from the paper revision (Nov 2026)

Context: experiments for the OSDI '27 revision (MN5, dbar, PC) found behaviour of GekkoFS itself, apart from the paper's claims. Each finding has its own item; this note is the overview.
Performance:
- Lazy connection setup causes the interception cliff: ~28,700 connections opened at the first write cost ~20 s; preconnect removes it (write 25.3 s → 2.1 s at 1792 clients) [[gkfs-preconnect]], [[gkfs-cliff]].
- The FUSE client funnels all RPCs of a node through one Margo engine; on the PC this is not the main limit (≤ 48 % progress thread CPU, ~14 % of worker time in ABT_mutex_lock, pool would gain ≤ 15-20 %); MN5 open [[gkfs-rpcpool]].
- With entry/attribute timeout 0 one FUSE stat costs 3 RPCs (LOOKUP of the directory, LOOKUP of the file, GETATTR) plus about 13 µs of kernel crossing per request; with the 1 s timeout a cold stat costs about 1 RPC ([[exp-rpccap]]).
- The pointer inode table changes throughput by at most 3 %; the inode map lock is not contended (dbar E12).
- Extending ftruncate becomes one large zero write [[gkfs-truncate]].
Correctness:
- The FUSE dentry cache is never cleared after a readdir (releasedir calls gkfs_close only with interception enabled); later stats in that directory are answered from stale cache without an RPC. IO500 runs find before the stat phases, so FUSE stat results may be affected [[gkfs-dcache]].
- Preload deadlock with ≥ 12 threads: glibc opens a /sys file while creating a malloc arena, the intercepted open waits on a GekkoFS lock held by a thread that waits on glibc; workaround GLIBC_TUNABLES=glibc.malloc.arena_max=64 [[gkfs-arenadl]].
- RPC re-registration race in the FUSE client [[gkfs-rpcdefine]]; daemon aborts on undeliverable responses [[gkfs-respond]]; core-bound ranks
===== gkfs-placeholder by claude-code task owner sevenuz children []
# Intercepted fds are /dev/null placeholders: io_uring silently wrong

Context: by default the interception library backs each GekkoFS fd with an opened /dev/null kernel fd (`open_file_map.cpp safe_generate_fd_idx_`, dbar D3); only `LIBGKFS_RANGE_FD` uses fds ≥ 10000. Any kernel path that bypasses interception on such an fd (io_uring, a non-preloaded child after exec) reads EOF or writes into /dev/null instead of failing with EBADF.
Change: decide whether placeholders should be a kernel object that fails loudly (e.g. an fd on which I/O returns an error) and document the behaviour; demo for the paper is [[split-iouring]].
Done when: behaviour is documented and, if changed, misuse fails with an error.

## Log
- 2026-11-22 comment (claude-code): E9 (PC, 2026-11-21, 0977f04f + patches) adds: a forked or exec'd child's write through an inherited file fd is lost in intercept/hybrid (c03, c07); in compat/data-only the kernel fd works but its offset is not shared with the intercepted offset, so the child overwrites the parent's data. io_uring on the fd: c19 wrong in intercept/hybrid. Details: gkfs_hybrid...)

explain and what are we doing with it? it seems like it could be avoided with --fields
