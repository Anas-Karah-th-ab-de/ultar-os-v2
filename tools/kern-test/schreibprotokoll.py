"""Was ein Stromausfall auf einer Platte hinterlässt: Zustände aus einem Schreibprotokoll (QEMU blklogwrites, Format von
dm-log-writes). Für stromausfall.py und auspacken.py.

Eine Platte mit flüchtigem Schreibspeicher darf alles, was seit dem letzten Flush kam, in beliebiger Auswahl
festschreiben, Sektor für Sektor. Je Zustand: ein Abbruch vor einem Eintrag des Protokolls; alles bis zum letzten
Flush davor steht auf der Platte, von jedem Sektor danach eine zufällige der möglichen Fassungen."""
import shutil
import struct

FLUSH, FUA, DISCARD = 1, 2, 4


class Protokoll:
    """Das Schreibprotokoll einer Platte, die vorher `vorher` war."""

    def __init__(self, vorher, log):
        self.vorher, self.eintraege = vorher, []  # (flags, sektor, daten)
        with open(log, "rb") as f:
            magic, version, n, ss = struct.unpack("<QQQI", f.read(28))
            assert magic == 0x6A736677736872 and version == 1, "kein Schreibprotokoll"
            f.seek(ss)
            for _ in range(n):
                kopf = f.read(ss)
                sektor, sektoren, flags, _ = struct.unpack("<QQQQ", kopf[:32])
                daten = b"" if flags & (DISCARD | 8) else f.read(sektoren * ss)
                self.eintraege.append((flags, sektor * ss // 512, daten))
        self.schreibbefehle = sum(1 for e in self.eintraege if e[2])
        assert self.schreibbefehle, "nichts geschrieben"

    def flushes(self, von=0, bis=None):
        """Die Flushes unter den Einträgen von `von` bis vor `bis`."""
        return sum(1 for e in self.eintraege[von:bis] if e[0] & FLUSH)

    def __str__(self):
        return f"Protokoll: {len(self.eintraege)} Einträge, {self.schreibbefehle} Schreibbefehle, {self.flushes()} Flushes"

    def zustaende(self, stellen, fest, zustand, rnd):
        """Für jede der (aufsteigenden) `stellen` der Zustand nach einem Abbruch vor diesem Eintrag in der Datei `zustand`;
        liefert die Stelle und die Zahl der Sektoren, deren Fassung offen war. `fest`: eine Datei zum Arbeiten."""
        shutil.copyfile(self.vorher, fest)
        offen, i = {}, 0  # Sektor -> mögliche Fassungen nach dem letzten Flush
        with open(fest, "r+b", buffering=0) as f:
            for stelle in stellen:
                while i < stelle:
                    flags, sektor, daten = self.eintraege[i]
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
                yield stelle, len(offen)
