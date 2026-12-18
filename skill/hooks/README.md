# Harness setup

cake knows nothing about agents. Everything harness-specific lives here:
adapter scripts, their settings, and config lines for cake.

## Claude Code

1. Hooks in `~/.claude/settings.json` (merge with existing hooks):

   ```json
   "hooks": {
     "Stop": [{"hooks": [{"type": "command",
       "command": "python3 ~/.claude/skills/cake/hooks/claude-code.py >/dev/null 2>&1 || true",
       "timeout": 20}]}],
     "SessionStart": [{"hooks": [{"type": "command",
       "command": "python3 ~/.claude/skills/cake/hooks/claude-code-guard.py", "timeout": 10}]}],
     "PreToolUse": [{"matcher": "Edit|Write|NotebookEdit", "hooks": [{"type": "command",
       "command": "python3 ~/.claude/skills/cake/hooks/claude-code-guard.py", "timeout": 10}]}]
   }
   ```

   - `claude-code.py` (Stop): tokens per item and the session log.
   - `claude-code-guard.py`: at session start in a dir with a store or
     linked to one, tells the agent to load the skill and hands it a short
     brief of the store and the titles of its rules; refuses Edit/Write of files in `.cake/`.

2. In your cake config (`cake config`): Claude Code sets `AI_AGENT`
   (already in `agent_env`) and `CLAUDE_CODE_SESSION_ID`, which cake only
   reads when listed:

   ```hjson
   session_env: ["CAKE_SESSION", "CLAUDE_CODE_SESSION_ID"]
   ```

3. Optional aliases to start agent runs yourself (`cake triage`) or from
   cron. The prompt comes right after `-p`: `--allowedTools` takes several
   values and would swallow it. `--max-turns` is the emergency stop; the
   normal brakes are `max_review` (off by default; `cake config` or
   `cake config store`) and a time budget in the prompt.

   ```hjson
   aliases: {
     // plans only, the agent may use nothing but cake
     triage: "!claude -p 'Triage this cake store with the cake skill: for tasks assigned to ai without subtasks, split them into subtasks or ask questions; apply answers and comments; garden the tree (file top-level items under goals, ask about overlaps); do not implement anything; end with a short summary.' --max-turns 40 --allowedTools 'Bash(cake *)'"
     // the full agent run; it edits code, so it needs the project's tools
     work: "!claude -p 'Run the agent run of the cake skill for this store for at most 1h, until nothing is ready or the reviews are full, then a short summary.' --max-turns 80 --allowedTools 'Bash(cake *)' 'Bash(cargo *)' 'Bash(git *)' Read Edit Write"
   }
   // the form offers them when only agents have something to do
   agent_commands: ["triage", "work"]
   ```

4. Stats on tokens and their footprint: `stats.example.hjson` into the
   `stats` section of your config, and the `fields` it names into the
   store config.

## Another harness

A new script next to these, calling only the cake CLI with the same keys:
tokens as free fields `tokens_in`, `tokens_out`, `tokens_cache_read`,
`tokens_cache_write` on the items whose timer ran; activity via `cake log
add --start --end [--who] [--kind chat|agent] [--session] [--item]`. Its
agent and session env vars go into `agent_env` and `session_env`.
