#!/usr/bin/env python3
"""Zustände einer Platte nach einem Stromausfall herstellen (schreibprotokoll.py, fester Startwert) und prüfen.
   stromausfall.py <vorher.img> <protokoll> <Verzeichnis> <ultar-luks> <Kennwort> <Segmentanfang> <nutzbare Bytes> [Zustände]

   Geprüft wird, dass alles lesbar ist, was zu etwas gehört (jede Marke passt: `ultar-luks decrypt --weiter`; unlesbar
   dürfen nur Blöcke sein, mit denen noch nichts rechnete: freie einer Datei, die beim Abbruch noch niemand
   eingetragen hatte, und das Ende des Journals; `put_new` und `commit_now` in ext4/journal.rs), und dass e2fsck nach
   dem Nachholen des Journals keinen einzigen Befund hat.
   Umgebung: SAAT=1, BEHALTEN=<Datei> (ein Zustand bleibt dort liegen, zum Starten: einer mit halb
   geschriebenem Superblock, sonst der letzte mit unlesbarem Journalende, sonst der letzte)."""
import os, random, re, shutil, subprocess, sys
from schreibprotokoll import Protokoll

vorher, log, d, luks, kennwort, anfang, nutzbar = sys.argv[1:8]
anfang, nutzbar = int(anfang), int(nutzbar)
zahl = int(sys.argv[8]) if len(sys.argv) > 8 else 60
rnd = random.Random(int(os.environ.get("SAAT", "1")))
protokoll = Protokoll(vorher, log)
print(protokoll)

fest = os.path.join(d, "fest.img")      # alles bis zum letzten Flush
zustand = os.path.join(d, "zustand.img")
teil = os.path.join(d, "teil.img")
klar = os.path.join(d, "klar.img")
# die Abbrüche: gleichmäßig über das Protokoll, dazu die dichtesten Stellen (viele Schreibbefehle seit dem letzten Flush)
eintraege = len(protokoll.eintraege)
stellen = sorted(set(rnd.sample(range(1, eintraege + 1), min(zahl, eintraege))))
unlesbar = unsauber = kaputt = zerrissen = nachgeholt = frei_unlesbar = journal_unlesbar = 0
arten = {}


def freie(bild):
    """Blockgröße und freie Blöcke des ext4 im Abbild"""
    t = subprocess.run(["dumpe2fs", bild], capture_output=True, text=True, errors="replace").stdout
    frei = set()
    # die Bereiche je Gruppe stehen eingerückt („  Free blocks: 123-456, 789“), die Zahl im Kopf nicht
    for z in re.findall(r"^ +Free blocks: *([0-9][0-9, -]*)$", t, re.M):
        for b in z.replace(" ", "").split(","):
            a, _, e = b.partition("-")
            frei.update(range(int(a), int(e or a) + 1))
    return int(re.search(r"^Block size: +(\d+)$", t, re.M).group(1)), frei


def journal(bild):
    """Die Blöcke des Journals im Abbild"""
    t = subprocess.run(["debugfs", "-R", "blocks <8>", bild], capture_output=True, text=True, errors="replace").stdout
    return {int(b) for b in t.split()}


for stelle, offen in protokoll.zustaende(stellen, fest, zustand, rnd):
    with open(zustand, "rb") as z, open(teil, "wb") as t:
        z.seek(anfang)
        shutil.copyfileobj(z, t, 1 << 20)
    r = subprocess.run([luks, "decrypt", teil, klar, str(nutzbar), "--weiter"], input=kennwort.encode() + b"\n",
                       capture_output=True)
    wo = f"Abbruch vor Eintrag {stelle} ({offen} Sektoren offen)"
    if r.returncode:
        unlesbar += 1
        if unlesbar <= 5:
            print(f"UNLESBAR  {wo}: {(r.stderr + r.stdout).decode(errors='replace').strip()[-160:]}")
        continue
    # das Journal nachholen, wie es der Kern (und Linux) beim Einhängen tut; danach muss alles stimmen
    j = subprocess.run(["e2fsck", "-y", "-E", "journal_only", klar], capture_output=True, text=True, errors="replace")
    nachgeholt += "recovering journal" in j.stdout + j.stderr
    schlecht = [range(int(a), int(e) + 1) for a, e in re.findall(rb"^unlesbar (\d+)-(\d+)$", r.stdout, re.M)]
    if schlecht:
        groesse_b, frei = freie(klar)
        bloecke = {s * 512 // groesse_b for lauf in schlecht for s in lauf}
        am_ende = bloecke & journal(klar)
        bloecke -= frei | am_ende
        frei_unlesbar += not bloecke
        if am_ende:
            journal_unlesbar += 1
            shutil.copyfile(zustand, os.path.join(d, "journalende.img"))
        if bloecke:
            unlesbar += 1
            print(f"UNLESBAR  {wo}: Blöcke in Gebrauch: {sorted(bloecke)[:12]}")
    r = subprocess.run(["e2fsck", "-fn", klar], capture_output=True, text=True, errors="replace")
    if r.returncode or j.returncode > 1:
        unsauber += 1
        alles = r.stdout + r.stderr
        if re.search(r"superblock\s+is corrupt|Superblock checksum|superblock checksum|backup blocks", alles):
            # der Superblock (1024 Byte) endete zwischen seinen zwei Sektoren (Kerne bis 23.12.2026): der Kern öffnet
            # ihn trotzdem, Linux braucht einmal die Sicherung in Gruppe 1
            zerrissen += 1
            shutil.copyfile(zustand, os.path.join(d, "zerrissen.img"))
            subprocess.run(["e2fsck", "-fy", "-b", "8193", "-B", "1024", klar], capture_output=True)
            r = subprocess.run(["e2fsck", "-fn", klar], capture_output=True, text=True, errors="replace")
        # „+“ in den Bitmap-Unterschieden: benutzt, aber als frei vermerkt (könnte zweimal vergeben werden)
        if re.search(r"bitmap differences:.*\+", r.stdout):
            arten["GEFÄHRLICH: benutzt, aber frei vermerkt"] = arten.get("GEFÄHRLICH: benutzt, aber frei vermerkt", 0) + 1
            print(f"  {wo}: " + " / ".join(z for z in r.stdout.splitlines() if "bitmap" in z)[:300])
        for z in {re.sub(r"[0-9]+", "N", z.split("  ")[0].split(":")[0]) for z in r.stdout.splitlines()
                  if re.search(r"Fix|Clear|Connect|bitmap diff|count wrong", z)}:
            arten[z.strip()[:90]] = arten.get(z.strip()[:90], 0) + 1
        # wie schlimm: Reste (belegte Blöcke ohne Besitzer) räumt e2fsck auf, im zweiten Durchgang auch, was der erste erst sichtbar machte
        for _ in range(2):
            subprocess.run(["e2fsck", "-fy", klar], capture_output=True)
        r = subprocess.run(["e2fsck", "-fn", klar], capture_output=True, text=True, errors="replace")
        if r.returncode:
            kaputt += 1
            print(f"KAPUTT    {wo}: e2fsck -y stellt das Dateisystem nicht her: {r.stdout.strip()[-300:]}")
if os.environ.get("BEHALTEN"):
    da = [os.path.join(d, z) for z in ("zerrissen.img", "journalende.img") if os.path.exists(os.path.join(d, z))]
    shutil.copyfile(da[0] if da else zustand, os.environ["BEHALTEN"])
for z, k in sorted(arten.items(), key=lambda x: -x[1]):
    print(f"  e2fsck {k:3}x {z}")
print(f"STROMAUSFALL: {len(stellen)} Zustände, {unlesbar} mit unlesbarem Sektor, {unsauber} mit e2fsck-Befund, "
      f"{zerrissen} davon Superblock halb geschrieben, {kaputt} nicht herstellbar; {nachgeholt} mit offenem Journal, "
      f"{frei_unlesbar} mit unlesbaren Sektoren, auf die nichts zeigt ({journal_unlesbar} davon am Ende des Journals)")
sys.exit(1 if unlesbar or unsauber or kaputt else 0)
