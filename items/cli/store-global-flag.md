---
id: store-global-flag
status: done
parent: "[[cli]]"
created: 2026-11-19T13:42:04+01:00
by: claude-code
commits: [235b602]
sessions: [59209220-8a77-4046-9145-aa74c0881358, 035d564d-a24a-4461-aca6-587f1e2d60f9, e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb]
closed: 2026-12-15T00:50:35+01:00
assignee: claude-code
owner: sevenuz
estimate: 1h
time:
  sevenuz/claude-code:
    - 2026-12-15T00:34:17+01:00/2026-12-15T00:35:19+01:00
tokens_out: 669
tokens_cache_read: 225421
tokens_cache_write: 913
---
# --store and -g after the subcommand and in its help

Context: `--store` and `-g` are top-level options of `cake` (src/lib.rs, the Cli struct). clap shows them only in `cake --help` and accepts them only before the subcommand: `cake --store ~/git/work init` works, `cake init --store ~/git/work` fails with "unexpected argument '--store'". The help of `init` mentions `--store` twice without listing it.

Why: the option `init` needs most is invisible in its help and fails in the natural position.

Change: mark both as `global = true`, like `--json`. The early argument scan that loads the store's aliases before clap runs (guess_root) has to find them after the subcommand too, skipping the value of `-m` and stopping at `--`, so a message like `-m "--store"` is not taken for the option.

Done when: `cake init --help` lists `--store` and `-g`, `cake init --store <dir>` links, an alias from that store's config is found with `--store` after the subcommand, tests cover both.

## Log
- 2026-12-15 changed: --store and -g are global options, accepted after the subcommand and listed in every command's help; the alias scan finds them there too, skipping flag values (-m "--store") and stopping at --; try: cake init --help, cake init --store ~/git/work
