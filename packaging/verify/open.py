#!/usr/bin/env python3
"""Run a command in a terminal of its own, wait for a text on its screen, and quit it with q.

    open.py TEXT COMMAND [ARGUMENT...]          the command reads the terminal
    open.py TEXT COMMAND [ARGUMENT...] < FILE   it reads FILE, as from a pipe

Prints how long the text took. Fails if it does not show, or if the command does not quit well.
"""
import fcntl, os, pty, re, select, struct, sys, termios, time

LIMIT = 30


def main():
    text, command = sys.argv[1], sys.argv[2:]
    piped = None if os.isatty(0) or os.fstat(0).st_rdev == os.stat(os.devnull).st_rdev else os.dup(0)
    child, terminal = pty.fork()
    if child == 0:
        if piped is not None:
            os.dup2(piped, 0)
        os.environ["TERM"] = "xterm-256color"
        # Wait for the size of the terminal to be set.
        while os.get_terminal_size(1).columns == 0:
            time.sleep(0.001)
        os.execvp(command[0], command)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("4H", 30, 110, 0, 0))

    start, shown, output, ended = time.monotonic(), None, b"", 0
    while not ended and time.monotonic() - start < LIMIT:
        if select.select([terminal], [], [], 0.1)[0]:
            try:
                output += os.read(terminal, 65536)
            except OSError:  # Linux says so when the command has ended.
                pass
        if shown is None and text in plain(output):
            shown = time.monotonic() - start
            os.write(terminal, b"q")
        ended, result = os.waitpid(child, os.WNOHANG)
    if not ended:
        os.kill(child, 9)
        result = os.waitpid(child, 0)[1]
    status = os.waitstatus_to_exitcode(result)
    if shown is None or status != 0:
        print(plain(output)[-3000:], file=sys.stderr)
        sys.exit(f"{command[0]}: {'no ' + repr(text) if shown is None else 'text shown'}, exit status {status}")
    print(f"{command[0]}: {text!r} after {shown:.2f} s")


def plain(output):
    """The text without its control sequences."""
    return re.sub(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[()].|[=>78])", "", output.decode(errors="replace"))


main()
