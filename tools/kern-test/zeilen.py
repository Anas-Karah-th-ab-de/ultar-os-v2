"""What a test machine writes to its serial line, printed in whole lines. A script that prints the machine's output as it
comes and lines of its own in between tears a line of the machine now and then: on 25.12.2026 the log said "APPTEST: ALLES O",
then a line of the script, then "K", and the gate that looked for "APPTEST: ALLES OK" was red though all was well (1 of 9
runs on the G1, the CI run of that day). heard(d) prints the lines that are complete, rest() what is left at the end."""
import sys

_open = b""


def heard(d):
    global _open
    whole, end, _open = (_open + d).rpartition(b"\n")
    sys.stdout.write((whole + end).decode("utf-8", "replace"))
    sys.stdout.flush()


def rest():
    global _open
    if _open:
        print(_open.decode("utf-8", "replace"), flush=True)
    _open = b""
