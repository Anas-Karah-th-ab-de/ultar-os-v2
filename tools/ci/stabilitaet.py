#!/usr/bin/env python3
"""Pass rate of every gate over several runs of tools/kern-test/ci.sh (OFFEN-PLAN 7.28 b).

The kernel gates print one line each: `ok    NAME: ...` or `FAIL  NAME ...` (skips are not counted).
This tool reads the output of several runs and says, per gate, how many runs it passed. A gate that
failed in some runs but not in all is unstable ("wackelt"): that is what the nightly run of
.github/workflows/stabilitaet.yml is for. A gate that failed in every run is plainly red. A gate that failed on its
surroundings ("FAIL  NAME: UMGEBUNG, nicht der Code: …", tools/kern-test/tore.py) says nothing about itself: the run is
counted in a column of its own, and a gate that no run measured is red as well ("nicht gemessen").

  stabilitaet.py LOG...              table (Markdown) on stdout; exit 1 if any gate failed in any run
  stabilitaet.py --json OUT LOG...   also writes the counts as JSON (for the next nights' comparison)
  stabilitaet.py --selbsttest        checks the name rule on fixed lines
"""
import json
import re
import sys
import tempfile

LINE = re.compile(r"^(ok|FAIL)\s+(.*)$")
UMGEBUNG = ": UMGEBUNG, nicht der Code"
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
            if UMGEBUNG in line:
                seen.setdefault(name, None)
                continue
            # a gate seen twice in one run (a retry, a summary) counts as failed if any line failed
            seen[name] = seen.get(name) is not False and m.group(1) == "ok"
    return seen


def table(runs):
    names = sorted({n for r in runs for n in r})
    rows, bad = [], 0
    for n in names:
        ran = [r[n] for r in runs if r.get(n) is not None]
        umgebung = sum(n in r and r[n] is None for r in runs)
        passed = sum(ran)
        state = "nicht gemessen" if not ran else "stabil" if passed == len(ran) else ("rot" if passed == 0 else "wackelt")
        bad += state != "stabil"
        rows.append((state != "stabil", n, passed, len(ran), umgebung, state))
    rows.sort(key=lambda r: (not r[0], r[1]))
    out = [f"Tore: {len(names)}, Läufe: {len(runs)}, nicht stabil: {bad}", "",
           "| Tor | bestanden | Läufe | an der Umgebung gescheitert | Zustand |", "|---|---|---|---|---|"]
    out += [f"| {n} | {p} | {t} | {u or '–'} | {s} |" for _, n, p, t, u, s in rows]
    return "\n".join(out), bad, {n: [p, t] for _, n, p, t, _, _ in rows}


def selbsttest():
    cases = {
        "SEAL-E2E: ALLES OK (27 checks) (tpm-crb)": "SEAL-E2E (tpm-crb)",
        "SEAL-E2E (tpm-crb)": "SEAL-E2E (tpm-crb)",
        "PCI-GRIFF: ALLES OK (flr)": "PCI-GRIFF (flr)",
        "PCI-GRIFF (flr)": "PCI-GRIFF (flr)",
        "intel-display unit tests (123 passed)": "intel-display unit tests",
        "ZELLTEST: ALLES OK": "ZELLTEST",
        "SECUREBOOT: ALLES OK (118 checks) [494 s]": "SECUREBOOT",
        "SECUREBOOT: Code 1 [402 s]": "SECUREBOOT",
        "PCI-GRIFF: ALLES OK (3 checks) (flr) [9 s]": "PCI-GRIFF (flr)",
        "PCI-GRIFF (flr): nach 1800 s abgebrochen [1800 s]": "PCI-GRIFF (flr)",
    }
    for text, want in cases.items():
        got = gate(text)
        if got != want:
            print(f"selbsttest: {text!r} -> {got!r}, erwartet {want!r}")
            return 1
    runs = [{"A": True, "B": True}, {"A": True, "B": False}, {"A": False}]
    text, bad, counts = table(runs)
    if bad != 2 or counts != {"A": [2, 3], "B": [1, 2]} or "| A | 2 | 3 | – | wackelt |" not in text:
        print("selbsttest: table falsch\n" + text)
        return 1
    # as tore.py writes it: the lines of a red gate are set in and are no gates; a broken computer is no unstable gate
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
        f.write("ok    A: ALLES OK [3 s]\nFAIL  B: Code 1 [9 s]\n    ok    inner: fine\n    FAIL  inner: not fine\n"
                "FAIL  C: UMGEBUNG, nicht der Code: Spiegel antwortet nicht [70 s]\n")
        f.flush()
        got = read(f.name)
    text, bad, counts = table([got, {"A": True, "B": False, "C": None}])
    if got != {"A": True, "B": False, "C": None} or bad != 2 or "| C | 0 | 0 | 2 | nicht gemessen |" not in text:
        print(f"selbsttest: Umgebung falsch\n{got}\n{text}")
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
