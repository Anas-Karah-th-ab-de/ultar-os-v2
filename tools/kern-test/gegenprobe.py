#!/usr/bin/env python3
"""Shows that every gate of ci.sh turns red: builds a known fault into a copy of the sources, runs the gate on it and wants it
red, with the words that name the fault (OFFEN-PLAN 7.28 d; docs/archiv/integration/ci.md "Gegenproben").

  gegenprobe.py --pruefen           the list against the sources, without a build (job `gate`): every gate has a fault or a
                                    reason, every line that is to be changed is there exactly once. Findings are warnings
                                    there (--streng: exit 1); the weekly run (gegenprobe.yml) needs them mended
  gegenprobe.py --lauf [NAME…]      builds and runs them (all, or those of these gates); exit 1 when a gate stayed green or was
                                    red for another reason. Needs what ci.sh needs, a clean checkout, about two hours for all
  gegenprobe.py --selbsttest        the rules with a stand-in list

The list: tools/kern-test/gegenproben.toml, one [[probe]] per fault:
  tor = ["NAME", …]     the gates that must see it
  fehler = "…"          what is broken, in words
  datei, alt, neu       the change of the source: `alt` stands there exactly once (or `aenderung` = a list of such tables)
  rot = "REGEX"         what the gate's output must say then (its FAIL line)
  stuecke = ["kern"]    pieces of vorbau.sh to build anew (default: from the folder of `datei` and what the gate needs)
  umgebung = { … }      environment of the gate, e.g. one app instead of all
  voll = true           the piece `kern` with the shipped kernel too (built twice), for a gate that looks at it
[ohne]                  NAME = "why no fault can be built in"
Faults of the kernel, its drivers and the loader are built and run in copies of the checkout side by side (--bahnen, 3), those
of programs one after the other in the checkout itself, whose build directory is warm; the file is put back afterwards.
"""
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

HIER = os.path.dirname(os.path.abspath(__file__))
WURZEL = os.path.dirname(os.path.dirname(HIER))
sys.path.insert(0, HIER)
import tore  # noqa: E402

LISTE = os.path.join(HIER, "gegenproben.toml")
KERNE = ("kern", "kern-verity", "kern-ab", "kern-panik", "kern-ferntest", "kern-recovery", "kern-xhci", "kern-start")
# folder of a source -> the pieces that carry it (among those the gate needs)
ORTE = (("kernel/ultar-loader/", ("lader",)), ("kernel/", KERNE), ("drivers/", KERNE), ("tools/kern-test/ab-agent/", ("programme",)),
        ("tools/kern-test/", ()), ("tools/vm/", ("abbild",)), ("tools/", ("programme",)), ("scripts/", ()), ("", ("programme",)))


class Probe:
    def __init__(self, d):
        self.tore, self.fehler, self.rot = d["tor"], d["fehler"], d["rot"]
        self.aenderung = [(x["datei"], x["alt"], x["neu"]) for x in d.get("aenderung", [d])]
        self.stuecke, self.umgebung, self.voll = d.get("stuecke"), d.get("umgebung", {}), d.get("voll", False)

    def im_arbeitsbereich(self):
        """Whether it changes a program of the workspace (built where the build directory is warm)."""
        return not all(datei.startswith(("kernel/", "drivers/")) for datei, _, _ in self.aenderung)

    def baut(self, tor):
        """The pieces of `tor` this fault has to be built into."""
        if self.stuecke is not None:
            return [s for s in self.stuecke if s in tor.braucht or s == "abbild"]
        orte = {s for datei, _, _ in self.aenderung for s in next(p for ort, p in ORTE if datei.startswith(ort))}
        return [b for b in tor.braucht if b in orte]


def tafel(wurzel=WURZEL):
    with tempfile.NamedTemporaryFile("w", suffix=".tsv") as f:
        f.write(subprocess.run(["bash", "tools/kern-test/ci.sh", "--liste", "--roh"], cwd=wurzel, capture_output=True, text=True, check=True).stdout)
        f.flush()
        return {t.name: t for t in tore.lesen(f.name)}


def lesen(pfad):
    d = tomllib.load(open(pfad, "rb"))
    return [Probe(x) for x in d.get("probe", [])], d.get("ohne", {})


def befunde(proben, ohne, namen, wurzel=WURZEL):
    """What is wrong with the list itself."""
    out = []
    mit = {t for p in proben for t in p.tore}
    out += [f"{t}: no fault in gegenproben.toml and no reason under [ohne]" for t in namen if t not in mit and t not in ohne]
    out += [f"{t}: no such gate in ci.sh" for t in sorted(mit | set(ohne)) if t not in namen]
    out += [f"{t}: has a fault and stands under [ohne]" for t in sorted(mit & set(ohne))]
    for p in proben:
        for datei, alt, neu in p.aenderung:
            pfad = os.path.join(wurzel, datei)
            zahl = open(pfad, encoding="utf-8").read().count(alt) if os.path.isfile(pfad) else -1
            if zahl != 1:
                wie = "the file is gone" if zahl < 0 else f"the line to change is there {zahl} times"
                out.append(f"{p.tore[0]} ({p.fehler}): {datei}: {wie}")
            if alt == neu or not p.rot:
                out.append(f"{p.tore[0]} ({p.fehler}): changes nothing, or names no words of the red gate")
    return out


def urteil(probe, zustand, text):
    """(good, sentence) for a gate that ran on the fault."""
    if zustand == tore.GRUEN:
        return False, "stayed GREEN on this fault"
    if zustand != tore.ROT:
        return False, f"did not judge it ({zustand})"
    if not re.search(probe.rot, text, re.M):
        zeile = next((z for z in text.splitlines() if z.startswith("FAIL")), text.strip().splitlines()[-1] if text.strip() else "no output")
        return False, f"red, but not for this fault (/{probe.rot}/ is not in its output): {zeile[:200]}"
    return True, re.search(probe.rot, text, re.M).group(0)[:160]


# ---- the run ----

def ruf(befehl, ordner, umgebung=None, frist=5400):
    return subprocess.run(befehl, cwd=ordner, env={**os.environ, **(umgebung or {})}, capture_output=True, text=True, errors="replace", timeout=frist)


def aendern(ordner, probe):
    for datei, alt, neu in probe.aenderung:
        pfad = os.path.join(ordner, datei)
        text = open(pfad, encoding="utf-8").read()
        if text.count(alt) != 1:
            raise LookupError(f"{datei}: the line to change is there {text.count(alt)} times")
        open(pfad, "w", encoding="utf-8").write(text.replace(alt, neu))


def zurueck(ordner, probe):
    subprocess.run(["git", "checkout", "-q", "--", *(d for d, _, _ in probe.aenderung)], cwd=ordner, check=True)


def eine(probe, namen, tafel_, ordner, nr, grund):
    """Builds `probe` in `ordner` and runs its gates there; [(gate, good, sentence, seconds)]."""
    erg = []
    vorbau = os.path.join(ordner, "out/v")
    umgebung = {"VORBAU": "out/v", "CI": "true", "KERN_TIEFE": "", "ULTAR_VORBAU_LAGER": "", "VORBAU_PROBE": "0" if probe.voll else "1",
                "ULTAR_BAUPFAD": os.environ.get("ULTAR_BAUPFAD", "/tmp/ultar-os-bau") + f"-g{nr}"}
    t0 = time.time()
    try:
        aendern(ordner, probe)
        for name in namen:
            tor = tafel_[name]
            bauen = probe.baut(tor)
            shutil.rmtree(vorbau, ignore_errors=True)
            os.makedirs(vorbau)
            for s in {*tor.braucht, *(v for b in tor.braucht for v in tore.BAU_NACH.get(b, ()))} - set(bauen):
                subprocess.run(["cp", "-al", os.path.join(grund, s), os.path.join(vorbau, s)], check=True)
            for s in bauen:
                r = ruf(["bash", "tools/kern-test/vorbau.sh", s], ordner, umgebung)
                if r.returncode:
                    erg.append((name, False, f"does not build ({s}): " + "\n".join((r.stdout + r.stderr).splitlines()[-12:]), time.time() - t0))
                    break
            else:
                ruf(["bash", "tools/kern-test/ci.sh", "--tor", name], ordner,
                    {**umgebung, **probe.umgebung, "VORBAU_FERTIG": "1", "TORE": "out/t", "KERN_NEBEN": "1"})
                e = json.load(open(os.path.join(ordner, "out/t/ergebnis.json"), encoding="utf-8"))["tore"][0]
                pfad = os.path.join(ordner, "out/t", tor.ordner, "ausgabe.txt")
                text = open(pfad, encoding="utf-8", errors="replace").read() if os.path.exists(pfad) else ""
                gut, satz = urteil(probe, e["zustand"], text)
                erg.append((name, gut, satz, time.time() - t0))
                ziel = os.path.join(os.environ.get("GEGENPROBE_LOGS", os.path.join(WURZEL, "out/gegenprobe")), tor.ordner)
                os.makedirs(ziel, exist_ok=True)
                open(os.path.join(ziel, "ausgabe.txt"), "w", encoding="utf-8").write(f"{probe.fehler}\n{'gesehen' if gut else 'NICHT gesehen'}: {satz}\n\n{text}")
            t0 = time.time()
    except Exception as e:  # one broken probe does not end the run
        erg.append((namen[0], False, f"{type(e).__name__}: {e}", time.time() - t0))
    finally:
        zurueck(ordner, probe)
    return erg


def laufen(nur, bahnen):
    tafel_ = tafel()
    proben, ohne = lesen(LISTE)
    schlecht = befunde(proben, ohne, list(tafel_))
    auftrag = [(p, [t for t in p.tore if t in tafel_ and (not nur or t in nur)]) for p in proben]
    auftrag = [(p, n) for p, n in auftrag if n]
    fest = {s for _, n in auftrag for t in n for s in tafel_[t].braucht}
    fest |= {v for b in fest for v in tore.BAU_NACH.get(b, ())}
    print(f"gegenprobe: {len(auftrag)} faults for {sum(len(n) for _, n in auftrag)} gates; building {' '.join(sorted(fest))}", flush=True)
    r = ruf(["bash", "tools/kern-test/vorbau.sh", *sorted(fest - {"abbild"}), *(["abbild"] if "abbild" in fest else [])], WURZEL)
    if r.returncode:
        print(r.stdout[-6000:] + r.stderr[-2000:])
        print("GEGENPROBE: FEHLER (the sources without a fault do not build)")
        return 1
    grund = os.path.join(WURZEL, os.environ.get("VORBAU", "out/vorbau"))
    hier = [a for a in auftrag if a[0].im_arbeitsbereich()]
    dort = [a for a in auftrag if a not in hier]
    dort.sort(key=lambda a: -sum(tafel_[t].sek for t in a[1]))
    ordner = [os.path.join(WURZEL, "out/gp", str(i)) for i in range(1, bahnen + 1)]
    for o in ordner if dort else []:   # short names: a socket's path has at most 107 characters
        shutil.rmtree(o, ignore_errors=True)
        subprocess.run(["git", "clone", "-q", "--shared", WURZEL, o], check=True)
    ergebnis = []

    def melden(p, erg):
        for name, gut, satz, sek in erg:
            ergebnis.append((name, gut))
            print(f"{'ok   ' if gut else 'FAIL '} {name}: {p.fehler} - {satz} [{sek:.0f} s]", flush=True)

    def bahn(i):
        while dort:
            p, namen = dort.pop(0)
            melden(p, eine(p, namen, tafel_, ordner[i], i + 1, grund))

    def werkstatt():
        for p, namen in hier:
            melden(p, eine(p, namen, tafel_, WURZEL, 0, grund))

    with concurrent.futures.ThreadPoolExecutor(bahnen + 1) as pool:
        for f in [pool.submit(werkstatt)] + [pool.submit(bahn, i) for i in range(bahnen)]:
            f.result()
    for s in schlecht:
        print(f"FAIL  {s}")
    rot = sum(not g for _, g in ergebnis) + len(schlecht)
    for o in ordner:
        shutil.rmtree(o, ignore_errors=True)
    print(f"GEGENPROBE: {'FEHLER' if rot else 'ALLES OK'} ({sum(g for _, g in ergebnis)} of {len(ergebnis)} faults seen by their gates, {len(schlecht)} findings in the list, "
          f"{len(ohne)} gates without a fault)")
    return 1 if rot else 0


def selbsttest():
    with tempfile.TemporaryDirectory() as w:
        os.makedirs(os.path.join(w, "kernel"))
        open(os.path.join(w, "kernel/a.rs"), "w").write("eins\nzwei\nzwei\n")
        p = lambda **a: Probe({"tor": ["A"], "fehler": "f", "datei": "kernel/a.rs", "alt": "eins", "neu": "drei", "rot": "FAIL  a", **a})
        assert befunde([p()], {"B": "geht nicht"}, ["A", "B"], w) == []
        for was, proben, ohne in (("a gate without a fault", [p()], {}), ("a gate nobody has", [p(tor=["A", "C"])], {"B": "x"}), ("both", [p()], {"A": "x", "B": "x"}),
                                  ("a line that is gone", [p(alt="vier")], {"B": "x"}), ("a line that is there twice", [p(alt="zwei")], {"B": "x"}),
                                  ("a change that changes nothing", [p(neu="eins")], {"B": "x"}), ("a file that is gone", [p(datei="kernel/b.rs")], {"B": "x"})):
            assert len(befunde(proben, ohne, ["A", "B"], w)) == 1, was
        t = tore.Tor("A\t9\tbraucht=kern,kern-panik,programme")
        assert p().baut(t) == ["kern", "kern-panik"] and p(datei="system/x.rs").baut(t) == ["programme"] and p(datei="tools/kern-test/x.sh").baut(t) == []
        assert p(stuecke=["kern-panik"]).baut(t) == ["kern-panik"]
        assert urteil(p(), "rot", "ok x\nFAIL  a: b")[0]
        assert not urteil(p(), "ok", "FAIL  a")[0] and not urteil(p(), "umgebung", "FAIL  a")[0] and not urteil(p(), "rot", "FAIL  other")[0]
    proben, ohne = lesen(LISTE)
    print(f"GEGENPROBE-SELBSTTEST: ALLES OK ({len(proben)} faults in the list, {len(ohne)} gates without one)")
    return 0


def main(argv):
    if argv[:1] == ["--selbsttest"]:
        return selbsttest()
    if argv[:1] == ["--pruefen"]:
        proben, ohne = lesen(LISTE)
        namen = list(tafel())
        b = befunde(proben, ohne, namen)
        for x in b:
            print(f"::warning title=Gegenprobe veraltet::{x}" if os.environ.get("GITHUB_ACTIONS") and "--streng" not in argv else f"FAIL  {x}")
        print(f"gegenprobe: {len(proben)} faults, {len(namen)} gates, {len(ohne)} without one, {len(b)} finding(s)")
        return 1 if b and "--streng" in argv else 0
    if argv[:1] == ["--lauf"]:
        bahnen = int(argv[argv.index("--bahnen") + 1]) if "--bahnen" in argv else 3
        return laufen([a for i, a in enumerate(argv[1:], 1) if a != "--bahnen" and argv[i - 1] != "--bahnen"], bahnen)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
