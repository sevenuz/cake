#!/usr/bin/env python3
"""Plays a day of the cake form with real keys in a pseudo terminal and
checks the store afterwards. Usage: form_scenarios.py <cake binary>.
Run by `cargo test` (tests/form.rs); prints keys per decision."""

import json, os, pty, re, shlex, shutil, select, signal, struct, subprocess, sys, tempfile, time, fcntl, termios

CAKE = sys.argv[1]
TMP = tempfile.mkdtemp(prefix="cake-form-")
ENV = dict(os.environ, XDG_CONFIG_HOME=f"{TMP}/config", XDG_DATA_HOME=f"{TMP}/data",
           XDG_STATE_HOME=f"{TMP}/state", CAKE_AUTHOR="jul", CAKE_STYLE="unicode")
# nothing from the developer: no agent, no session, git identity jul
for k in ("AI_AGENT", "CAKE_SESSION", "CLAUDE_CODE_SESSION_ID", "CAKE_STORE", "GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"):
    ENV.pop(k, None)
with open(f"{TMP}/gitconfig", "w") as f:
    f.write("[user]\n\tname = jul\n\temail = jul@example.com\n")
ENV.update(GIT_CONFIG_GLOBAL=f"{TMP}/gitconfig", GIT_CONFIG_NOSYSTEM="1")
STORE = f"{TMP}/p"
os.makedirs(STORE)
# tasks sorted from the inbox go to ai here (the default is me)
os.makedirs(f"{TMP}/config/cake", exist_ok=True)
with open(f"{TMP}/config/cake/config.hjson", "w") as f:
    f.write('{ sort_who: "ai" }\n')


def cake(*args, agent=False):
    env = dict(ENV)
    if agent:
        env.pop("CAKE_AUTHOR")
        env["AI_AGENT"] = "claude-code"
    out = subprocess.run([CAKE, *args, "--json"], cwd=STORE, env=env, capture_output=True, text=True)
    return json.loads(out.stdout) if out.stdout.strip() else {}


def item(id_):
    return cake("show", id_)["items"][0]


def form(keys, timeout=30, args=()):
    """runs `cake form` (or `cake <args>`) and types `keys` (each a write, 0.4 s apart); returns the screen text"""
    args = args or ("form",)
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(STORE)
        os.execve(CAKE, [CAKE, *args], ENV)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
    out = b""

    def read(t):
        nonlocal out
        end = time.time() + t
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if r:
                try:
                    out += os.read(fd, 65536)
                except OSError:
                    return

    read(1.5)
    for k in keys:
        try:
            os.write(fd, k.encode())
        except OSError:  # the form has quit: macOS refuses the write, Linux drops it
            break
        read(0.4)
    deadline = time.time() + timeout
    while time.time() < deadline:
        if os.waitpid(pid, os.WNOHANG)[0]:
            return out.decode(errors="replace")
        read(0.1)
    os.kill(pid, signal.SIGKILL)
    raise SystemExit("FAIL: the form hung after the last key")


failures = []


def check(what, ok):
    print(("ok   " if ok else "FAIL ") + what)
    if not ok:
        failures.append(what)


# a day: two ideas in the inbox, a question from the agent, finished work
# to check, a task of the user's
cake("init")
cake("add", "pass", "-m", "# renew passport")
cake("add", "blog", "-m", "# blog idea")
cake("add", "sync", "--task", "--assignee", "ai", "-m", "# sync errors")
cake("add", "hint", "--task", "-p", "sync", "--assignee", "claude-code", "-m", "# hint per error", agent=True)
cake("add", "raw", "--task", "-p", "hint", "--assignee", "jul", "-m", "# raw message too?\n\n- a) always\n- b) with -d", agent=True)
cake("edit", "hint", "--blocked-by", "raw", agent=True)
cake("add", "feat", "--task", "-p", "sync", "--assignee", "claude-code", "-m", "# name the step\n\n- try: x", agent=True)
cake("review", "feat", agent=True)
cake("add", "land", "--task", "--assignee", "me", "-m", "# call landlord")

keys = [
    # inbox: first row a task (sort_who: ai), due friday; second row a
    # note (N); a module stays after its last item, l goes on
    "t", ":", "due fri\r", "j", "N", "l",
    # answer: start typing, leave with jk (typed fast), then option 2
    "i", "may", "jk", "2", "l",
    # review: c is done
    "c", "l",
    # mine: hand the task to ai; the end screen stays on l
    "w", "l", ":q\r",
]
form(keys)
first, second = item("pass"), item("blog")
task, note = (first, second) if first["status"] == "task" else (second, first)
check("inbox: a task for ai with a due date", task["status"] == "task" and task["assignee"] == "ai" and bool(task["due"]))
check("inbox: the other one a note", note["status"] is None)
check("answer: jk left the text, option 2 saved", item("raw")["status"] == "done" and "answer: b) with -d" in item("raw")["body"])
check("review: c closed it", item("feat")["status"] == "done")
check("mine: handed to ai", item("land")["assignee"] == "ai")
decisions = len(keys) - 5  # l to the next module (4) and :q
print(f"keys: {decisions} for 6 decisions ({decisions / 6:.1f} per decision)")

# the next day: what the agent did since, held back to the user
time.sleep(1.1)
cake("add", "new", "--task", "-p", "sync", "--assignee", "claude-code", "-m", "# a new subtask", agent=True)
form(["s"] + ["l"] * 7 + [":q\r"])
check("news: s stops the agent, back to the user", item("new")["assignee"] == "jul")

# h and l: leave sort without deciding, come back over the empty modules
cake("add", "zz", "-m", "# idea for later")
cake("add", "mytask", "--task", "--assignee", "me", "-m", "# my task")
form(["l", "h", "t", "\r"] + ["l"] * 6 + [":q\r"])
check("h/l: back in inbox, the idea became a task", item("zz")["status"] == "task")

# L: a note until a date, today is refused
cake("add", "lat", "-m", "# not now")
form(["L", "today\r", "L", "2w\r", ":q\r"])
check("inbox: L makes a note with a date", item("lat")["status"] is None and bool(item("lat")["due"]) and item("lat")["due"] > time.strftime("%Y-%m-%d"))

cake("add", "yy", "-m", "# another idea")

# sticky: two items sorted, h and l: both still in sort with a check
cake("set", "dropped", "yy")
cake("add", "s1", "-m", "# sticky one")
cake("add", "s2", "-m", "# sticky two")


def tmux_screen(keys, args=()):
    """runs `cake` in a detached tmux session, types `keys`, returns the
    screen as text (the real screen: ratatui sends only changed cells)"""
    if not shutil.which("tmux"):
        return None
    args = args or ("form",)
    name = f"cake-test-{os.getpid()}"
    env = " ".join(f"{k}={shlex.quote(v)}" for k, v in ENV.items() if k.startswith(("XDG_", "CAKE_", "GIT_CONFIG")))
    unset = "-u AI_AGENT -u CAKE_SESSION -u CLAUDE_CODE_SESSION_ID -u CAKE_STORE"
    subprocess.run(["tmux", "new-session", "-d", "-s", name, "-x", "100", "-y", "30", "-c", STORE, f"env {unset} {env} {CAKE} {' '.join(args)}"], check=True)
    time.sleep(1.5)
    for k in keys:
        subprocess.run(["tmux", "send-keys", "-t", name, "-l", k])
        time.sleep(0.5)
    text = subprocess.run(["tmux", "capture-pane", "-p", "-t", name], capture_output=True, text=True).stdout
    subprocess.run(["tmux", "kill-session", "-t", name], capture_output=True)
    return text


back = tmux_screen(["t", "h", "l"])
check("sticky: saved at once", item("s1")["status"] == "task" and item("s1")["assignee"] == "ai")
if back is None:
    print("skip sticky: both still shown (no tmux)")
else:
    check("sticky: still shown after h/l", "✓ sticky one" in back and "sticky two" in back)

# a dropped item stays on the screen with a check; u brings it back with
# what was below it
cake("add", "d1", "--task", "--assignee", "me", "-m", "# drop me")
cake("add", "d2", "--task", "-p", "d1", "--assignee", "ai", "-m", "# below")
form(["x", ":q\r"], args=("form", "all", "--at", "d1"))
check("drop: in the archive with its subtask", item("d1")["archived"] and item("d2")["status"] == "dropped")
cake("archive", "--back", "d1")
gone = tmux_screen(["x"], args=("form", "all", "--at", "d1"))
if gone is not None:
    check("drop: still shown", "drop me" in gone)
cake("archive", "--back", "d1")
form(["x", "u", ":q\r"], args=("form", "all", "--at", "d1"))
check("undo: the dropped item and its subtask are back", item("d1")["status"] == "task" and "archived" not in item("d1") and item("d2")["status"] == "task")
cake("drop", "d1")

# q closes the form (form() fails if it hangs)
form(["q"])
check("q: closes the form", True)

# config sort_who "-": a task from sort gets nobody
os.makedirs(f"{TMP}/config/cake", exist_ok=True)
with open(f"{TMP}/config/cake/config.hjson", "w") as f:
    f.write('{ sort_who: "-" }\n')
cake("set", "dropped", "s2")
cake("add", "s3", "-m", "# nobody's task")
form(["t", ":q\r"])
check("sort_who -: task without assignee", item("s3")["status"] == "task" and item("s3")["assignee"] is None)

# answer on the tree: n to the second question, <cr> card, j option 2,
# <cr> saves; p back to the first, 1 picks from the tree; k o on a parent
cake("add", "work", "--task", "--assignee", "claude-code", "-m", "# work", agent=True)
cake("add", "qa", "--task", "-p", "work", "--assignee", "jul", "-m", "# first?\n\n- a) one\n- b) two", agent=True)
cake("add", "qb", "--task", "-p", "work", "--assignee", "jul", "-m", "# second?\n\n- a) one\n- b) two", agent=True)
cake("edit", "work", "--blocked-by", "qa,qb", agent=True)
# form() reads the screen while typing: a pty left unread fills up (soon
# on macOS) and blocks the form
form(["n", "\r", "j", "\r", "p", "1", "k", "o", ":q\r"], args=("form", "answer"))
check("answer tree: <cr> j <cr> gave option 2", "answer: b) two" in item("qb")["body"])
check("answer tree: p and 1 answered the first", "answer: a) one" in item("qa")["body"])

# after the last answer the module stays and says so; l passes the empty
# review (answered items stay in answer only) and lands in mine
cake("add", "w2", "--task", "--assignee", "claude-code", "-m", "# more work", agent=True)
cake("add", "qc", "--task", "-p", "w2", "--assignee", "jul", "-m", "# third?\n\n- a) one\n- b) two", agent=True)
cake("edit", "w2", "--blocked-by", "qc", agent=True)
cake("add", "mine2", "--task", "--assignee", "me", "-m", "# a task of mine")
stays = tmux_screen(["1"], args=("form", "answer", "review", "mine"))
if stays is not None:
    check("answer done: the module stays with all done", "questions for you" in stays and "all done here" in stays)
cake("add", "qd", "--task", "-p", "w2", "--assignee", "jul", "-m", "# fourth?\n\n- a) one\n- b) two", agent=True)
cake("edit", "w2", "--blocked-by", "qd", agent=True)
landed = tmux_screen(["1", "l"], args=("form", "answer", "review", "mine"))
if landed is not None:
    check("answer done: on to mine, not review with the answers", "your tasks" in landed and "fourth?" not in landed)

# the last tab: the whole open tree with the details box
end = tmux_screen([], args=("form", "all"))
if end is not None:
    check("tree: cake form all opens the whole tree", "open work, by score" in end and "ALL" in end and " / " not in end)
start = tmux_screen([], args=("form",))
if start is not None:
    check("header: the configured run lists all from the start", " · all" in start)
named = tmux_screen([], args=("form", "mine"))
if named is not None:
    check("header: named modules end without the tree", " · all" not in named)

# review: : sets fields of the item under review
cake("add", "rv", "--task", "--assignee", "claude-code", "-m", "# to review", agent=True)
cake("review", "rv", agent=True)
form([":", "prio 2\r", ":q\r"], args=("form", "review"))
# the last tab (the tree): l stays there and says so, q quits (form()
# fails if the form hangs)
last = tmux_screen(["l", "l"], args=("form", "review", "all"))
if last is not None:
    check("last tab: l stays on the tree", "open work, by score" in last and "q closes the form" in last)
form(["l", "q"], args=("form", "review", "all"))
check("last tab: q quits", True)
check("review: :prio 2 set the priority", item("rv")["priority"] == 2)
form([":", "tag doc,x\r", ":", "tag ~x\r", ":q\r"], args=("form", "review"))
check("review: :tag adds and removes tags", item("rv")["tags"] == ["doc"])
cake("done", "rv")
cake("add", "tk", "--task", "--assignee", "claude-code", "-m", "# talk about me", agent=True)
cake("review", "tk", "-m", "changed: stuff; commits: abc", agent=True)
form(["i", "the naming feels off\r", "q"], args=("form", "review"))
tk = item("tk")
check("review: not ok goes back to talk, with the doubts", tk["status"] == "task" and "discuss" in tk["tags"] and tk["assignee"] == "jul"
      and "changed: stuff" in tk["body"] and "): the naming feels off" in tk["body"])

# nothing waits: the form opens at dump anyway, esc goes on to the last tab
empty = tmux_screen(["\x1b"], args=("form", "answer"))
if empty is not None:
    check("nothing waits: dump, then the last tab", "open work, by score" in empty and "dump" in empty)

# e: a new id: in the editor renames the item, children, blockers and
# links follow; a taken or invalid id writes nothing and the error stays
# on the screen until a key
def editor(script):
    path = f"{TMP}/editor.sh"
    with open(path, "w") as f:
        f.write(f"#!/bin/sh\nsed -i.bak {shlex.quote(script)} \"$1\"\n")
    os.chmod(path, 0o755)
    with open(f"{TMP}/config/cake/config.hjson", "w") as f:
        f.write(f'{{ sort_who: "-", editor: "{path}" }}\n')


cake("add", "ed1", "--task", "--assignee", "me", "-m", "# edit me")
cake("add", "ed1c", "--task", "-p", "ed1", "--assignee", "me", "-m", "# below it")
cake("add", "ed2", "--task", "--assignee", "me", "--blocked-by", "ed1", "-m", "# waits for [[ed1]]")
editor("s/^id: ed1$/id: ed-new/; s/^# edit me$/# edited/")
out = form(["e", ":q\r"], args=("form", "all", "--at", "ed1"))
ids = [i["id"] for i in cake("ls", "-A")["items"]]
check("editor id: renamed with the other changes", item("ed-new")["title"] == "edited" and "ed1" not in ids)
check("editor id: child, blocker and link follow", item("ed1c")["parent"] == "ed-new" and item("ed2")["blocked_by"] == ["ed-new"] and "[[ed-new]]" in item("ed2")["body"])
check("editor id: no key asked after success", "press any key" not in out)
editor("s/^id: ed-new$/id: ed2/; s/^# edited$/# lost/")
out = form(["e", " ", ":q\r"], args=("form", "all", "--at", "ed-new"))
check("editor id: a taken id writes nothing", item("ed-new")["title"] == "edited" and item("ed2")["title"] == "waits for [[ed-new]]")
check("editor id: the error stays, asking to edit again", "ed2 already exists." in out and "e: edit again with your text" in out)
check("editor id: a discard returns without a second key", "Discarded, nothing written." in out and "press any key" not in out)
editor("s/^id: ed-new$/id: .hidden/")
out = form(["e", " ", ":q\r"], args=("form", "all", "--at", "ed-new"))
check("editor id: an invalid id writes nothing", item("ed-new")["title"] == "edited" and "is not a valid id" in out)

# a refused save: e opens the editor again with the saved text and the
# error as a header comment; fixed, it is written without the comment
path = f"{TMP}/editor.sh"
with open(path, "w") as f:
    f.write(f"""#!/bin/sh
if grep -q '^# cake: ' "$1"; then
  cp "$1" {TMP}/second.md
  sed -i.bak 's/^status: tsak$/status: task/' "$1"
else
  sed -i.bak 's/^# retry me$/# retried/; s/^status: task$/status: tsak/' "$1"
fi
""")
os.chmod(path, 0o755)
with open(f"{TMP}/config/cake/config.hjson", "w") as f:
    f.write(f'{{ sort_who: "-", editor: "{path}" }}\n')
cake("add", "ed3", "--task", "--assignee", "me", "-m", "# retry me")
out = form(["e", "e", ":q\r"], args=("form", "all", "--at", "ed3"))
second = open(f"{TMP}/second.md").read() if os.path.exists(f"{TMP}/second.md") else ""
check("editor again: the error and the choice are shown", "unknown status 'tsak'" in out and "e: edit again with your text" in out)
check("editor again: reopened with the saved text and the error", "# retried" in second and "# cake: unknown status 'tsak'" in second)
ed3 = item("ed3")
check("editor again: the fixed text is written", ed3["title"] == "retried" and ed3["status"] == "task" and "# cake:" not in open(ed3["path"]).read())

# a header whose closing line is gone is refused, not read as body
editor("2,$ s/^---$/-- -/")
cake("add", "ed4", "--task", "--assignee", "me", "-m", "# keep my header")
out = form(["e", "x", ":q\r"], args=("form", "all", "--at", "ed4"))
ed4 = item("ed4")
check("editor header: an unclosed header is refused", "The header is not closed: end it with a line of only ---." in out)
check("editor header: discarded, the item stays", ed4["status"] == "task" and ed4["title"] == "keep my header" and "Your text: " in out)

# bare cake: the dashboard with its sections; q quits
dash = tmux_screen([], args=("--store", f"{STORE}/.cake"))
if dash is not None:
    check("dashboard: sections on bare cake", "your focus" in dash and "ai queue" in dash and "running" in dash)

subprocess.run(["rm", "-rf", TMP])
sys.exit(1 if failures else 0)
