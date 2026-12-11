"""Run a command that counts as it goes ("(921/1246)", as cargo-nextest prints) and show how far it is.

    python3 -I scripts/with-progress.py LABEL COMMAND ARG...

The count is kept in target/progress/<pid>.json ({"label", "done", "of", "startedAt"}), rewritten every second and
removed at the end: the progress rows above Claude Code's prompt read that folder. The command's output is passed
on, without the lines of tests that passed; its exit code is this script's.

For cargo-nextest, `--status-level pass` is added: without it nothing is printed before the end.
"""

import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import threading
import time

COUNT = re.compile(r"\(\s*(\d+)/(\d+)\)")
PASSED = re.compile(r"^\s*PASS \[")


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    label, command = sys.argv[1], sys.argv[2:]
    if "nextest" in command and "run" in command and not any(a.startswith("--status-level") for a in command):
        command[command.index("run") + 1 : command.index("run") + 1] = ["--status-level", "pass"]
    folder = pathlib.Path(__file__).resolve().parent.parent / "target/progress"
    folder.mkdir(parents=True, exist_ok=True)
    file = folder / f"{os.getpid()}.json"
    state = {"label": label, "done": 0, "of": 0, "startedAt": int(time.time() * 1000)}
    over = threading.Event()

    def keep():
        while True:
            new = file.with_suffix(".new")
            new.write_text(json.dumps(state))
            os.replace(new, file)
            if over.wait(1):
                return

    # (A time limit ends this script with TERM: the count's file goes, and the command with it.)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    writer = threading.Thread(target=keep)
    writer.start()
    run = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    assert run.stdout is not None
    try:
        for line in run.stdout:
            if m := COUNT.search(line):
                state["done"], state["of"] = max(state["done"], int(m[1])), int(m[2])
            if not PASSED.match(line):
                print(line, end="", flush=True)
        code = run.wait()
    finally:
        if run.poll() is None:
            run.terminate()
        over.set()
        writer.join()
        file.unlink(missing_ok=True)
    sys.exit(code if code >= 0 else 128 - code)


main()
