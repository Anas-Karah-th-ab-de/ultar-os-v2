#!/usr/bin/env python3
"""Runs the gates of tools/kern-test/ci.sh: the share of this computer, several side by side, each with a protocol, a
time and a state (docs/archiv/integration/ci.md "Tore"). ci.sh holds the table - one `tor` line per gate - and calls this.

  tore.py TABLE [--teil N] [--teile K] [--lauf RUN] [--nur NAME…] [--neben M]    runs them; exit 1 when one is not green
  tore.py TABLE --plan [--teile K] [--neben M]    the shares with their expected minutes; runs nothing
  tore.py TABLE --deckung [--uebernommen N] FILE…    the results (ergebnis.json) of all shares together: every gate ran
                                   exactly once and is green. N shares were not run again, because they passed for this
                                   very tree in another run (bestanden.sh): what is in no file is then theirs
  tore.py --selbsttest             the rules below with stand-in gates

One line of the table: name, seconds it takes (measured, for the shares only), options:
  allein             runs while nothing else of this job runs (it measures time)
  braucht=a,b        pieces of vorbau.sh it needs; `kern` also gives it an image of its own ($IMG)
  aus=VAR            VAR=0 switches it off. In full depth (KERN_TIEFE=voll) a gate that is off is a finding
  lauf=RUN           it belongs to another job of the CI (installer, apps, eingabe, test); without --lauf all run
  werkzeug=a,b       commands it needs; root: it needs root or `sudo -n`; kvm: a usable /dev/kvm. In the CI a missing one is
                     red, else "skip"
  frist=S            its time limit (1800)
  urteil=REGEX       the line that says it passed (default: "NAME: ALLES OK", with or without "ok" before it)
  darf=REGEX         lines beginning with "skip" that are allowed in it; any other makes it red in the CI
A gate passed when it ended with 0, its verdict is there and nothing in it was skipped that must not be. One that failed on
its surroundings (75, "UMGEBUNG: …", no space, no network, no KVM: tools/ci/umgebung.sh) runs once more and is then
reported as such: red as well, but the words say that the computer is broken, not the code.
Written: $TORE (out/tore)/<gate>/ausgabe.txt, for a red gate also protokolle/ with every text file its script had;
ergebnis.json with all states and times.
"""
import concurrent.futures
import itertools
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HIER = os.path.dirname(os.path.abspath(__file__))
WURZEL = os.path.dirname(os.path.dirname(HIER))
# seconds of the pieces of vorbau.sh, for the shares only; half of a cold build: a store or a kept target/ is usual
BAUZEIT = {"kern": 80, "lader": 10, "programme": 150, "fremdbereich": 60, "fremdwindows": 240, "abbild": 300}
BAUZEIT_KERN = 60
BAU_NACH = {"abbild": ("kern-verity", "lader", "programme")}
BAU_NEBEN = 6
GRUEN, ROT, UMGEBUNG, FEHLT, AUS = "ok", "rot", "umgebung", "fehlt", "aus"


class Tor:
    def __init__(self, zeile):
        name, sekunden, rest = (zeile.split("\t") + [""])[:3]
        self.name, self.sek = name, float(sekunden)
        self.allein = self.root = self.kvm = False
        self.braucht, self.werkzeug, self.aus, self.lauf, self.frist = [], [], "", "kern", 1800
        self.urteil = r"^(ok +)?" + re.escape(name.split(" (")[0]) + r": ALLES OK"
        self.darf = ""
        for o in filter(None, rest.split("\x1f")):
            schluessel, _, wert = o.partition("=")
            if o in ("allein", "root", "kvm"):
                setattr(self, o, True)
            elif schluessel in ("braucht", "werkzeug"):
                setattr(self, schluessel, wert.split(","))
            elif schluessel == "frist":
                self.frist = int(wert)
            elif schluessel in ("aus", "lauf", "urteil", "darf"):
                setattr(self, schluessel, wert)
            else:
                raise ValueError(f"{name}: unknown option {o}")
        self.ordner = re.sub(r"[^A-Za-z0-9.]+", "-", name).strip("-")


def lesen(pfad):
    tore = [Tor(z) for z in open(pfad, encoding="utf-8").read().splitlines() if z]
    doppelt = {t.name for t in tore if sum(u.name == t.name for u in tore) > 1}
    if doppelt:
        raise ValueError(f"two gates of one name: {sorted(doppelt)}")
    return tore


# ---- the shares ----

def dauer(tore, neben):
    """Seconds this share is expected to take: the pieces side by side, then the longest gate that is ready first."""
    fertig = {b: BAUZEIT.get(b, BAUZEIT_KERN) for t in tore for b in t.braucht}
    plaetze = [0.0] * neben
    for t in sorted((t for t in tore if not t.allein), key=lambda t: (-t.sek, t.name)):
        i = plaetze.index(min(plaetze))
        plaetze[i] = max(plaetze[i], max((fertig[b] for b in t.braucht), default=0)) + t.sek
    return max(plaetze + list(fertig.values())) + sum(t.sek for t in tore if t.allein)


def verteilen(tore, teile, neben=3):
    """`teile` shares of about the same length, the same on every computer: the longest gate first, each to the share that
    makes the longest one no longer, there where it costs least. A piece counts in every share that needs it, so gates of
    one piece stay together."""
    anteile, stand = [[] for _ in range(teile)], [0.0] * teile
    for t in sorted(tore, key=lambda t: (-t.sek * (neben if t.allein else 1), t.name)):
        neu = [dauer(a + [t], neben) for a in anteile]
        ziel = min(range(teile), key=lambda i: (max(neu[i], *stand), neu[i] - stand[i], neu[i], i))
        anteile[ziel].append(t)
        stand[ziel] = neu[ziel]
    return anteile


def plan(tore, teile, neben):
    summe = 0
    for i, anteil in enumerate(verteilen(tore, teile), 1):
        d = dauer(anteil, neben)
        summe += d
        print(f"Teil {i}: {d / 60:5.1f} min erwartet, {len(anteil)} Tore, {sum(t.sek for t in anteil) / 60:.1f} min nacheinander: "
              + ", ".join(f"{t.name} {t.sek:.0f}" for t in sorted(anteil, key=lambda t: -t.sek)))
    print(f"zusammen {summe / 60:.1f} min in {teile} Teilen, nacheinander {sum(t.sek for t in tore) / 60:.1f} min ({len(tore)} Tore)")


# ---- one gate ----

def umgebungsfehler(text, muster):
    m = re.search(muster, text, re.M)
    return m and text[text.rfind("\n", 0, m.start()) + 1:].split("\n", 1)[0].strip()[:200]


def fehlerstellen(text, hoechstens=80):
    """The errors in the output of a failed build, each up to its empty line: behind them may come thousands of lines of
    warnings, and then the end of the output does not say what is wrong."""
    aus, drin = [], False
    for z in text.splitlines():
        drin = bool(re.match(r"(error|FAIL)\b", z)) or drin and bool(z.strip())
        if drin:
            aus.append(z)
    return "\n".join(aus[:hoechstens])


def protokoll(pfad, name):
    """Whether a file left by a gate's script is something to read: by its name, or a text from `mktemp`, which has none."""
    if not 0 < os.path.getsize(pfad) < 64 << 20:
        return False
    if re.search(r"(^|[.-])(log|txt|out|err|json|md)([.-]|$)|^log", name):
        return True
    with open(pfad, "rb") as f:
        return name.startswith("tmp.") and b"\0" not in f.read(65536)


def rechnerfehler(ort, kvm):
    """What the computer itself lacks right now, "" when nothing: looked at, not read out of a protocol."""
    frei = shutil.disk_usage(ort).free >> 20
    if frei < 1024:
        return f"nur noch {frei} MiB frei"
    if kvm and not os.access("/dev/kvm", os.R_OK | os.W_OK):
        return "/dev/kvm ist nicht mehr zugänglich"
    return ""


def beurteilen(tor, rc, text, ci, muster, rechner=""):
    """(state, reason) from the code and the output of a gate."""
    grund = (rechner or umgebungsfehler(text, muster)) if rc != 0 else None
    if rc == 75 or grund:
        return UMGEBUNG, grund or "Code 75"
    if rc is None:
        return ROT, f"nach {tor.frist} s abgebrochen"
    if rc != 0:
        return ROT, f"Code {rc}"
    if not re.search(tor.urteil, text, re.M):
        return ROT, "ohne Urteil"
    ausgelassen = [z for z in re.findall(r"^skip\b.*$", text, re.M) if not (tor.darf and re.search(tor.darf, z))]
    if ausgelassen:
        return (ROT if ci else GRUEN), f"ausgelassen: {ausgelassen[0][5:].strip()[:120]}"
    return GRUEN, ""


def urteilszeile(tor, text):
    z = [m.group(0) for m in re.finditer(tor.urteil + ".*$", text, re.M)][-1]
    z = re.sub(r"^ok +", "", z.strip())
    zusatz = re.search(r"\(.*\)$", tor.name)
    return z + (f" {zusatz.group(0)}" if zusatz and zusatz.group(0) not in z else "")


def fehlendes(tor, vorhanden=shutil.which, root=None):
    """What of the computer the gate lacks, "" when nothing."""
    weg = [w for w in tor.werkzeug if not vorhanden(w)]
    if tor.root:
        darf = root if root is not None else (os.getuid() == 0 or subprocess.run(["sudo", "-n", "true"], capture_output=True).returncode == 0)
        weg += [] if darf else ["root oder sudo -n"]
    if tor.kvm and (os.environ.get("ULTAR_KVM") == "0" or not os.access("/dev/kvm", os.R_OK | os.W_OK)):
        weg.append("/dev/kvm")
    return ", ".join(weg)


class Laeufer:
    def __init__(self, befehl, bau, ort, neben, muster, ci):
        self.befehl, self.bau, self.ort, self.neben, self.muster, self.ci = befehl, bau, ort, neben, muster, ci
        self.prozesse, self.ergebnis, self.bauten, self.t0 = set(), {}, {}, time.time()
        self.nummern = itertools.count(1)
        self.ende = False
        self.kvm = os.access("/dev/kvm", os.R_OK | os.W_OK)
        shutil.rmtree(ort, ignore_errors=True)
        os.makedirs(ort)

    def starten(self, args, aus, umgebung, frist):
        """Runs a command in a process group of its own; its code, None when it had to be stopped."""
        if self.ende:
            return None
        with open(aus, "ab") as f:
            p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.STDOUT, env=umgebung, cwd=WURZEL, start_new_session=True)
        self.prozesse.add(p)
        if self.ende:   # the end came while it started: abbruch() did not see it yet
            self.beenden(p, 5)
        try:
            return p.wait(timeout=frist)
        except subprocess.TimeoutExpired:
            self.beenden(p)
            return None
        finally:
            self.prozesse.discard(p)

    @staticmethod
    def beenden(p, geduld=15):
        for zeichen, warten in ((signal.SIGTERM, geduld), (signal.SIGKILL, 30)):   # TERM: their traps clear up
            try:
                os.killpg(p.pid, zeichen)
                p.wait(timeout=warten)
                return
            except (ProcessLookupError, PermissionError):
                return
            except subprocess.TimeoutExpired:
                continue

    def abbruch(self, *_):
        self.ende = True
        for p in list(self.prozesse):
            self.beenden(p, 5)

    def bauen(self, stueck, vorher=()):
        if not all(v.result() for v in vorher):
            self.bauten[stueck] = {"name": stueck, "zustand": ROT, "sekunden": 0}
            return False
        t = time.time()
        aus = os.path.join(self.ort, f"vorbau-{stueck}.txt")
        rc = self.starten([*self.bau, stueck], aus, dict(os.environ), 3600)
        text = open(aus, encoding="utf-8", errors="replace").read()
        ok = rc == 0
        zustand = GRUEN if ok else (UMGEBUNG if rc == 75 or umgebungsfehler(text, self.muster) else ROT)
        self.bauten[stueck] = {"name": stueck, "zustand": zustand, "sekunden": round(time.time() - t)}
        zeile = next((z for z in reversed(text.splitlines()) if z.strip()), "")
        print(zeile if ok else f"FAIL  VORBAU {stueck}:\n{fehlerstellen(text)}\n{text[-6000:]}", flush=True)
        return ok

    def pruefen(self, tor):
        """Runs one gate, at most twice when only its surroundings failed."""
        ordner = os.path.join(self.ort, tor.ordner)
        logs, aus = os.path.join(ordner, "protokolle"), os.path.join(ordner, "ausgabe.txt")
        # short: a socket's path has at most 107 characters, and the runner's workspace takes 57 of them
        tmp = os.path.join(os.path.dirname(self.ort), f"t{next(self.nummern):02}")
        t = time.time()
        for versuch in (1, 2):
            os.makedirs(tmp, exist_ok=True)
            os.makedirs(logs, exist_ok=True)
            umgebung = {**os.environ, "TMPDIR": tmp, "ULTAR_TOR_LOGS": logs, "PATH": f"{HIER}/tor-shim:{os.environ['PATH']}"}
            if "kern" in tor.braucht:
                umgebung["IMG"] = os.path.join(ordner, "esp.img")
                subprocess.run(["cp", "--sparse=always", os.path.join(os.environ.get("VORBAU", "out/vorbau"), "kern/esp.img"), umgebung["IMG"]],
                               cwd=WURZEL, check=False)
            rc = self.starten([*self.befehl, tor.name], aus, umgebung, tor.frist)
            text = open(aus, encoding="utf-8", errors="replace").read()
            zustand, grund = beurteilen(tor, rc, text, self.ci, self.muster, rechnerfehler(self.ort, self.kvm))
            if self.ende:
                zustand, grund = ROT, "abgebrochen"
            self.aufheben(ordner, tmp, logs, zustand == GRUEN)
            if zustand != UMGEBUNG or versuch == 2 or self.ende:
                break
            print(f"info  {tor.name}: Umgebung ({grund}) - läuft noch einmal", flush=True)
            with open(aus, "a", encoding="utf-8") as f:
                f.write(f"\n===== zweiter Versuch, der erste scheiterte an der Umgebung: {grund}\n")
            time.sleep(float(os.environ.get("TORE_PAUSE", "60")))
        self.melden(tor, zustand, grund, round(time.time() - t), text, t)

    @staticmethod
    def aufheben(ordner, tmp, logs, gruen):
        """The text files of a red gate stay, everything else goes: images have gigabytes."""
        if not gruen:
            for basis, _, dateien in os.walk(tmp):
                for d in dateien:
                    pfad = os.path.join(basis, d)
                    if not os.path.islink(pfad) and protokoll(pfad, d):
                        ziel = os.path.join(logs, os.path.relpath(pfad, tmp))
                        os.makedirs(os.path.dirname(ziel), exist_ok=True)
                        shutil.copyfile(pfad, ziel)
        subprocess.run((["sudo", "-n"] if os.getuid() else []) + ["rm", "-rf", tmp], capture_output=True)
        shutil.rmtree(tmp, ignore_errors=True)
        if gruen:
            shutil.rmtree(logs, ignore_errors=True)
        if os.path.exists(os.path.join(ordner, "esp.img")):
            os.remove(os.path.join(ordner, "esp.img"))

    def melden(self, tor, zustand, grund, sekunden, text="", start=None):
        self.ergebnis[tor.name] = {"name": tor.name, "zustand": zustand, "grund": grund, "sekunden": sekunden,
                                   "beginn": round((start or time.time()) - self.t0), "allein": tor.allein, "lauf": tor.lauf}
        gruppe = bool(os.environ.get("GITHUB_ACTIONS"))
        zeilen = []
        if zustand == GRUEN:
            zeilen.append(f"ok    {urteilszeile(tor, text)} [{sekunden} s]" + (f" ({grund})" if grund else ""))
        elif zustand in (FEHLT, AUS):
            zeilen.append(f"{'FAIL' if self.zaehlt(zustand) else 'skip'}  {tor.name}: {grund}")
        else:
            wort = "UMGEBUNG, nicht der Code: " if zustand == UMGEBUNG else ""
            zeilen.append(f"FAIL  {tor.name}: {wort}{grund} [{sekunden} s]")
            if gruppe:
                zeilen.append(f"::error title={'Umgebung' if wort else 'Tor rot'}::{tor.name}: {wort}{grund}")
                zeilen.append(f"::group::{tor.name}: Ausgabe (vollständig im Artefakt unter tore/{tor.ordner}/)")
            # set in: the ok and FAIL lines inside a gate are none of this run (stabilitaet.py, nachweise.py read those)
            zeilen += ["    " + z for z in text.splitlines()[-400:]]
            zeilen += ["::endgroup::"] if gruppe else []
        print("\n".join(zeilen), flush=True)

    def zaehlt(self, zustand):
        """Whether a state makes the run red: a gate that did not run counts in the CI, one switched off in full depth."""
        return zustand in (ROT, UMGEBUNG) or zustand == FEHLT and self.ci or zustand == AUS and os.environ.get("KERN_TIEFE") == "voll"

    def laufen(self, tore):
        """Pieces and gates: a gate starts when its pieces are there and a place is free, the longest first; the gates
        that measure time come last, one after the other."""
        noetig = {b for t in tore for b in t.braucht}
        noetig |= {v for b in noetig for v in BAU_NACH.get(b, ())}
        stuecke = sorted(noetig, key=lambda b: (b != "kern", BAUZEIT.get(b, BAUZEIT_KERN) * -1, b))
        offen = sorted(tore, key=lambda t: (t.allein, -t.sek, t.name))
        with concurrent.futures.ThreadPoolExecutor(BAU_NEBEN) as bau, concurrent.futures.ThreadPoolExecutor(self.neben) as pool:
            bauten = {}
            for b in sorted(stuecke, key=lambda b: b in BAU_NACH):
                bauten[b] = bau.submit(self.bauen, b, [bauten[v] for v in BAU_NACH.get(b, ())])
            laufend = {}
            while (offen or laufend) and not self.ende:
                self.verwerfen(offen, bauten)
                bereit = [t for t in offen if all(bauten[b].done() for b in t.braucht)]
                ruhig = not laufend and all(b.done() for b in bauten.values())
                for t in bereit:
                    if len(laufend) >= self.neben or t.allein and not (ruhig and not laufend):
                        break
                    laufend[pool.submit(self.pruefen, t)] = t
                    offen.remove(t)
                    if t.allein:
                        break
                warten = list(laufend) + [b for b in bauten.values() if not b.done()]
                if warten:
                    concurrent.futures.wait(warten, timeout=5, return_when=concurrent.futures.FIRST_COMPLETED)
                for f in [f for f in laufend if f.done()]:
                    f.result()
                    del laufend[f]

    def verwerfen(self, offen, bauten):
        """Gates whose piece could not be built: they cannot run and are red."""
        for t in [t for t in offen if any(bauten[b].done() and not bauten[b].result() for b in t.braucht)]:
            schuld = next(b for b in t.braucht if bauten[b].done() and not bauten[b].result())
            zustand = self.bauten[schuld]["zustand"]
            self.melden(t, zustand if zustand == UMGEBUNG else ROT, f"Vorbau {schuld} gescheitert", 0)
            offen.remove(t)


def auswahl(tore, laeufer, lauf):
    """The gates that can run; the others are reported at once."""
    bleibt = []
    for t in tore:
        if lauf and t.lauf != lauf:
            continue
        if t.aus and os.environ.get(t.aus, "1") == "0":
            laeufer.melden(t, AUS, f"abgeschaltet ({t.aus}=0)", 0)
        elif fehlendes(t):
            laeufer.melden(t, FEHLT, f"es fehlt {fehlendes(t)}", 0)
        else:
            bleibt.append(t)
    return bleibt


def schluss(laeufer, tore, teil, teile, neben):
    e = list(laeufer.ergebnis.values())
    zahl = {z: sum(x["zustand"] == z for x in e) for z in (GRUEN, ROT, UMGEBUNG, FEHLT, AUS)}
    nicht = [t.name for t in tore if t.name not in laeufer.ergebnis]
    with open(os.path.join(laeufer.ort, "ergebnis.json"), "w", encoding="utf-8") as f:
        json.dump({"teil": teil, "teile": teile, "neben": neben, "rechner": os.uname().nodename, "dauer": round(time.time() - laeufer.t0),
                   "tiefe": os.environ.get("KERN_TIEFE", ""), "tore": e, "bauten": list(laeufer.bauten.values())}, f, ensure_ascii=False, indent=1)
    print(f"TORE: {zahl[GRUEN]} gelaufen und grün, {zahl[ROT]} rot, {zahl[UMGEBUNG]} an der Umgebung gescheitert, {zahl[FEHLT]} ohne Werkzeug "
          f"ausgelassen, {zahl[AUS]} abgeschaltet, {len(nicht)} nicht gelaufen; {round((time.time() - laeufer.t0) / 60, 1)} min mit {neben} nebeneinander, "
          f"nacheinander {round(sum(x['sekunden'] for x in e) / 60, 1)}", flush=True)
    for n in nicht:
        print(f"FAIL  {n}: nicht gelaufen (Abbruch)")
    return sum(laeufer.zaehlt(x["zustand"]) for x in e) + len(nicht)


def deckung(tore, dateien, lauf, uebernommen=0):
    """Every gate of the run stands in exactly one result, and it is green (or off, which full depth has refused already)."""
    gesehen, schlecht, fremd = {}, [], 0
    for d in dateien:
        e = json.load(open(d, encoding="utf-8"))
        for x in e["tore"]:
            gesehen.setdefault(x["name"], []).append(x["zustand"])
        print(f"info  Teil {e['teil']} auf {e['rechner']}: {e['dauer'] / 60:.1f} min, {len(e['tore'])} Tore")
        neue_sekunden(tore, e)
    soll = [t.name for t in tore if t.lauf == lauf]
    for n in soll:
        z = gesehen.get(n, [])
        if not z and uebernommen:
            fremd += 1
        elif len(z) != 1 or z[0] not in (GRUEN, AUS):
            schlecht.append(f"{n}: {', '.join(z) or 'in keinem Teil gelaufen'}")
    for s in schlecht:
        print(f"FAIL  {s}")
    aus = sum(gesehen.get(n) == [AUS] for n in soll)
    print(f"TORE-DECKUNG: {'FEHLER' if schlecht else 'ALLES OK'} ({len(soll)} Tore in {len(dateien)} Teilen, "
          f"{len(soll) - aus - fremd - len(schlecht)} gelaufen, {aus} abgeschaltet, {fremd} in {uebernommen} übernommenen Teilen)")
    return 1 if schlecht else 0


def neue_sekunden(tore, e):
    """Gates that take much longer or shorter than ci.sh says: the shares are laid out by those numbers."""
    sek = {t.name: t.sek for t in tore}
    for x in e["tore"]:
        alt = sek.get(x["name"])
        if alt and x["zustand"] == GRUEN and abs(x["sekunden"] - alt) > max(60, alt / 2):
            print(f"info  {x['name']}: {x['sekunden']} s, in ci.sh stehen {alt:.0f}")


def muster_lesen():
    """The words of a failed download, one list for the scripts and for this (tools/ci/umgebung.sh)."""
    text = open(os.path.join(WURZEL, "tools/ci/umgebung.sh"), encoding="utf-8").read()
    return re.search(r"^UMGEBUNG_WORTE='(.*)'$", text, re.M).group(1)


def platz_zahl():
    if os.environ.get("KERN_NEBEN"):
        return max(1, int(os.environ["KERN_NEBEN"]))
    if os.environ.get("ULTAR_KVM", "1") == "0" or not os.access("/dev/kvm", os.R_OK | os.W_OK):
        return 1    # pure emulation takes the processors itself
    n = len(os.sched_getaffinity(0))
    frei = int(re.search(r"^MemAvailable:\s+(\d+)", open("/proc/meminfo").read(), re.M).group(1)) >> 20
    # a machine of a gate has up to 4 GiB, some gates run two; the shares are laid out for three (verteilen). A gate waits
    # more than it computes: one alone took 0.4 to 0.85 processors on the average of 23 and 24 December 2026
    return max(1, min(5 if n >= 16 else 3 if n >= 10 else 2 if n >= 6 else 1, frei // 6))


def teil_von(tore, lauf, teile, teil):
    """The gates of one share. What is switched off costs no time: the shares are laid out without it (the fast lane
    leaves out the longest ones), and the first share reports it."""
    tore = [t for t in tore if t.lauf == lauf]
    aus = [t for t in tore if t.aus and os.environ.get(t.aus, "1") == "0"]
    return verteilen([t for t in tore if t not in aus], teile)[teil - 1] + (aus if teil == 1 else [])


def argument(argv, name, vorgabe=None):
    return argv[argv.index(name) + 1] if name in argv else vorgabe


def main(argv):
    if "--selbsttest" in argv:
        sys.path.insert(0, HIER)
        import tore_test
        return tore_test.main()
    tore = lesen(argv[0])
    teile, teil = int(argument(argv, "--teile", 5)), argument(argv, "--teil")
    neben, lauf = int(argument(argv, "--neben", platz_zahl())), argument(argv, "--lauf")
    if "--plan" in argv:
        plan([t for t in tore if t.lauf == (lauf or "kern")], teile, neben)
        return 0
    if "--deckung" in argv:
        n = int(argument(argv, "--uebernommen", 0))
        return deckung(tore, [a for a in argv[argv.index("--deckung") + 1:] if a.endswith(".json")], lauf or "kern", n)
    if "--nur" in argv:
        namen = argv[argv.index("--nur") + 1:]
        unbekannt = [n for n in namen if n not in {t.name for t in tore}]
        if unbekannt or not namen:
            print(f"FAIL  ci.sh: no gate {unbekannt or 'named'} (ci.sh --liste)")
            return 2
        tore = [t for t in tore if t.name in namen]
    elif teil:
        tore = teil_von(tore, lauf or "kern", teile, int(teil))
    laeufer = Laeufer(["bash", "tools/kern-test/ci.sh", "--befehl"], ["bash", "tools/kern-test/vorbau.sh"],
                      os.path.join(WURZEL, os.environ.get("TORE", "out/tore")), neben, muster_lesen(), bool(os.environ.get("CI")))
    signal.signal(signal.SIGTERM, laeufer.abbruch)
    signal.signal(signal.SIGINT, laeufer.abbruch)
    if lauf:
        tore = [t for t in tore if t.lauf == lauf]
    print(f"tore: {len(tore)} Tore, {neben} nebeneinander" + (f", Teil {teil} von {teile}" if teil else ""), flush=True)
    laeufer.laufen(auswahl(tore, laeufer, None))
    return 1 if schluss(laeufer, tore, teil, teile, neben) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
