#!/usr/bin/env python3
"""Ein Linux-Bereich, dem der Strom ausfällt (auspacken.sh, OFFEN-PLAN 3.34): was in jedem Zustand der Platte steht.
   auspacken.py <vorher.img> <protokoll> <Verzeichnis> <Dateien> [Zustände]

   `componenttest --do replace` baut den alten Bereich ein (Marke MARK-OLD), packt den neuen daneben aus und gibt ihm
   den Namen (MARK-NEW), dann leert es den alten. Abgebrochen wird irgendwo beim ersten Einbau und beim Auspacken, vor
   jedem der letzten Einträge vor MARK-NEW (alles auf die Platte, beide Umbenennungen, noch einmal) und danach.
   In jedem Zustand hat e2fsck nach dem Nachholen des Journals keinen Befund, und jede Datei des Bereichs, der den Namen
   hat, ist die der alten oder die der neuen Fassung, alle derselben; ab MARK-NEW der neuen. Hat keiner den Namen
   (zwischen den Umbenennungen), ist unter linux.old der alte ganz da.
   Umgebung: SAAT=1. Im Verzeichnis bleiben Platten für den nächsten Start liegen: mitten.img (halb ausgepackt),
   zwischen.img (keiner hat den Namen; nur, wenn ein Abbruch das traf) und danach.img (der neue, der alte daneben)."""
import collections
import os
import random
import shutil
import subprocess
import sys
from schreibprotokoll import Protokoll

VORHER, LOG, D = sys.argv[1:4]
DATEIEN = int(sys.argv[4])
ZAHL = int(sys.argv[5]) if len(sys.argv) > 5 else 60
ALT, NEU, VIELE = "26.04.1", "26.04.3", "usr/share/many"
MIB = 1 << 20


# ---- die Dateien eines Bereichs, nach derselben Regel wie examples/componenttest/area.rs ----

def pfad(i):
    return f"{VIELE}/large/file{i:05}" if i % 2 == 0 else f"{VIELE}/d{i // 100:03}/file{i:05}"


def inhalt(fassung, i):
    n = 5 << 19 if i % 400 == 7 else i * 7919 % 12289
    zeile = f"{fassung} {i:05}\n".encode()
    return (zeile * (n // len(zeile) + 1))[:n]


def lies(datei):
    try:
        with open(datei, "rb") as f:
            return f.read()
    except OSError:
        return None


def fehlt(bereich, fassung):
    """Was am Bereich nicht zur Fassung gehört; leer: er ist ganz da."""
    if f"version={fassung}\n".encode() not in (lies(f"{bereich}/etc/ultar-runtime") or b""):
        return "etc/ultar-runtime"
    if lies(f"{bereich}/usr/bin/hello") != b"#!/bin/sh\necho hello\n" or lies(f"{bereich}/var/lib/dpkg/status") != b"":
        return "usr/bin/hello oder var/lib/dpkg/status"
    for i in range(DATEIEN):
        if lies(f"{bereich}/{pfad(i)}") != inhalt(fassung, i):
            return pfad(i)
        if i % 25 == 0 and not (os.path.islink(z := f"{bereich}/{VIELE}/link{i:05}") and os.readlink(z) == "/" + pfad(i)):
            return f"{VIELE}/link{i:05}"
    da = sum(len(d) for _, _, d in os.walk(f"{bereich}/{VIELE}"))
    return "" if da == DATEIEN + (DATEIEN + 24) // 25 else f"{da} Dateien in {VIELE}"


# ---- ein Zustand ----

def lesbar(platte, teil):
    """Das Dateisystem der Platte, sein Journal nachgeholt; ein Befund von e2fsck oder leer."""
    with open(platte, "rb") as z, open(teil, "wb") as t:
        z.seek(MIB)
        shutil.copyfileobj(z, t, MIB)
    os.truncate(teil, TEIL)
    j = subprocess.run(["e2fsck", "-y", "-E", "journal_only", teil], capture_output=True, text=True, errors="replace")
    r = subprocess.run(["e2fsck", "-fn", teil], capture_output=True, text=True, errors="replace")
    return "" if j.returncode <= 1 and r.returncode == 0 else (j.stdout + r.stdout).strip()[-300:]


def bild(teil, baum):
    """Welcher Bereich den Namen hat: leer (keiner), ALT, NEU, `ohne Namen`, oder ein Fehler, der mit `!` anfängt."""
    shutil.rmtree(baum, ignore_errors=True)
    os.mkdir(baum)
    subprocess.run(["debugfs", "-R", f"rdump /componenttest/root {baum}", teil], capture_output=True)
    linux, alt = f"{baum}/root/linux", f"{baum}/root/linux.old"
    if not os.path.exists(linux):
        return "" if not os.path.exists(alt) else "ohne Namen" if not (f := fehlt(alt, ALT)) else f"! linux.old: {f}"
    wie = {fassung: fehlt(linux, fassung) for fassung in (ALT, NEU)}
    return next((fassung for fassung, f in wie.items() if not f), f"! linux: {wie}")


protokoll = Protokoll(VORHER, LOG)
ende = len(protokoll.eintraege)
marke = {}
for name in ("OLD", "NEW", "END"):
    text = f"MARK-{name}\nMARK-{name}\n".encode()
    marke[name] = next((k for k, e in enumerate(protokoll.eintraege) if text in e[2]), None)
    if marke[name] is None:
        sys.exit(f"FAIL  AUSPACKEN: MARK-{name} steht nicht im Protokoll")
alt, neu = marke["OLD"], marke["NEW"]
print(f"{protokoll}; beim Auspacken und Tauschen {protokoll.flushes(alt, neu)} für {DATEIEN} Dateien")
TEIL = os.path.getsize(VORHER) // MIB * MIB - 2 * MIB  # (ohne die Tabelle am Anfang und am Ende)
rnd = random.Random(int(os.environ.get("SAAT", "1")))
stellen = {neu - k for k in range(30)}
for von, bis, n in ((1, alt, ZAHL // 6), (alt + 1, neu - 30, ZAHL // 2), (neu + 1, ende, ZAHL // 6)):
    stellen |= set(rnd.sample(range(von, bis + 1), min(n, bis - von)))

fehler, arten = 0, collections.Counter()
zustand, teil = f"{D}/zustand.img", f"{D}/teil.img"
for stelle, offen in protokoll.zustaende(sorted(stellen), f"{D}/fest.img", zustand, rnd):
    wo = f"Abbruch vor Eintrag {stelle} von {ende} ({offen} Sektoren offen)"
    befund = lesbar(zustand, teil)
    ist = f"! e2fsck: {befund}" if befund else bild(teil, f"{D}/baum")
    darf = ("", ALT) if stelle <= alt else (ALT, NEU, "ohne Namen") if stelle <= neu else (NEU,)
    if ist not in darf:
        fehler += 1
        print(f"FAIL  {wo}: {ist or 'kein Bereich'}")
        continue
    phase = "beim ersten Einbau" if stelle <= alt else "beim Ersetzen" if stelle <= neu else "danach"
    arten[f"{phase}: {'keiner' if not ist else ist}"] += 1
    halb = os.path.exists(f"{D}/baum/root/linux.new")
    name = "mitten" if ist == ALT and halb else "zwischen" if ist == "ohne Namen" else "danach" if ist == NEU else ""
    if name and (name != "danach" or os.path.exists(f"{D}/baum/root/linux.old")):
        shutil.copyfile(zustand, f"{D}/{name}.img")
for art, n in sorted(arten.items()):
    print(f"  {n:3} x {art}")
if protokoll.flushes(alt, neu) > DATEIEN // 4:
    fehler += 1
    print("FAIL  das Auspacken wartet bei jeder Datei auf die Platte")
print(f"AUSPACKEN: {len(stellen)} Zustände, {fehler} Fehler")
sys.exit(1 if fehler else 0)
