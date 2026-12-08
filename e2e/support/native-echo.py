"""
Key press -> echo without any terminal app: the baseline of the echo budget
(tech-spec §8, "<= 15 ms added"). Starts the user's shell the way the app does
(`$SHELL -l` in a pty), writes one key at a time to the pty and times until the
shell's echo can be read back. A native terminal pays this, plus the wait for
its next frame. Prints the times in ms as JSON. Run with `python3 -I`.

Usage: native-echo.py <samples>
"""

import json
import os
import pty
import select
import sys
import time

KEY = b"z"
# Ctrl+U (forget the typed line), then leave the shell.
EXIT = b"\x15exit\n"
# The shell is quiet this long: its start (the prompt) is over.
QUIET_S = 0.3
# Between two keys, like the app's test.
GAP_S = 0.05
# A shell that doesn't echo in this time is broken.
TIMEOUT_S = 5
READ_BYTES = 4096
MS_PER_S = 1000


def drain(fd: int, quiet: float) -> None:
    """Reads until the shell says nothing for `quiet` seconds."""
    while select.select([fd], [], [], quiet)[0]:
        os.read(fd, READ_BYTES)


def echo_ms(fd: int) -> float:
    started = time.perf_counter()
    os.write(fd, KEY)
    read = b""
    while KEY not in read:
        if not select.select([fd], [], [], TIMEOUT_S)[0]:
            raise SystemExit("the shell didn't echo the key")
        read += os.read(fd, READ_BYTES)
    return (time.perf_counter() - started) * MS_PER_S


def main() -> None:
    samples = int(sys.argv[1])
    shell = os.environ.get("SHELL", "/bin/sh")
    pid, fd = pty.fork()
    if pid == 0:
        os.execvp(shell, [shell, "-l"])
    drain(fd, QUIET_S)
    times = []
    for _ in range(samples):
        times.append(echo_ms(fd))
        drain(fd, GAP_S)
    os.write(fd, EXIT)
    os.waitpid(pid, 0)
    print(json.dumps(times))


main()
