#!/usr/bin/env python3
"""Pass rate of every gate over several runs of tools/kern-test/ci.sh (OFFEN-PLAN 7.28 b).

The kernel gates print one line each: `ok    NAME: ...` or `FAIL  NAME ...` (skips are not counted).
This tool reads the output of several runs and says, per gate, how many runs it passed. A gate that
failed in some runs but not in all is unstable ("wackelt"): that is what the nightly run of
.github/workflows/stabilitaet.yml is for. A gate that failed in every run is plainly red.

  stabilitaet.py LOG...              table (Markdown) on stdout; exit 1 if any gate failed in any run
  stabilitaet.py --json OUT LOG...   also writes the counts as JSON (for the next nights' comparison)
  stabilitaet.py --selbsttest        checks the name rule on fixed lines
"""
import json
import re
import sys

LINE = re.compile(r"^(ok|FAIL)\s+(.*)$")
GROUP = re.compile(r"\s*\(([^()]*)\)")


def gate(text):
    """The gate's name: the part before the first ': ', plus every bracketed variant without a digit
    ("(tpm-crb)", "(flr)"); counts such as "(27 checks)" are dropped, so ok and FAIL lines match."""
    head = text.split(": ", 1)[0]
    groups = GROUP.findall(text)
    base = GROUP.sub("", head).strip()
    variants = [g for g in groups if not any(ch.isdigit() for ch in g)]
    return base + "".join(f" ({v})" for v in variants)


def read(path):
    seen = {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = LINE.match(line.rstrip("\n"))
            if not m:
                continue
            name = gate(m.group(2))
            # a gate seen twice in one run (a retry, a summary) counts as failed if any line failed
            seen[name] = seen.get(name, True) and m.group(1) == "ok"
    return seen


def table(runs):
    names = sorted({n for r in runs for n in r})
    rows, bad = [], 0
    for n in names:
        ran = [r[n] for r in runs if n in r]
        passed = sum(ran)
        state = "stabil" if passed == len(ran) else ("rot" if passed == 0 else "wackelt")
        bad += state != "stabil"
        rows.append((state != "stabil", n, passed, len(ran), state))
    rows.sort(key=lambda r: (not r[0], r[1]))
    out = [f"Tore: {len(names)}, Läufe: {len(runs)}, nicht stabil: {bad}", "",
           "| Tor | bestanden | Läufe | Zustand |", "|---|---|---|---|"]
    out += [f"| {n} | {p} | {t} | {s} |" for _, n, p, t, s in rows]
    return "\n".join(out), bad, {n: [sum(r[n] for r in runs if n in r), sum(n in r for r in runs)] for n in names}


def selbsttest():
    cases = {
        "SEAL-E2E: ALLES OK (27 checks) (tpm-crb)": "SEAL-E2E (tpm-crb)",
        "SEAL-E2E (tpm-crb)": "SEAL-E2E (tpm-crb)",
        "PCI-GRIFF: ALLES OK (flr)": "PCI-GRIFF (flr)",
        "PCI-GRIFF (flr)": "PCI-GRIFF (flr)",
        "intel-display unit tests (123 passed)": "intel-display unit tests",
        "ZELLTEST: ALLES OK": "ZELLTEST",
    }
    for text, want in cases.items():
        got = gate(text)
        if got != want:
            print(f"selbsttest: {text!r} -> {got!r}, erwartet {want!r}")
            return 1
    runs = [{"A": True, "B": True}, {"A": True, "B": False}, {"A": False}]
    text, bad, counts = table(runs)
    if bad != 2 or counts != {"A": [2, 3], "B": [1, 2]} or "| A | 2 | 3 | wackelt |" not in text:
        print("selbsttest: table falsch\n" + text)
        return 1
    print("stabilitaet.py selbsttest: ok")
    return 0


def main(argv):
    if argv[:1] == ["--selbsttest"]:
        return selbsttest()
    out_json = None
    if argv[:1] == ["--json"]:
        out_json, argv = argv[1], argv[2:]
    if not argv:
        print(__doc__)
        return 2
    runs = [read(p) for p in argv]
    text, bad, counts = table(runs)
    print(text)
    if out_json:
        with open(out_json, "w", encoding="utf-8") as f:
            json.dump({"laeufe": len(runs), "tore": counts}, f, indent=1, sort_keys=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
