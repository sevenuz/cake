#!/usr/bin/env python3
"""Claude Code guard for cake: a SessionStart and a PreToolUse hook.

- SessionStart: in a dir with a cake store (a .cake dir here or above),
  tells the agent to load the cake skill first.
- PreToolUse on Edit|Write|NotebookEdit: refuses changes to files inside a
  .cake dir; items change only through the cake CLI.

Shell commands that write into .cake (sed -i, >) are not caught; the skill
forbids them.

Settings:

  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command",
      "command": "python3 ~/.claude/skills/cake/hooks/claude-code-guard.py"}]}],
    "PreToolUse": [{"matcher": "Edit|Write|NotebookEdit", "hooks": [{"type": "command",
      "command": "python3 ~/.claude/skills/cake/hooks/claude-code-guard.py"}]}]
  }
"""

import json
import sys
from pathlib import Path


def store_above(cwd):
    """the nearest .cake dir at or above cwd, else None"""
    d = Path(cwd).resolve()
    for p in [d, *d.parents]:
        if (p / ".cake").is_dir():
            return p / ".cake"
    return None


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
        store = store_above(cwd)
        if store:
            text = (
                f"This directory uses a cake store ({store}). Load the cake skill first "
                "(Skill tool, skill \"cake\") before working; items, plans and docs change "
                "only through the cake CLI, never by editing files in .cake/."
            )
            print(json.dumps({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": text}}))
    elif event == "PreToolUse":
        tool = data.get("tool_input") or {}
        path = tool.get("file_path") or tool.get("notebook_path")
        if path and in_store(path, cwd):
            reason = "Files in .cake/ change only through the cake CLI (cake edit, cake add, cake set ...); load the cake skill."
            print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}))


if __name__ == "__main__":
    main()
