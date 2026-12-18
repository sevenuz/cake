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

## The rules

1. **If it can be finished, it is a task. Otherwise it is a note.**
2. **Any item can contain others.** A task cannot be closed while a task in it is open.
3. **New items wait in the inbox** until someone sorts them.
4. **The assignee does a task, only the owner closes it.** Work by others goes to the owner's review.
5. **Starting a task nobody has** makes it yours.
6. **On its due date, a note** comes back to the inbox.

Big goals are made of these too: a task with parts, which can have parts and
dates of their own.

```
· research                          a note: never finished
└─ ○ paper         due 4 Dec        a goal
   ├─ ○ evaluation  due 20 Nov      a subgoal
   │  ├─ ○ run the benchmarks
   │  └─ ○ draw the figures
   └─ ○ write the introduction
```

cake does not enforce all of this yet: rules 2 and 4 still let you close too
much, and rule 6 is missing.

How items move between states: [docs/states.md](docs/states.md). Where
stores live and how repos share one: [docs/stores.md](docs/stores.md).

## Related projects

- [beads](https://github.com/gastownhall/beads) — A memory upgrade for your coding agent using Dolt.
- [git-bug](https://github.com/git-bug/git-bug) — offline bug tracker stored in git objects.
- [Backlog.md](https://github.com/MrLesk/Backlog.md) — markdown tasks in git, for humans and agents.
- [dstask](https://github.com/naggie/dstask) — git-powered terminal todo, one markdown page per task.
- [taskwarrior](https://github.com/GothenburgBitFactory/taskwarrior) — command line task management, plain-text data.
