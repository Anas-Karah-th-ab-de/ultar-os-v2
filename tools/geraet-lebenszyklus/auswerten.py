#!/usr/bin/env python3
"""Geräteprüfung „Lebenszyklus“, Teil 2: wertet die eben gelaufene Phase aus (unter Ubuntu, als root):

  auswerten.py PHASE           „ok“/„FAIL“ je Prüfung; nur ohne FAIL gibt vorbereiten.py die nächste Phase frei
  auswerten.py geraet          die Messungen am Gerät (vorbereiten.py geraet)
  auswerten.py sitzung         das Ende der Sitzung (vorbereiten.py sitzung)
  auswerten.py dauer           der Dauerlauf (vorbereiten.py dauer)
  auswerten.py bericht         alle Ergebnisse des Laufs

Liest die Zielplatte nur. Ergebnisse, Kernprotokoll (ultar/kernlog.txt) und Zustand liegen unter GL_ABLAGE
(/root/ultar-lebenszyklus). „abschluss“ entschlüsselt die Datenpartition in eine Lochdatei (Platz: was Ultar belegt)
und prüft sie mit e2fsck; der Schlüssel dazu wird nach „installieren“ aus dem Einschreibe-Satz abgeschrieben, bevor
der erste Start ihn löscht (nur mit der Labor-PIN möglich und nur für dieses Prüfsystem)."""
import json, os, re, struct, subprocess, sys, tempfile, zlib

import gemeinsam as g
import modell
from gemeinsam import Abbruch, protokoll

ERGEBNIS = []


def pruefe(name, ok, einzelheit=""):
    ERGEBNIS.append(bool(ok))
    protokoll(("ok    " if ok else "FAIL  ") + name + ("" if ok or not einzelheit else f"  [{einzelheit}]"))


def hole(z, phase):
    """(Ergebnisdatei vom Stick, Kernprotokoll der Startpartition) – leer, wenn nicht da."""
    out = []
    for name, quelle, stick in ((f"ergebnis-{phase}.txt", f"::/ultar-pruef/ergebnis-{phase}.txt", "ULTAR-PRUEF"),
                                (f"kernlog-{phase}.txt", "::/ultar/kernlog.txt",
                                 "ULTAR-INSTALL" if phase in ("installieren", "reparieren") else False)):
        ziel = os.path.join(g.ABLAGE, name)
        try:
            g.fat(z, "mcopy", "-n", "-o", quelle, ziel, stick=stick)
            with open(ziel, encoding="utf-8", errors="replace") as f:
                out.append(f.read().replace("\0", "").replace("\r", ""))
        except Abbruch:
            out.append("")
    return out


def fernbericht(z):
    """Was der Installer in ultar-fern.log neben die Spec geschrieben hat (dort steht auch, warum nichts lief)."""
    ziel = os.path.join(g.ABLAGE, "ultar-fern.log")
    try:
        g.fat(z, "mcopy", "-n", "-o", "::/ultar-fern.log", ziel, stick="ULTAR-INSTALL")
        with open(ziel, encoding="utf-8", errors="replace") as f:
            zeilen = [x.strip() for x in f if x.strip()]
    except Abbruch as e:
        zeilen = [str(e)]
    for x in zeilen or ["leer: der Installer hat die Spec nicht verarbeitet"]:
        protokoll(f"note  Installer: {x}")


def installiert(z, neu):
    ziel, _ = g.waechter(z)
    t = g.gpt(ziel)
    pruefe("alle sieben Partitionen je einmal", all(len(t.get(n, [])) == 1 for n in g.TEILE), str(sorted(t)))
    soll = z["fassung"] + (0 if neu else 1)
    ist = g.kernfassung(ziel, "ultar-kernel-a") if "ultar-kernel-a" in t else None
    pruefe(f"Kern in Slot a hat Fassung {soll}", ist == soll, str(ist))
    tab = g.slottabelle(ziel)
    pruefe("Slot-Tabelle im Werkszustand (a)", tab and tab["standard"] == "a" and tab["a"] == 3 and not tab["b"], str(tab))
    pruefe("Datenpartition verschlüsselt (LUKS2)", g.lies_teil(ziel, "ultar-data", 0, 6) == b"LUKS\xba\xbe")
    if not neu:
        kopf = g.lies_teil(ziel, "ultar-data", 0, 1 << 20)
        pruefe("Kopf der Datenpartition unverändert", zlib.crc32(kopf) == z.get("datenkopf"))
        return
    satz = g.lies_teil(ziel, "ULTAR-BOOTCTL", 160 << 10, 512)
    gut = satz[:8] == b"USEAL\0\0\x01" and zlib.crc32(satz[:97]) == struct.unpack_from("<I", satz, 97)[0]
    pruefe("Einschreibe-Satz für das TPM liegt bereit", gut)
    if gut:
        pfad = os.path.join(g.ABLAGE, "schluessel")
        with open(os.open(pfad, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600), "wb") as f:
            f.write(satz[33:97])
    z["datenkopf"] = zlib.crc32(g.lies_teil(ziel, "ultar-data", 0, 1 << 20))


def lief(z, text, slot, fassung):
    pruefe("Prüfauftrag lief zu Ende", re.search(r"^FERTIG", text, re.M), text[-300:])
    pruefe(f"Slot {slot}, geprüfter Start, Fassung {fassung}", f"SLOT {slot}\n" in text
           and re.search(rf"^VERITY .*geprueft.*\b{fassung}\b", text, re.M), text[:400])
    pruefe("Daten mit dem TPM-Schlüssel geöffnet", re.search(r"^DATEN open", text, re.M), text[:400])
    summe = re.search(r"^SUMME ([0-9a-f]{64} \d+)", text, re.M)
    if z.get("summe"):
        pruefe("Nutzdaten unverändert (SHA-256)", summe and summe.group(1) == z["summe"], str(summe and summe.group(1)))
    return summe


def code(text, wort):
    m = re.search(rf"^ENDE {wort} (-?\d+)", text, re.M)
    return m and m.group(1)


def bereiche(text):
    """„5, 7-9, …“ -> [(5, 5), (7, 9), …]"""
    return [(int(a), int(b or a)) for a, b in re.findall(r"(\d+)(?:-(\d+))?", text)]


def ohne(viele, weg):
    """Die Bereiche `viele` ohne die Blöcke der Bereiche `weg` (beide geordnet)."""
    aus, i = [], 0
    for a, b in viele:
        while i < len(weg) and weg[i][1] < a:
            i += 1
        k = i
        while a <= b and k < len(weg) and weg[k][0] <= b:
            if weg[k][0] > a:
                aus.append((a, weg[k][0] - 1))
            a = max(a, weg[k][1] + 1)
            k += 1
        if a <= b:
            aus.append((a, b))
    return aus


def ungenutzt(block, inode):
    """Kein Inhalt: keiner Datei zugeordnet (Sicherungen des Superblocks), nie benutzter Teil des Journals (8), Kopien der
    für ein Wachsen freigehaltenen Gruppentabelle (7) außerhalb der ersten Gruppe – die dort liest e2fsck."""
    return inode in ("<block not found>", "8") or inode == "7" and block >= 32768


def unlesbar_benutzt(klar):
    """Blöcke, deren Prüfsumme nicht stimmt (lebenslauf, <klar>.unlesbar) und die einer Datei gehören. Auf einer gebrauchten
    Platte sind alle nie geschriebenen Blöcke so; freie Blöcke, Bitmaps und Inode-Tabellen (die liest e2fsck, soweit sie
    gelten) und was `ungenutzt` nennt, zählen nicht."""
    with open(klar + ".unlesbar") as f:
        schlecht = bereiche(f.read())
    text = subprocess.run(["dumpe2fs", klar], capture_output=True, text=True).stdout
    weg = [b for zeile in re.findall(r"^  Free blocks: ([\d, -]*)$", text, re.M) for b in bereiche(zeile)]
    weg += [b for zeile in re.findall(r"^  (?:Block bitmap|Inode bitmap|Inode table) at (\d+(?:-\d+)?)", text, re.M)
            for b in bereiche(zeile)]
    rest = [str(n) for a, b in ohne(schlecht, sorted(weg)) for n in range(a, b + 1)]
    treffer = []
    for i in range(0, len(rest), 2000):
        aus = subprocess.run(["debugfs", "-R", "icheck " + " ".join(rest[i:i + 2000]), klar], capture_output=True, text=True).stdout
        treffer += [z for z in (zeile.split("\t") for zeile in aus.splitlines()[1:]) if not ungenutzt(int(z[0]), z[1])]
    return len(schlecht), treffer


def daten_pruefen(z):
    ziel, _ = g.waechter(z)
    (at, n, _), = g.gpt(ziel)["ultar-data"]
    werkzeug = os.path.join(z["paket"], "lebenslauf")
    with tempfile.TemporaryDirectory(dir=os.environ.get("GL_PLATZ", g.ABLAGE)) as d:
        klar = os.path.join(d, "daten.ext4")
        r = subprocess.run([werkzeug, "entschluesseln", ziel, str(at), str(n), os.path.join(g.ABLAGE, "schluessel"), klar],
                           capture_output=True, text=True)
        pruefe("Datenpartition entschlüsselt", r.returncode == 0, r.stderr[-300:])
        if r.returncode:
            return
        # erst das Journal, wie bei jedem Einhängen (7.35 a)
        subprocess.run(["e2fsck", "-y", "-E", "journal_only", klar], capture_output=True)
        n, treffer = unlesbar_benutzt(klar)
        pruefe("jede Blockprüfsumme benutzter Blöcke stimmt", not treffer, f"{treffer[:5]} von {n} Bereichen")
        f = subprocess.run(["e2fsck", "-fn", klar], capture_output=True, text=True)
        pruefe("e2fsck ohne Befund", f.returncode == 0, (f.stdout + f.stderr)[-400:])
        subprocess.run(["debugfs", "-R", f"rdump /lebenslauf {d}", klar], capture_output=True)
        baum = os.path.join(d, "lebenslauf")
        if not os.path.isdir(baum):
            return pruefe("Nutzdaten von außen lesbar", False)
        s = subprocess.run("find . -type f | LC_ALL=C sort | while read -r f; do sha256sum \"$f\"; done | sha256sum | "
                           "cut -c1-64; find . -type f | wc -l", shell=True, text=True, capture_output=True, cwd=baum)
        ist = " ".join(s.stdout.split())
        pruefe("Nutzdaten von außen gelesen unverändert", ist == z["summe"], f"{ist} / {z['summe']}")


def steigung(punkte):
    """Kleinste Quadrate: (x, y) -> Änderung von y je Einheit x."""
    mx, my = (sum(p[i] for p in punkte) / len(punkte) for i in (0, 1))
    unten = sum((x - mx) ** 2 for x, _ in punkte)
    return sum((x - mx) * (y - my) for x, y in punkte) / unten if unten else 0.0


def dauer_pruefen(z, text, kern):
    minuten = z["dauer_minuten"]
    stand = [[int(float(x)) for x in m.split()] for m in re.findall(r"^STAND ([\d. ]+)$", text, re.M)]
    soll = minuten if minuten < 120 else minuten // 10  # ein Stand je Schritt
    pruefe(f"{minuten} Minuten durchgelaufen ({len(stand)} Stände)", len(stand) >= 0.95 * soll and stand
           and stand[-1][0] - stand[0][0] >= 0.95 * minuten * 60 - 700, str(stand[-1:]))
    pruefe("Uhr nur vorwärts, ein einziger Start", all(a[0] < b[0] for a, b in zip(stand, stand[1:])))
    for zeile in re.findall(r"^FEHLER .*$", text, re.M):
        pruefe(f"dauerlast: {zeile[7:]}", False)
    pruefe("dauerlast ohne Fehler", code(text, "dauerlast") == "0" and "DAUERLAST: ALLES OK" in text, text[-500:])
    dienste = [set(x.split()) for x in re.findall(r"^DIENSTE (.*)$", text, re.M)]
    ruhig = dienste[len(dienste) // 10:]  # nach dem Anlauf
    bedarf = {n[:15] for x in re.findall(r"^BEI_BEDARF (.*)$", text, re.M) for n in x.split()}  # comm: 15 Zeichen
    # Name und Nummer; später dazugekommene zählen nicht
    weg = sorted(d for d in ruhig[0] - ruhig[-1] if d.split(":")[0] not in bedarf) if ruhig else ["keine"]
    pruefe("kein Dienst neu gestartet", ruhig and (ruhig[0] or g.TROCKEN) and not weg, " ".join(weg)[:300])
    pruefe("keine Geräte-DMA abgewiesen, keine Verbindung hängt", stand and stand[-1][4] == stand[0][4] and min(s[3] for s in stand[-6:]) == 0,
           str(stand[-1:]))
    if minuten >= 120:
        spaet = [(s[0] / 3600, s[1]) for s in stand if s[0] - stand[0][0] >= max(3600, minuten * 6)]
        k = steigung(spaet)
        pruefe(f"freier Speicher fällt nicht ({k:+.0f} kB je Stunde)", len(spaet) > 5 and k > -1024)
    pruefe("Kern ohne Halt", kern and not re.search(r"(?i)kernel panic|kernel stop|PANIK", kern), kern[-300:])
    summen = set(re.findall(r"^SUMME ([0-9a-f]{64} \d+)", text, re.M))
    pruefe("Nutzdaten in jeder Stunde gleich", summen == {z["summe"]}, str(summen))


def geraet_pruefen(text, kern):
    """Die Skripte liefen; ihre Fehler zählen, Werte außerhalb der Erwartung („??“) stehen im Protokoll."""
    pfad = os.path.join(g.ABLAGE, "ergebnis-geraet.txt")
    r = subprocess.run(["bash", os.path.join(g.HIER, "..", "kern-test", "geraet-ablesen.sh"), "--datei", pfad],
                       capture_output=True, text=True)
    for zeile in r.stdout.splitlines():
        if zeile[:4] in ("ok  ", "FAIL"):
            pruefe(zeile[6:], zeile.startswith("ok"))
    pruefe("Schutz des Kerns abgelesen", "GERAET-ABLESEN" in r.stdout, r.stderr[-300:])
    pruefe("Kernmessung zu Ende", "GERAET-KERN: FERTIG" in text)
    pruefe("Großes Paket: zu Ende", "geraet-paket: FERTIG" in text)
    for teil in ("DIENSTE", "PLATTE", "VERBUND"):
        pruefe(f"{teil.capitalize()}: zu Ende", f"GERAET-{teil}: " in text)
    for teil in ("lesen", "ipv6", "sperre"):
        pruefe(f"Netz: {teil} zu Ende", f"netz-geraet: FERTIG {teil}" in text)
    for zeile in re.findall(r"^(?:\?\?|--  |UNGEPRUEFT|OK  |   3\.|netz-geraet:|geraet-paket:).*$", text, re.M):
        protokoll(f"note  {zeile.strip()}")
    for zeile in re.findall(r"^FEHLER +.*$|^(?:netz-geraet|geraet-paket):.* FEHLER$", text, re.M):
        pruefe(zeile, False)
    for name, gut in (("avxtest", "AVXTEST: ALLES OK"), ("grossdatei", "GROSSDATEI: NAMEN OK")):
        if f"SKRIPT {name}" in text:
            pruefe(gut, gut in text)
    pruefe("Kern ohne Halt", kern and not re.search(r"(?i)kernel panic|kernel stop|PANIK", kern), kern[-300:])


def modell_pruefen(m, text):
    """Das Modellpaket vom Stick (5.14c): der Installer hat es gewählt, der Modelldienst ohne Frage eingebaut, Datei für Datei."""
    wahl = re.search(r"^WAHL (.*)$", text, re.M)
    pruefe(f"Installer wählte das Modell {m['kennung']} vom Stick",
           wahl and f'pack = "{m["kennung"]}" source = "stick"' in wahl.group(1), text[-400:])
    wie = re.search(r"^MODELL (\S+) (\d+)$", text, re.M)
    ist = sorted([n, int(b), s] for n, b, s in re.findall(r"^MODELLDATEI (\S+) (\d+) ([0-9a-f]{64})$", text, re.M))
    pruefe(f"Modell vom Stick eingebaut: {m['kennung']}, {modell.gigabyte(m)}, nach {wie and wie.group(2)} s, jede Datei wie im Paket",
           wie and wie.group(1) == "installed" and ist == sorted(m["dateien"]), f"{wie and wie.group(0)} {ist}")


def werte(name):
    z = g.lade()
    if z.get("vorbereitet") != name:
        raise Abbruch(f"vorbereitet ist {z.get('vorbereitet')!r}, nicht {name!r}")
    protokoll(f"PHASE {name}: auswerten; " + json.dumps(g.zustand(z)))
    ziel, _ = g.waechter(z)
    n, tab = z["fassung"], g.slottabelle(ziel)
    text, kern = hole(z, name)
    if name in ("installieren", "reparieren"):
        fernbericht(z)
        installiert(z, name == "installieren")
    elif name == "erststart":
        s = lief(z, text, "a", n)
        pruefe("Nutzdaten geschrieben", s)
        z["summe"] = s and s.group(1)
        pruefe("Einschreibe-Satz gelöscht", g.lies_teil(ziel, "ULTAR-BOOTCTL", 160 << 10, 512) == bytes(512))
        if z.get("modell"):
            modell_pruefen(z["modell"], text)
    elif name in ("update", "defekt"):
        lief(z, text, *(("a", n) if name == "update" else ("b", n + 1)))
        slot = "b" if name == "update" else "a"
        pruefe("Update angewandt, Probestart steht an", code(text, "apply") == "0" and tab and tab["probe"] == [slot, 3],
               f"{tab} {text[-300:]}")
    elif name == "probe":
        lief(z, text, "b", n + 1)
        pruefe("Probestart bestätigt", "BESTAETIGT bestaetigt" in text and tab and not tab["probe"] and tab["b"] == 3, str(tab))
    elif name.startswith("defekt-"):
        rest = 3 - int(name[-1])
        pruefe(f"Versuch verbraucht, {rest} übrig, Gerät kam von selbst zurück", tab and tab["probe"] == ["a", rest], str(tab))
        pruefe("das defekte System lief nicht", "FERTIG" not in text, text[:200])
    elif name == "rueckkehr":
        lief(z, text, "b", n + 1)
        pruefe("Rückkehr steht in der Geschichte", "returned to the previous version" in text, text[-400:])
        pruefe("ältere Fassung abgelehnt", code(text, "apply") not in (None, "0") and tab and not tab["probe"], text[-400:])
    elif name == "rettung":
        pruefe("Rettungsabbild gestartet, kein Slot", "rescue mode" in kern and "[boot] slot" not in kern, kern[:400])
    elif name == "abschluss":
        lief(z, text, "a", n + 1)
        pruefe("Konto noch da", "KONTO 1" in text)
        if z.get("modell"):
            modell_pruefen(z["modell"], text)
        daten_pruefen(z)
    elif name in g.WEITERE:
        lief(z, text, "a", n + 1 if "abschluss" in z["erledigt"] else n)
    if name == "dauer":
        dauer_pruefen(z, text, kern)
        daten_pruefen(z)
    elif name == "geraet":
        geraet_pruefen(text, kern)
    elif name == "sitzung":
        pruefe("Sitzung ordentlich beendet, Zugang wieder zu", "SITZUNG beendet" in text and text.count("ENDE fern 0") == 2, text[-300:])
        pruefe("Kern ohne Halt", kern and not re.search(r"(?i)kernel panic|kernel stop|PANIK", kern), kern[-300:])
    if name in ("update", "probe", "dauer", "geraet", "sitzung"):  # der Start davor endete ordentlich
        pruefe("kein Treiber hält den vorigen Start für abgebrochen", "did not finish" not in kern,
               " / ".join(re.findall(r"^.*did not finish.*$", kern, re.M))[:300])
    tpm = g.tpm_lesen()
    pruefe("TPM zählt keinen Fehlversuch dazu", tpm["sperrzaehler"] in (None, 0), str(tpm))
    g.eintrag_loeschen()
    gut = all(ERGEBNIS)
    if gut:
        z["erledigt"] += [name] if name in g.PHASEN else []
    z["vorbereitet"] = None if gut else name
    g.sichere(z)
    fertig = gut and z["erledigt"] == g.PHASEN
    protokoll(f"PHASE {name}: " + (f"ok ({len(ERGEBNIS)} Prüfungen)" if gut else f"FEHLER ({ERGEBNIS.count(False)} von {len(ERGEBNIS)})"))
    if fertig:
        protokoll("GERAET-LEBENSZYKLUS: ALLES OK")
    if gut and name == "dauer":
        protokoll(f"GERAET-DAUERLAUF: ALLES OK ({z['dauer_minuten']} min)")
    return 0 if gut else 1


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["bericht"]:
            with open(os.path.join(g.ABLAGE, "protokoll.txt")) as f:
                sys.stdout.writelines(x for x in f if re.search(r"Z (ok|FAIL|PHASE|LAUF|ZIEL|GERAET|ABBRUCH)", x))
            sys.exit(0)
        if len(sys.argv) != 2 or sys.argv[1] not in g.PHASEN + g.WEITERE:
            print(__doc__)
            sys.exit(2)
        sys.exit(werte(sys.argv[1]))
    except (Abbruch, OSError, KeyError, ValueError) as e:
        protokoll(f"ABBRUCH: {e}")
        sys.exit(1)
