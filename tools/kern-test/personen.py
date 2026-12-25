#!/usr/bin/env python3
"""Stromausfall mitten im Personenwechsel (OFFEN-PLAN 1.6), Auswertung für personen.sh.
   personen.py <vorher.img> <protokoll|-> <Verzeichnis> <launchtest> [Zustände]

   Aus dem Schreibprotokoll (QEMU blklogwrites, Format von dm-log-writes) entstehen die Zustände, die ein Stromausfall
   hinterlassen kann: alles bis zum letzten Flush steht auf der Platte, von jedem Sektor danach eine zufällige der
   möglichen Fassungen (fester Startwert SAAT). Je Zustand wird das Journal nachgeholt, wie es der Kern beim Einhängen tut
   (e2fsck, danach ohne Befund), der Ordner des Starters herausgelesen (debugfs) und `launchtest --nachsehen` darauf
   gestartet. „-“ statt eines Protokolls: nur das Abbild selbst. Ein Zustand mitten in einem Wechsel bleibt als
   mittendrin.img liegen, zum Starten."""
import collections, os, random, re, shutil, struct, subprocess, sys

vorher, protokoll, d, pruefer = sys.argv[1:5]
zahl = int(sys.argv[5]) if len(sys.argv) > 5 else 80
FLUSH, FUA, DISCARD, ANFANG = 1, 2, 4, 1 << 20  # die Partition beginnt bei 1 MiB (gptimg.py)
STARTER = 805  # Benutzer des Starters am Gerät (rootfs/etc/ultar/ids.toml)
rnd = random.Random(int(os.environ.get("SAAT", "1")))
teil, baum = os.path.join(d, "teil.img"), os.path.join(d, "baum")


def lauf(*befehl):
    return subprocess.run(befehl, capture_output=True, text=True, errors="replace")


def uebernehmen():
    """Als root gibt debugfs jedem Eintrag seinen Besitzer zurück. Der Starter nimmt nur Ordner, die ihm gehören: hier dem,
    der nachsieht. (Ohne root gehört ihm ohnehin alles.)"""
    if os.geteuid() == 0:
        for ordner, _, dateien in os.walk(baum):
            for name in [ordner, *(os.path.join(ordner, d) for d in dateien)]:
                if os.lstat(name).st_uid == STARTER:
                    os.lchown(name, 0, -1)


def nachsehen(bild):
    """(Phase des Vermerks, wessen Sachen danach vorn liegen oder None, was dagegen spricht)"""
    with open(bild, "rb") as q, open(teil, "wb") as z:
        q.seek(ANFANG)
        shutil.copyfileobj(q, z, 1 << 20)
    lauf("e2fsck", "-y", "-E", "journal_only", teil)
    r = lauf("e2fsck", "-fn", teil)
    if r.returncode & ~32:  # 32: die Partition ist größer oder kleiner als ihr Dateisystem gedacht
        return "?", None, "e2fsck: " + r.stdout.strip()[-300:]
    shutil.rmtree(baum, ignore_errors=True)
    os.mkdir(baum)
    lauf("debugfs", "-R", f"rdump /lt {baum}", teil)
    uebernehmen()
    vermerk = os.path.join(baum, "lt", "people", "state")
    text = open(vermerk).read() if os.path.exists(vermerk) else ""
    phase = (re.findall(r"^(front|out|in) ", text, re.M) or ["kein Vermerk"])[0]
    r = lauf(pruefer, "--nachsehen", os.path.join(baum, "lt"))
    gut = re.search(r"^PERSONEN: ALLES OK \((\d+)\)$", r.stdout, re.M)
    return phase, gut and gut[1], (r.stdout + r.stderr).strip()[-600:]


if protokoll == "-":
    phase, wer, wort = nachsehen(vorher)
    print(f"PERSONEN: {phase}, vorn {wer}" if wer else f"PERSONEN: {wort}")
    sys.exit(0 if wer else 1)

eintraege = []  # (flags, Sektor, Daten)
with open(protokoll, "rb") as f:
    magic, version, n, ss = struct.unpack("<QQQI", f.read(28))
    assert magic == 0x6A736677736872 and version == 1, "kein Schreibprotokoll"
    f.seek(ss)
    for _ in range(n):
        sektor, sektoren, flags, _ = struct.unpack("<QQQQ", f.read(ss)[:32])
        daten = b"" if flags & (DISCARD | 8) else f.read(sektoren * ss)
        eintraege.append((flags, sektor * ss // 512, daten))
print(f"Protokoll: {len(eintraege)} Einträge, {sum(1 for e in eintraege if e[0] & FLUSH)} Flushes")
stellen = sorted(rnd.sample(range(1, len(eintraege) + 1), min(zahl, len(eintraege))))
fest, zustand = os.path.join(d, "fest.img"), os.path.join(d, "zustand.img")
shutil.copyfile(vorher, fest)
offen, i, fehler = {}, 0, 0  # offen: Sektor -> mögliche Fassungen nach dem letzten Flush
phasen, vorn = collections.Counter(), collections.Counter()
with open(fest, "r+b", buffering=0) as f:
    def schreib(ziel, sektor, daten):
        ziel.seek(sektor * 512)
        ziel.write(daten)
    for stelle in stellen:
        for flags, sektor, daten in eintraege[i:stelle]:
            if flags & FLUSH:
                for s, fassungen in offen.items():
                    schreib(f, s, fassungen[-1])
                offen = {}
            for k in range(0, len(daten), 512):
                s = sektor + k // 512
                if flags & FUA:
                    offen.pop(s, None)
                    schreib(f, s, daten[k:k + 512])
                else:
                    offen.setdefault(s, []).append(daten[k:k + 512])
        i = stelle
        shutil.copyfile(fest, zustand)
        with open(zustand, "r+b", buffering=0) as z:
            for s, fassungen in offen.items():
                if w := rnd.randrange(len(fassungen) + 1):
                    schreib(z, s, fassungen[w - 1])
        phase, wer, wort = nachsehen(zustand)
        phasen[phase] += 1
        vorn[wer] += 1
        if wer is None:
            fehler += 1
            print(f"FEHLER    Abbruch vor Eintrag {stelle} ({phase}, {len(offen)} Sektoren offen): {wort}")
        elif phase in ("out", "in"):
            shutil.copyfile(zustand, os.path.join(d, "mittendrin.img"))
mitten = phasen["out"] + phasen["in"]
print(f"PERSONEN: {len(stellen)} Zustände, {mitten} mitten in einem Wechsel ({dict(phasen)}), danach vorn {dict(vorn)}, {fehler} Fehler")
sys.exit(1 if fehler or mitten < 5 else 0)
