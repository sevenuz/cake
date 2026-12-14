# cake

A minimal todo list organization tool, written in rust to learn it.
Items are markdown files with a YAML header, in a git-synced store.

## Install

```sh
cargo build --release
ln -s "$PWD/target/release/cake" ~/.local/bin/cake
```

The link points at the build output, so later `cargo build --release`
runs update the installed binary. To copy instead: `cargo install --path .`
(installs to `~/.cargo/bin`).

## Features

A tree of items (notes, tasks, goals), an inbox → task → review → done
flow, timers and a session log, stats, a dashboard and a guided form, and
git sync per store (in a project or personal).

How items move between states: [docs/states.md](docs/states.md). Where
stores live and how repos share one: [docs/stores.md](docs/stores.md).

## Related projects

- [beads](https://github.com/gastownhall/beads) — A memory upgrade for your coding agent using Dolt.
- [git-bug](https://github.com/git-bug/git-bug) — offline bug tracker stored in git objects.
- [Backlog.md](https://github.com/MrLesk/Backlog.md) — markdown tasks in git, for humans and agents.
- [dstask](https://github.com/naggie/dstask) — git-powered terminal todo, one markdown page per task.
- [taskwarrior](https://github.com/GothenburgBitFactory/taskwarrior) — command line task management, plain-text data.
