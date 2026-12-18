"""Runs `<cake> sync` in a pseudo terminal in the current directory, types one
argument each time it asks, prints the screen and `exit <code>`."""

import os, pty, select, signal, sys, time

cake, *keys = sys.argv[1:]
pid, fd = pty.fork()
if pid == 0:
    os.execv(cake, [cake, "sync"])
out, seen = b"", 0
deadline = time.time() + 30
while time.time() < deadline:
    if select.select([fd], [], [], 0.1)[0]:
        try:
            data = os.read(fd, 65536)
        except OSError:  # Linux: the program ended
            break
        if not data:
            break
        out += data
    asked = out.count(b"decide later ") + out.count(b"decide later): ")
    if asked > seen and keys:
        seen = asked
        time.sleep(0.2)  # until it reads single keys
        os.write(fd, keys.pop(0).encode())
else:
    os.kill(pid, signal.SIGKILL)
    print(out.decode(errors="replace"))
    sys.exit("the sync hung")
print(out.decode(errors="replace").replace("\r\n", "\n"))
print("exit", os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
