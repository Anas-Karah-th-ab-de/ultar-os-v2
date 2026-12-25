#!/usr/bin/env python3
"""What the protocol of the kernel's self test on a device says (OFFEN-PLAN 3.25): did the run come to its end, in which step
did it stand if not, which programs were fine, which lines name an error.
   remote-boot.sh collect | tools/kern-test/ferntest_lesen.py -      the protocol of a remote test (kernel `remote-test`)
   tools/kern-test/ferntest_lesen.py <drive>/ultar-kern/selbsttest.txt     the one of a test stick (scripts/make-kern-usb.sh)
   tools/kern-test/ferntest_lesen.py --selbsttest                    the rules against made protocols
Last line: "FERNTEST-PROTOKOLL: ALLES OK", or "FERNTEST-PROTOKOLL: FEHLER" and why. The kernel writes the protocol before every
longer step and every 10 s, so one that stops in the middle is the usual answer of a machine that hung."""
import re
import sys

STEP = re.compile(r"\[test\] Schritt: (\S+)")
END = re.compile(r"\[test\] Dauer des Selbsttests: (\d+) ms")
VERDICT = re.compile(r"^([A-ZÄÖÜ][A-Z0-9ÄÖÜ-]{3,}): (ALLES OK|OK\b|.*FEHLER.*)")
ERROR = re.compile(r"\bFEHLER\b|kernel panic|PANIK|kernel stop", re.I)
MISSING = re.compile(r"\[test\] Programm (\S+): nicht auf dem Stick")
# what the point asks for: these programs ran on the machine and said so
ASKED = {"grenztest": "GRENZTEST", "weckertest": "WECKERTEST", "spawntest": "SPAWNTEST"}


def lines_of(text):
    return [line.rstrip() for line in text.replace("\0", "").replace("\r", "").split("\n") if line.strip()]


def judge(text):
    """(what is said, line by line; why it is no pass)"""
    said, bad = [], []
    lines = lines_of(text)
    if not any("Selbsttest" in line for line in lines):
        return said, ["no protocol: the kernel did not reach the self test, or could not write the file"]
    steps, verdicts, step = [], {}, None
    for line in lines:
        if m := STEP.search(line):
            step = m[1]
            steps.append(step)
        if m := VERDICT.match(line.strip()):
            verdicts[m[1]] = m[2]
            said.append(f"{'ok  ' if 'FEHLER' not in m[2] else 'FAIL'}  {step}: {m[0].strip()}")
            if "FEHLER" in m[2]:
                bad.append(f"{m[1]}: {m[2]}")
        elif ERROR.search(line) and not END.search(line):
            said.append(f"??    {step}: {line.strip()[:200]}")
            if re.search(r"kernel panic|PANIK|kernel stop", line, re.I):
                bad.append("the kernel stopped")
    end = next((m for line in lines if (m := END.search(line))), None)
    if end:
        said.append(f"ok    the run came to its end after {int(end[1]) // 1000} s, {len(steps)} steps")
    else:
        where = steps[-1] if steps else "the devices, before the first program"
        said += [f"      … {line[:200]}" for line in lines[-6:]]
        bad.append(f"the run ended in step {where}")
    left_out = {m[1] for line in lines if (m := MISSING.search(line))}
    for program, name in ASKED.items():
        if program in left_out:
            bad.append(f"{program} is not on the medium")
        elif name not in verdicts and program in steps:
            bad.append(f"{program} began and gave no verdict")
        elif name not in verdicts and end:
            bad.append(f"{program} did not run")
    return said, bad


def report(text):
    said, bad = judge(text)
    print("\n".join(said))
    if bad:
        print("FERNTEST-PROTOKOLL: FEHLER " + "; ".join(dict.fromkeys(bad)))
    else:
        print("FERNTEST-PROTOKOLL: ALLES OK")
    return 1 if bad else 0


def made(*, stop=None, wrong=None, without=None, end=True):
    """A protocol as the kernel writes it: it stops in the step `stop`, `wrong` fails, `without` is not on the medium."""
    out = ["=== Ultar-Kern Selbsttest (Version 0.9.8) ===", "[test] Prozessorkerne: 16 von 16 gestartet OK"]
    for program in ("kerntest", "zelltest", "weckertest", "spawntest", "grenztest"):
        if program == without:
            out.append(f"[test] Programm {program}: nicht auf dem Stick")
            continue
        out += [f"[test] Schritt: {program}", f"[test] Programm {program}:", "ok     Teil 1"]
        if program == stop:
            return "\n".join(out + ["ok     Reihenfolge: der Fresser laeuft"]) + "   \0\0"
        out.append("FEHLER Konsole: 3 Zeilen fehlen" if program == wrong else "ok     Teil 2")
        out.append(f"{program.upper()}: " + ("1 FEHLER" if program == wrong else "ALLES OK"))
    if end:
        out.append("[test] Dauer des Selbsttests: 184000 ms, Kern läuft seit 190000 ms")
    return "\n".join(out) + " " * 40


def selftest():
    cases = [
        ("a whole run", made(), None),
        ("stood in grenztest", made(stop="grenztest"), "ended in step grenztest"),
        ("an error", made(wrong="weckertest"), "WECKERTEST: 1 FEHLER"),
        ("a program left out", made(without="spawntest"), "spawntest is not on the medium"),
        ("the end is missing", made(end=False), "ended in step grenztest"),
        ("a stop of the kernel", made() + "\nkernel panic: page fault", "the kernel stopped"),
        ("an empty file", " " * 4096, "no protocol"),
    ]
    for name, text, why in cases:
        _, bad = judge(text)
        fine = not bad if why is None else any(why in b for b in bad)
        print(f"{'ok  ' if fine else 'FAIL'}  {name}: {'; '.join(bad) or 'pass'}")
        if not fine:
            return 1
    print("FERNTEST-LESEN: ALLES OK")
    return 0


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    if sys.argv[1] == "--selbsttest":
        return selftest()
    data = sys.stdin.buffer.read() if sys.argv[1] == "-" else open(sys.argv[1], "rb").read()
    return report(data.decode("utf-8", "replace"))


if __name__ == "__main__":
    sys.exit(main())
