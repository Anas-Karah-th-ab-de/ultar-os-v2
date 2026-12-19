#!/usr/bin/env python3
"""Binds every PASS of docs/PRE-PRODUCTION-READINESS.md to a gate (OFFEN-PLAN 7.30 a).

A row of the readiness table that says PASS must name its proof: a test script of the repository
(`tools/kern-test/<x>.sh`, `tools/<...>.sh|.py`, named by file name) or a test program of the kernel image
(`kernel/ultar-kern/user/<x>.c`, named by its program name) or a test file by its path from the repository root
(`system/.../tests/x.rs`, `.github/workflows/ci.yml`). Without one the row is a claim, not a proof.

  nachweise.py                 static: every PASS row names a proof that exists in the repository
  nachweise.py --lauf LOG      also: every named script that has a verdict line ("NAME: ALLES OK") must show
                               that verdict as `ok` in LOG (the output of tools/kern-test/ci.sh) – a PASS whose
                               gate was red or missing in the run is reported. Scripts ci.sh does not run are
                               listed as "nicht im Lauf" (not a failure: they run in other jobs)
  nachweise.py --selbsttest    the parser on fixed rows
Exit 1 on any finding.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DOC = os.path.join(ROOT, "docs", "PRE-PRODUCTION-READINESS.md")
TOKEN = re.compile(r"`?([A-Za-z0-9_./-]+/[A-Za-z0-9_.-]+|[A-Za-z0-9_.-]+\.(?:sh|py)|[a-z][a-z0-9_-]{3,})`?")
VERDICT = re.compile(r'"([A-Z][A-Z0-9-]+(?: [A-Z0-9-]+)?): ALLES OK')


def index():
    """file name -> path for every script under tools/, and the names of the kernel's test programs."""
    scripts, programs = {}, set()
    for base, dirs, files in os.walk(os.path.join(ROOT, "tools")):
        dirs[:] = [d for d in dirs if d not in ("target", "node_modules", ".git")]
        for f in files:
            if f.endswith((".sh", ".py")):
                scripts.setdefault(f, os.path.join(base, f))
    user = os.path.join(ROOT, "kernel", "ultar-kern", "user")
    if os.path.isdir(user):
        programs = {f[:-2] for f in os.listdir(user) if f.endswith(".c")}
    return scripts, programs


def rows(text):
    """(line number, criterion, evidence) of every table row whose state column starts with PASS."""
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) >= 4 and cells[2].startswith("PASS"):
            out.append((n, f"{cells[0]} / {cells[1]}", cells[3]))
    return out


def proofs(evidence, scripts, programs):
    found = []
    for t in TOKEN.findall(evidence):
        name = os.path.basename(t)
        if name in scripts or t in programs:
            found.append(name)
        elif "/" in t and os.path.isfile(os.path.join(ROOT, t)):
            found.append(t)
    return sorted(set(found))


def verdict_of(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            found = VERDICT.findall(f.read())
    except OSError:
        return None
    # the script's own verdict is its last one (earlier ones are of test programs it starts)
    return found[-1] if found and not path.endswith("/ci.sh") else None


def check(log=None):
    scripts, programs = index()
    with open(DOC, encoding="utf-8") as f:
        table = rows(f.read())
    bad, lines = 0, []
    run = None
    if log:
        with open(log, encoding="utf-8", errors="replace") as f:
            run = f.read()
    for n, what, ev in table:
        found = proofs(ev, scripts, programs)
        if not found:
            bad += 1
            lines.append(f"FEHLT  Zeile {n}: {what} ist PASS ohne Tor im Repository")
            continue
        if run is None:
            continue
        for name in found:
            path = scripts.get(name)
            v = verdict_of(path) if path else None
            if not v:
                continue
            if re.search(rf"^ok\s+{re.escape(v)}\b", run, re.M):
                continue
            if re.search(rf"^FAIL\s+{re.escape(v)}\b", run, re.M):
                bad += 1
                lines.append(f"ROT    Zeile {n}: {what} – {name} ({v}) im Lauf rot")
            else:
                lines.append(f"info   Zeile {n}: {what} – {name} ({v}) nicht im Lauf")
    lines.append(f"nachweise: {len(table)} PASS-Zeilen, {bad} Befund(e)")
    print("\n".join(lines))
    return 1 if bad else 0


def selbsttest():
    text = ("| A | b | PASS | `panik-test.sh` (25) – QEMU-CI | K-08 |\n"
            "| C | d | PASS | nur eine Behauptung | – |\n"
            "| E | f | FAIL | `ab-test.sh` | – |\n")
    r = rows(text)
    if [x[0] for x in r] != [1, 2]:
        print(f"selbsttest: rows {r}")
        return 1
    found = proofs(r[0][2], {"panik-test.sh": "x"}, set())
    none = proofs(r[1][2], {"panik-test.sh": "x"}, {"rechtetest"})
    prog = proofs("`rechtetest`, `zelltest`", {}, {"rechtetest"})
    if found != ["panik-test.sh"] or none != [] or prog != ["rechtetest"]:
        print(f"selbsttest: proofs {found} {none} {prog}")
        return 1
    print("nachweise.py selbsttest: ok")
    return 0


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[:1] == ["--selbsttest"]:
        sys.exit(selbsttest())
    if a[:1] == ["--lauf"] and len(a) == 2:
        sys.exit(check(a[1]))
    if a:
        print(__doc__)
        sys.exit(2)
    sys.exit(check())
