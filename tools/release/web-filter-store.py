#!/usr/bin/env python3
"""Lets the engine of a finished browser bundle translate its own filter list (tools/release/web-bundle.sh, x86_64).

    python3 -I tools/release/web-filter-store.py <tree>

<tree> is the bundle as a root (usr/lib/ultar/web …). WebKit makes an automaton of the rules once and keeps it; done here,
no device has to, and the first page of a new device is protected. The engine runs as on the device: as a user who is not
root, in a root with nothing but the bundle (bwrap), and without a network. It says over the browser's protocol
(apps/ultar-web/src/ipc) that it is up (101) and whether its list is at work (121: 0 no, 1 being translated, 2 yes).
A second start with an empty profile then has to find the automaton in the bundle. One line for CHECK.txt; exit 1 if the list
does not work.
"""
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

WEB = "usr/lib/ultar/web"
LIST = f"{WEB}/share/ultar-web/filter.json"
READY, FILTER, QUIT = 101, 121, 16
PATIENCE = 900


def message(sock):
    """(kind, payload) of the next message: u32 length, u8 kind, payload."""
    def take(n):
        got = b""
        while len(got) < n:
            more = sock.recv(n - len(got))
            if not more:
                raise EOFError("the engine ended")
            got += more
        return got
    body = take(struct.unpack("<I", take(4))[0])
    return body[0], body[1:]


def run(tree, work):
    """Starts the engine until its list is at work: (first state it said, seconds, what it wrote)."""
    ours, theirs = socket.socketpair()
    said = work / "said.txt"
    cell = ["bwrap", "--unshare-user", "--uid", "65534", "--gid", "65534", "--unshare-net", "--die-with-parent",
            "--tmpfs", "/", "--ro-bind", f"{tree}/usr", "/usr", "--bind", str(work), "/work", "--dev", "/dev",
            "--proc", "/proc", "--perms", "1777", "--tmpfs", "/tmp"]
    engine = [f"/{WEB}/libexec/ultar-web-engine", "--no-cell", "--direct", "--profile", "/work/profile", "--downloads",
              "/work", "--user-agent", "UltarWeb/bundle", "--filter", f"/{LIST}"]
    begun = time.monotonic()
    with said.open("wb") as err:
        child = subprocess.Popen(cell + engine, stdin=theirs, stdout=subprocess.DEVNULL, stderr=err,
                                 env={"PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8", "TZ": "UTC"})
    theirs.close()
    states = []
    try:
        ours.settimeout(PATIENCE)
        while not states or states[-1] == 1:
            kind, payload = message(ours)
            if kind == FILTER:
                states.append(payload[0])
            elif kind != READY:
                raise ValueError(f"message {kind} before the list was at work")
        seconds = time.monotonic() - begun
        ours.sendall(struct.pack("<IB", 1, QUIT))
        child.wait(30)
    except (EOFError, ValueError, OSError, subprocess.TimeoutExpired) as e:
        states.append(0)
        seconds = 0
        print(f"web-filter-store: {e}", file=sys.stderr)
    finally:
        child.kill()
        child.wait()
        ours.close()
    text = said.read_text(errors="replace")
    if states[-1] != 2:
        print(text[-3000:], file=sys.stderr)
        raise SystemExit("web-filter-store: the list is not at work")
    return states[0], seconds, [line.split("content filter: ")[1] for line in text.splitlines() if "content filter: " in line]


def main():
    tree = Path(sys.argv[1]).resolve()
    listed = tree / LIST
    name = "ContentRuleList-ultar-" + (tree / f"{LIST}.id").read_text().strip()
    store = Path(f"{listed}.store")
    shutil.rmtree(store, ignore_errors=True)
    with tempfile.TemporaryDirectory() as t:
        first, second = Path(t) / "1", Path(t) / "2"
        for folder in (first, second):
            (folder / "profile").mkdir(parents=True)
        state, _, wrote = run(tree, first)
        if state != 1:
            raise SystemExit("web-filter-store: the engine did not say that it translates the list")
        store.mkdir(mode=0o755)
        shutil.copyfile(first / "profile/filter" / name, store / name)
        (store / name).chmod(0o644)
        state, seconds, again = run(tree, second)
        if state != 2 or not any("from the bundle" in line for line in again):
            raise SystemExit(f"web-filter-store: the bundle's automaton was not taken: {again}")
    size = (store / name).stat().st_size / (1 << 20)
    print(f"filter: automaton {size:.1f} MiB, {'; '.join(wrote)}; from the bundle at work {seconds:.1f} s after the start")


if __name__ == "__main__":
    main()
