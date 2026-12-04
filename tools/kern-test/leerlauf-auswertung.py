#!/usr/bin/env python3
"""Rates per second between two samples of tools/kern-test/leerlauf-mess.sh.

   leerlauf-auswertung.py <log> <from> <to> [<from> <to> ...]

Prints for each pair of sample numbers: the idle share of all processors, threads woken per second
(poll-like waits, blocking waits, why the poll-like ones), system calls, wake passes, sleeps of the
scheduler, events by source, and the processor time of the busiest programs (ms per second)."""
import re, sys

text = open(sys.argv[1], "rb").read().decode("utf-8", "replace").replace("\r", "")
samples = {}
for m in re.finditer(r"MESS-ANFANG (\S+)\n(.*?)MESS-SCHLUSS \1", text, re.S):
    samples[m.group(1)] = m.group(2)


def parse(body):
    d = {"prog": {}, "ev": {}}
    lines = body.split("\n")
    d["t"] = float(lines[0].split()[0])
    for line in lines:
        w = line.split()
        if not w:
            continue
        if w[0] == "cpu":
            d["busy"], d["idle"] = int(w[1]), int(w[4])
        elif w[0] == "weckungen":
            n = [int(x) for x in w[1:] if x.isdigit()]
            d["woke"] = n[:6]
            d["why"] = n[6:11] + n[16:18]
            slash = w.index("/")
            d["passes"], d["gen"] = int(w[slash + 1]), int(w[slash + 3])
        elif w[0] == "ereignisse":
            d["ev"] = {k: int(v) for k, v in (x.rsplit(":", 1) for x in w[1:])}
        elif w[0] == "systemaufrufe":
            d["sys"] = int(w[1])
        elif w[0] == "planer":
            d["planer"] = {w[i]: int(w[i + 1]) for i in range(1, len(w) - 1, 2)}
        elif len(w) == 8 and w[0].isdigit() and w[1].isdigit():
            name = w[7]
            run, kern, runs = d["prog"].get(name, (0, 0, 0))
            d["prog"][name] = (run + int(w[1]), kern + int(w[2]), runs + int(w[3]))
    return d


for a, b in zip(sys.argv[2::2], sys.argv[3::2]):
    x, y = parse(samples[a]), parse(samples[b])
    dt = y["t"] - x["t"]
    r = lambda u, v: (v - u) / dt
    busy, idle = y["busy"] - x["busy"], y["idle"] - x["idle"]
    print(f"Proben {a}->{b}: {dt:.0f} s")
    print(f"  idle {100 * idle / max(1, busy + idle):.2f} %")
    names = ["poll", "net", "futex", "sleep", "child", "sonst"]
    print("  geweckt/s " + " ".join(f"{n} {r(u, v):.0f}" for n, u, v in zip(names, x["woke"], y["woke"])))
    why = ["ereignis", "eingabe", "frist", "signal", "signalfd", "nachschau", "nachschau-net"]
    print("  poll-grund/s " + " ".join(f"{n} {r(u, v):.0f}" for n, u, v in zip(why, x["why"], y["why"])))
    print(f"  systemaufrufe/s {r(x['sys'], y['sys']):.0f}  weckdurchlaeufe/s {r(x['passes'], y['passes']):.0f}  ereignisse(gesamt)/s {r(x['gen'], y['gen']):.0f}")
    p, q = x.get("planer", {}), y.get("planer", {})
    print("  planer/s " + " ".join(f"{k} {r(p[k], q[k]):.0f}" for k in ("marke_vergeblich", "marke_schlaf", "marke_geweckt", "ereignis_geweckt", "bereit_geweckt", "schlaf") if k in p and k in q))
    ev = sorted(((r(x["ev"].get(k, 0), v), k) for k, v in y["ev"].items()), reverse=True)
    print("  ereignisse/s " + " ".join(f"{k} {v:.0f}" for v, k in ev if v >= 0.5))
    progs = sorted(((r(x["prog"].get(k, (0, 0, 0))[0], v[0]), r(x["prog"].get(k, (0, 0, 0))[1], v[1]), r(x["prog"].get(k, (0, 0, 0))[2], v[2]), k) for k, v in y["prog"].items()), reverse=True)
    for run, kern, runs, k in progs[:8]:
        print(f"  {k:18} rechnen {run:7.1f} ms/s  davon Kern {kern:7.1f} ms/s  laeufe {runs:6.0f}/s")
