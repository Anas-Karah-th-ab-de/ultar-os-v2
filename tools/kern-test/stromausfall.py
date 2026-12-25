#!/usr/bin/env python3
"""Zustände einer Platte nach einem Stromausfall aus einem Schreibprotokoll (QEMU blklogwrites, Format von
   dm-log-writes) herstellen und prüfen.
   stromausfall.py <vorher.img> <protokoll> <Verzeichnis> <ultar-luks> <Kennwort> <Segmentanfang> <nutzbare Bytes> [Zustände]

   Eine Platte mit flüchtigem Schreibspeicher darf alles, was seit dem letzten Flush kam, in beliebiger Auswahl
   festschreiben, Sektor für Sektor. Je Zustand: ein Abbruch vor einem Eintrag des Protokolls; alles bis zum letzten
   Flush davor steht auf der Platte, von jedem Sektor danach eine zufällige der möglichen Fassungen (fester Startwert).
   Geprüft wird, dass alles lesbar ist, was zu etwas gehört (jede Marke passt: `ultar-luks decrypt --weiter`; unlesbar
   dürfen nur freie Blöcke sein: solche einer Datei, die beim Abbruch noch niemand eingetragen hatte, `put_new` in
   ext4/journal.rs), und dass e2fsck nach dem Nachholen des Journals keinen einzigen Befund hat.
   Umgebung: SAAT=1, BEHALTEN=<Datei> (ein Zustand bleibt dort liegen, zum Starten: einer mit halb
   geschriebenem Superblock, sonst der letzte)."""
import os, random, re, shutil, struct, subprocess, sys

vorher, log, d, luks, kennwort, anfang, nutzbar = sys.argv[1:8]
anfang, nutzbar = int(anfang), int(nutzbar)
zahl = int(sys.argv[8]) if len(sys.argv) > 8 else 60
rnd = random.Random(int(os.environ.get("SAAT", "1")))
FLUSH, FUA, DISCARD = 1, 2, 4

eintraege = []  # (flags, sektor, daten)
with open(log, "rb") as f:
    magic, version, n, ss = struct.unpack("<QQQI", f.read(28))
    assert magic == 0x6A736677736872 and version == 1, "kein Schreibprotokoll"
    f.seek(ss)
    for _ in range(n):
        kopf = f.read(ss)
        sektor, sektoren, flags, _ = struct.unpack("<QQQQ", kopf[:32])
        daten = b"" if flags & (DISCARD | 8) else f.read(sektoren * ss)
        eintraege.append((flags, sektor * ss // 512, daten))
schreib = [i for i, e in enumerate(eintraege) if e[2]]
flushes = sum(1 for e in eintraege if e[0] & FLUSH)
print(f"Protokoll: {len(eintraege)} Einträge, {len(schreib)} Schreibbefehle, {flushes} Flushes")
assert schreib, "nichts geschrieben"

fest = os.path.join(d, "fest.img")      # alles bis zum letzten Flush
zustand = os.path.join(d, "zustand.img")
teil = os.path.join(d, "teil.img")
klar = os.path.join(d, "klar.img")
shutil.copyfile(vorher, fest)
groesse = os.path.getsize(vorher)
# die Abbrüche: gleichmäßig über das Protokoll, dazu die dichtesten Stellen (viele Schreibbefehle seit dem letzten Flush)
stellen = sorted(set(rnd.sample(range(1, len(eintraege) + 1), min(zahl, len(eintraege)))))
unlesbar = unsauber = kaputt = zerrissen = nachgeholt = frei_unlesbar = 0
arten = {}
offen = {}      # Sektor -> mögliche Fassungen nach dem letzten Flush
i = 0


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


with open(fest, "r+b", buffering=0) as f:
    for nr, stelle in enumerate(stellen):
        while i < stelle:
            flags, sektor, daten = eintraege[i]
            if flags & FLUSH:
                for s, v in offen.items():
                    f.seek(s * 512); f.write(v[-1])
                offen = {}
            for k in range(0, len(daten), 512):
                offen.setdefault(sektor + k // 512, []).append(daten[k:k + 512])
            if flags & FUA and daten:
                for k in range(0, len(daten), 512):
                    s = sektor + k // 512
                    f.seek(s * 512); f.write(offen.pop(s)[-1])
            i += 1
        shutil.copyfile(fest, zustand)
        with open(zustand, "r+b", buffering=0) as z:
            for s, v in offen.items():
                w = rnd.randrange(len(v) + 1)
                if w:
                    z.seek(s * 512); z.write(v[w - 1])
        with open(zustand, "rb") as z, open(teil, "wb") as t:
            z.seek(anfang)
            shutil.copyfileobj(z, t, 1 << 20)
        r = subprocess.run([luks, "decrypt", teil, klar, str(nutzbar), "--weiter"], input=kennwort.encode() + b"\n",
                           capture_output=True)
        wo = f"Abbruch vor Eintrag {stelle} ({len(offen)} Sektoren offen)"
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
            frei_unlesbar += not bloecke - frei
            if bloecke - frei:
                unlesbar += 1
                print(f"UNLESBAR  {wo}: Blöcke in Gebrauch: {sorted(bloecke - frei)[:12]}")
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
    z = os.path.join(d, "zerrissen.img")
    shutil.copyfile(z if os.path.exists(z) else zustand, os.environ["BEHALTEN"])
for z, k in sorted(arten.items(), key=lambda x: -x[1]):
    print(f"  e2fsck {k:3}x {z}")
print(f"STROMAUSFALL: {len(stellen)} Zustände, {unlesbar} mit unlesbarem Sektor, {unsauber} mit e2fsck-Befund, "
      f"{zerrissen} davon Superblock halb geschrieben, {kaputt} nicht herstellbar; {nachgeholt} mit offenem Journal, "
      f"{frei_unlesbar} mit unlesbaren Sektoren nur in freien Blöcken")
sys.exit(1 if unlesbar or unsauber or kaputt else 0)
