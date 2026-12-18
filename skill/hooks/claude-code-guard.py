#!/usr/bin/env python3
"""Claude Code guard for cake: a SessionStart and a PreToolUse hook.

- SessionStart: in a dir with a cake store (a .cake dir here or above, or a
  store this dir is linked to in stores.json), tells the agent to load the cake skill first and hands it a brief of
  the store (running, paused, questions, review, ready, inbox) to show the
  user, and the titles of the rules that apply here.
- PreToolUse on Edit|Write|NotebookEdit: refuses changes to files inside a
  .cake dir; items change only through the cake CLI.

Shell commands that write into .cake (sed -i, >) are not caught; the skill
forbids them.

Setup: see README.md next to this script.
"""

import json
import os
import subprocess
import sys
from pathlib import Path


def cake(cwd, *args):
    """items of a cake --json call, [] on any failure"""
    try:
        out = subprocess.run(["cake", *args, "--json"], cwd=cwd, capture_output=True, text=True, timeout=5)
        return json.loads(out.stdout).get("items", [])
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return []


def brief(cwd):
    """at most 5 lines on the store's state, empty if cake is not reachable"""
    ids = lambda items, n=3: ", ".join(i["id"] for i in items[:n]) + (f" (+{len(items) - n})" if len(items) > n else "")
    lines = []
    begun = [f"{name}: {ids(items)}" for name, flag in (("running", "--started"), ("paused", "--paused")) if (items := cake(cwd, "ls", flag, "--fields", "id"))]
    if begun:
        lines.append(" · ".join(begun))
    questions = [i for i in cake(cwd, "ls", "--assignee", "me", "--status", "task", "--fields", "blocks") if i.get("blocks")]
    if questions:
        lines.append(f"questions for you: {ids(questions)}")
    review = cake(cwd, "ls", "--status", "review", "--fields", "id")
    if review:
        lines.append(f"waiting for your review: {len(review)}")
    ready = cake(cwd, "ready", "--fields", "id")
    if ready:
        lines.append(f"ready: {ids(ready)}")
    inbox = cake(cwd, "ls", "--status", "inbox", "--fields", "id")
    if inbox:
        lines.append(f"inbox: {len(inbox)} to sort")
    return "\n".join(lines)


def rules(cwd):
    """the titles of the rules that apply in cwd, one per line"""
    return "\n".join(f"- {i['title']}" for i in cake(cwd, "rules", "--fields", "title"))


def store_above(cwd):
    """the nearest .cake dir at or above cwd, else None"""
    d = Path(cwd).resolve()
    for p in [d, *d.parents]:
        if (p / ".cake").is_dir():
            return p / ".cake"
    return None


def linked_store(cwd):
    """the store of the deepest dir in cake's stores.json holding cwd, else None"""
    if os.environ.get("XDG_CONFIG_HOME"):
        config = Path(os.environ["XDG_CONFIG_HOME"]) / "cake"
    elif sys.platform == "darwin":
        config = Path.home() / "Library/Application Support/net.sevenuz.cake"
    else:
        config = Path.home() / ".config/cake"
    here = Path(cwd).resolve()
    found = []
    try:
        for entry in json.loads((config / "stores.json").read_text()).values():
            for d in entry.get("dirs", []):
                p = Path(d if isinstance(d, str) else d["path"]).expanduser()
                if p == here or p in here.parents:
                    found.append((len(p.parts), entry["store"]))
    except (OSError, ValueError, KeyError, AttributeError, TypeError):
        return None
    return max(found)[1] if found else None


def in_store(path, cwd):
    """the path lies inside a .cake dir"""
    p = Path(path)
    if not p.is_absolute():
        p = Path(cwd) / p
    return ".cake" in p.resolve().parts


def main():
    try:
        data = json.load(sys.stdin)
    except ValueError:
        return
    event = data.get("hook_event_name")
    cwd = data.get("cwd") or "."
    if event == "SessionStart":
        store = store_above(cwd) or linked_store(cwd)
        if store:
            text = (
                f"This directory uses a cake store ({store}). Load the cake skill first "
                "(Skill tool, skill \"cake\") before working; items, plans and docs change "
                "only through the cake CLI, never by editing files in .cake/."
            )
            b = brief(cwd)
            if b:
                text += "\n\nBrief of the store; show it to the user as is in your first answer:\n" + b
            r = rules(cwd)
            if r:
                text += "\n\nRules that apply here, titles only; read them before working (cake rules --json):\n" + r
            print(json.dumps({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": text}}))
    elif event == "PreToolUse":
        tool = data.get("tool_input") or {}
        path = tool.get("file_path") or tool.get("notebook_path")
        if path and in_store(path, cwd):
            reason = "Files in .cake/ change only through the cake CLI (cake edit, cake add, cake set ...); load the cake skill."
            print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}))


if __name__ == "__main__":
    main()
