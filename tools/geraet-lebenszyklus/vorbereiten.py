#!/usr/bin/env python3
"""Geräteprüfung „Lebenszyklus“, Teil 1: bereitet EINE Phase vor (auf dem Prüfgerät unter Ubuntu, als root).

  vorbereiten.py pruefen --ziel SERIE --ubuntu SERIE --stick SERIE --paket ORDNER --untergrenze N
        legt den Lauf an; liest nur. --untergrenze: die Untergrenze des Laders auf diesem Gerät (docs/STAND.md; sie steht
        in einer Firmware-Variablen, die Linux nicht lesen kann) – das Paket muss mindestens diese Fassung haben.
  vorbereiten.py PHASE [--neustart]
        Phasen in dieser Reihenfolge, nach jeder auswerten.py PHASE:
          installieren  Paket N auf den Stick, Zielplatte GANZ neu (alles darauf ist weg), startet vom Stick
                        --modell PFAD: dazu ein Modell für den Helfer (Paket oder .gguf, modell.py). Der Installer
                        wählt es ohne Hand, „erststart“ baut es ein und prüft jede Datei
          erststart  update  probe  defekt  defekt-1  defekt-2  defekt-3  rueckkehr
          rettung       ein Byte in jedem der zwei Kerne geändert
          reparieren    Paket N+1 auf den Stick, System neu, Daten bleiben
          abschluss
        nach „erststart“ oder am Ende, auf Verlangen und beliebig oft:
          dauer --stunden H   Dauerlauf unter Last (dauerlast, höchstens 78 h), alle 10 min ein Stand auf dem Stick
         geraet              Messungen am Gerät (GERAETESKRIPTE): Kern, Schutz, Dienste, Paket, Netz, Modell, Platte; rund 18 min
         sitzung --stunden H --schluessel DATEI.pub
                             Entwicklerzugang (SSH, Port 2222) mit genau diesem Schlüssel, Fernsteuerung und Aufträge als
                             root über den Ordner auftrag im Heim der Sitzung (höchstens 6 h); danach ist alles wieder zu
                 --schalter NAME=WÖRTER   nur für diesen Start: treiberprozess="ton wlan", intel-display-mehr="grafik".
                             Von hier aus, denn Ultar selbst legt auf seiner Startpartition keine neue Datei an.
        Ohne --neustart wird nur vorbereitet (BootNext gesetzt), dann selbst neu starten.
  vorbereiten.py wiederherstellen
        nur nach einem abgebrochenen Lauf von „installieren“ (Partitionstabelle der Zielplatte genullt, sonst nichts):
        schreibt eine Tabelle mit ULTAR-EFI und ultar-data; danach installieren noch einmal.
  vorbereiten.py aufraeumen
        Starteintrag, Prüfdateien und Schlüsselabschrift weg.

Der Wächter (gemeinsam.py, waechter) läuft vor jedem Schreiben und bricht ab, wenn die Zielplatte nicht genau die
freigegebene Seriennummer hat, etwas von ihr eingehängt ist, sie fremde Partitionen trägt, das laufende System nicht
allein auf der Ubuntu-Platte liegt oder deren Partitionstabelle sich geändert hat. Die Ubuntu-Platte wird nie zum
Schreiben geöffnet. Jeder Ultar-Start ist einmalig (BootNext) und endet nach einer Frist von selbst mit einem
Kaltstart (Laborkern mit `ferntest`), auch wenn nichts antwortet; BootOrder bleibt, Ubuntu zuerst."""
import argparse, hashlib, json, os, re, shutil, sys, tempfile

import gemeinsam as g
import modell
from gemeinsam import Abbruch, protokoll

# Sekunden bis zum Kaltstart (ultar/ferntest); Update-Phasen lesen das Bündel vom Stick
FRIST = {"installieren": 1200, "reparieren": 1200,
         "erststart": 420, "update": 1800, "probe": 600, "defekt": 1800, "rueckkehr": 900, "rettung": 120, "abschluss": 600, "geraet": 2600}
# laufen in Ultar von der Startpartition (auftrag.sh, „geraet“)
GERAETESKRIPTE = ["../kern-test/geraet-kern.sh", "../kern-test/geraet-paket.sh", "../kern-test/geraet-verbund.sh",
                 "../kern-test/geraet-gegenstelle.sh", "../kern-test/geraet-store.sh", "../geraet-netz/netz-geraet.sh",
                 "../helfer/geraet-modell.sh", "../helfer/geraet-helfer.sh", "../kern-test/geraet-dienste.sh", "../kern-test/geraet-platte.sh"]
HOECHSTENS = int(os.environ.get("GL_FRIST", "3600"))  # der Trockenlauf wartet nicht so lange
SPEC = ("disk = *\nerase = *\nrequire = ultar-data\nuser = pruefer\nfull_name = Pruefer\npassword = {pw}\nlang = de\n"
        "keyboard = de\ntimezone = UTC\ndevice = ultar-pruef\nencrypt = labor\n")
MIT_MODELL = "assistant = stick\n"  # der Installer nimmt das Modellpaket vom Stick (headless_spec.rs)
REPARATUR = "disk = *\nrepair = *\nrequire = ultar-data\n"


def paket_lesen(ordner):
    with open(os.path.join(ordner, "paket.json")) as f:
        p = json.load(f)
    for name, soll in p["sha256"].items():
        h = hashlib.sha256()
        with open(os.path.join(ordner, name), "rb") as f:
            for b in iter(lambda: f.read(1 << 22), b""):
                h.update(b)
        if h.hexdigest() != soll:
            raise Abbruch(f"Paket: {name} hat eine andere Prüfsumme")
    return p


def pruefen(a):
    if os.path.exists(os.path.join(g.ABLAGE, "lauf.json")):
        raise Abbruch(f"in {g.ABLAGE} liegt schon ein Lauf: vorher vorbereiten.py aufraeumen")
    if not g.TROCKEN:
        for w in ("mcopy", "mdel", "mmd", "efibootmgr", "lsblk", "findmnt", "e2fsck", "debugfs"):
            if not shutil.which(w):
                raise Abbruch(f"Werkzeug fehlt: {w}")
    p = paket_lesen(a.paket)
    z = {"ziel": a.ziel, "ubuntu": a.ubuntu, "stick": a.stick, "paket": os.path.abspath(a.paket), "fassung": p["fassung"],
         "commit": p["commit"], "erledigt": []}
    ziel, stick = g.waechter(z, stick=True)
    tpm = g.tpm_lesen()
    # Rollback-Falle (docs/STAND.md 1.1m): ein Paket unter der Untergrenze startet nach dem Löschen nie
    tabelle = g.slottabelle(ziel) or {"a": 3, "b": 3}  # ohne lesbare Tabelle zählen beide Kerne
    grenzen = [a.untergrenze, tpm["untergrenze"] or 0]
    grenzen += [g.kernfassung(ziel, f"ultar-kernel-{s}") or 0 for s in "ab" if tabelle[s] == 3]
    if p["fassung"] < max(grenzen):
        raise Abbruch(f"Paket hat Fassung {p['fassung']}, das Gerät verlangt mindestens {max(grenzen)} "
                      "(Untergrenze des Laders): es würde nach der Installation nicht starten")
    if not tpm["sperre_ab"] and not g.TROCKEN:
        raise Abbruch(f"TPM nicht lesbar: {tpm}")
    platzbedarf = os.path.getsize(os.path.join(a.paket, "stick-n.img"))
    with open(stick, "rb") as f:
        if f.seek(0, 2) < platzbedarf:
            raise Abbruch("der Stick ist zu klein")
    z["ubuntu_gpt"] = g.anfang(g.platte(a.ubuntu)[0])
    if not g.TROCKEN:
        text = g.lauf("efibootmgr")
        z["bootorder"], z["eigene"] = g.eigene_eintraege(g.lauf("efibootmgr", "-v"))
        if z["bootorder"].split(",")[0] != re.search(r"^BootCurrent: (\S+)", text, re.M).group(1):
            raise Abbruch("Ubuntu (der laufende Eintrag) steht nicht an erster Stelle der BootOrder")
    protokoll(f"LAUF angelegt: Paket {p['fassung']} aus {p['commit']}, Kern {p['sha256']['kern-n.efi'][:16]}…, "
              f"Stickabbild {p['sha256']['stick-n.img'][:16]}…; Untergrenze danach dauerhaft {p['fassung'] + 1}")
    protokoll("ZUSTAND " + json.dumps(g.zustand(z)))
    protokoll(f"ZIEL {ziel} ({a.ziel}) · UBUNTU {g.platte(a.ubuntu)[0]} ({a.ubuntu}) · STICK {stick} ({a.stick})")
    g.sichere(z)


def stick_schreiben(z, phase, abbild, spec, paket=None):
    """Das Stickabbild, dahinter das Modellpaket, dann die Spec auf ULTAR-INSTALL; zurückgelesen. Zerstört den Inhalt des
    Sticks."""
    _, stick = g.waechter(z, stick=True)
    quelle = os.path.join(z["paket"], abbild)
    n, h, zurueck = os.path.getsize(quelle), hashlib.sha256(), hashlib.sha256()
    with open(stick, "rb") as f:
        fehlt = n + (modell.platz(paket) + (2 << 20) if paket else 0) - f.seek(0, 2)
    if fehlt > 0:
        raise Abbruch(f"der Stick ist zu klein: es fehlen {(fehlt >> 20) + 1} MiB")
    with open(quelle, "rb") as q, g.zum_schreiben(stick) as f:
        for b in iter(lambda: q.read(1 << 22), b""):
            h.update(b)
            sicht = memoryview(b)
            while sicht:
                sicht = sicht[f.write(sicht):]
        os.fsync(f.fileno())
        if not g.TROCKEN:
            os.posix_fadvise(f.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
        f.seek(0)
        rest = n
        while rest:
            b = f.read(min(rest, 1 << 22))
            zurueck.update(b)
            rest -= len(b)
    if h.digest() != zurueck.digest():
        raise Abbruch("der Stick liest sich anders zurück, als er geschrieben wurde")
    if paket:
        modell.beilegen(z, paket)
    if not g.TROCKEN:
        g.lauf("blockdev", "--rereadpt", stick, ok=False)
        g.lauf("udevadm", "settle", ok=False)
    kopieren(z, spec, "::/ultar-fern.conf", stick="ULTAR-INSTALL")
    # Platz für den Bericht des Installers: der Kern schreibt auf ULTAR-INSTALL nur in gleicher Länge
    kopieren(z, " " * 4096, "::/ultar-fern.log", stick="ULTAR-INSTALL")
    # Frist und Kernprotokoll auch hier: bleibt der Installer stehen, startet das Gerät von selbst kalt zu Ubuntu.
    # Lang genug, dass sie das Schreiben (1,5 min am G1) nicht trifft, und nie gekürzt.
    # Auf ULTAR-INSTALL, nicht auf der Startpartition des Ziels: der installierte Kern sieht die Frist nicht
    g.fat(z, "mmd", "-D", "s", "::/ultar", stick="ULTAR-INSTALL")
    kopieren(z, " " * (256 * 1024), "::/ultar/kernlog.txt", stick="ULTAR-INSTALL")
    kopieren(z, f"{FRIST[phase]} kalt\n", "::/ultar/ferntest", stick="ULTAR-INSTALL")
    protokoll(f"STICK {abbild} geschrieben und zurückgelesen ({h.hexdigest()[:16]}…)")
    g.eintrag_setzen(z, stick, g.gpt(stick)["ULTAR-INSTALL"][0][2])


def kopieren(z, text, nach, stick=False):
    """Eine Textdatei auf eine FAT-Partition; die Zwischendatei nur für root."""
    with tempfile.NamedTemporaryFile("w", dir=g.ABLAGE) as t:
        t.write(text)
        t.flush()
        g.fat(z, "mcopy", "-o", t.name, nach, stick=stick)


# Wörter, die der Kern beim Start liest (drivers::SWITCH_PATH, optin::MORE_PATH); jeder nächste Start beginnt ohne sie
SCHALTER = ("treiberprozess", "intel-display-mehr")


def schalter_lesen(angaben):
    paare = [x.partition("=")[::2] for x in angaben]
    for name, worte in paare:
        if name not in SCHALTER or not re.fullmatch(r"[a-z0-9:+-]+( [a-z0-9:+-]+)*", worte):
            raise Abbruch(f"--schalter: {name}={worte!r}; möglich: {', '.join(SCHALTER)}")
    return paare


def pruefdateien_weg(z):
    """Ohne sie läuft keine Frist: eine Reparatur darf nicht mitten im Schreiben neu gestartet werden."""
    for name in ("ferntest", "pruefung.sh", "kernlog.txt", "labor-pin", *SCHALTER):
        try:
            g.fat(z, "mdel", f"::/ultar/{name}")
        except Abbruch:
            pass
    if re.search(r"(?i)ferntest", g.fat(z, "mdir", "-b", "::/ultar")):
        raise Abbruch("ultar/ferntest liegt noch auf der Startpartition")


def ultar_start(z, phase, schalter=()):
    """Ein Start des installierten Ultar: Frist, Prüfauftrag, leeres Protokoll auf ULTAR-EFI, BootNext."""
    auftrag, frist = "", FRIST.get(phase, 300)
    if phase in FRIST and phase != "rettung":
        warten = ""
        if z.get("modell") and phase in ("erststart", "abschluss"):
            warten = f"MODELL={modell.sekunden(z['modell'])}\n"
            frist += 2 * modell.sekunden(z["modell"])  # einbauen, dann jede Datei lesen
        with open(os.path.join(g.HIER, "auftrag.sh")) as f:
            auftrag = f"PHASE={phase}\n{warten}" + f.read()
        if len(auftrag.encode()) > 16 * 1024:
            raise Abbruch("auftrag.sh ist länger als 16 KiB")
    pruefdateien_weg(z)
    # vom Installationslauf: der Kern nähme sonst das Protokoll des steckenden Sticks statt das der Startpartition
    for name in ("ferntest", "kernlog.txt"):
        try:
            g.fat(z, "mdel", f"::/ultar/{name}", stick="ULTAR-INSTALL")
        except Abbruch:
            pass
    # der Laborlader gibt die bekannte Labor-PIN selbst ein (ultar_slots::seal::LAB_PIN); jedes Mal, denn die
    # Reparatur schreibt die Startpartition neu
    kopieren(z, "labor\n", "::/ultar/labor-pin")
    if auftrag:
        kopieren(z, auftrag, "::/ultar/pruefung.sh")
    for name, worte in schalter:
        kopieren(z, worte + "\n", f"::/ultar/{name}")
    kopieren(z, " " * (256 * 1024), "::/ultar/kernlog.txt")
    kopieren(z, f"{min(frist, frist if phase in ('dauer', 'sitzung') else HOECHSTENS)} kalt\n", "::/ultar/ferntest")
    ziel, _ = g.waechter(z)
    g.eintrag_setzen(z, ziel, g.gpt(ziel)["ULTAR-EFI"][0][2])


def kerne_beschaedigen(z):
    for s in "ab":
        ziel, _ = g.waechter(z)
        alt = g.lies_teil(ziel, f"ultar-kernel-{s}", (1 << 20) + 17, 1)
        g.schreibe_teil(z, f"ultar-kernel-{s}", (1 << 20) + 17, bytes([alt[0] ^ 0x5A]))


def dauer_vorbereiten(z, stunden):
    if not 0 < stunden <= 78:
        raise Abbruch("--stunden: bis 78")
    minuten = max(1, round(stunden * 60))
    FRIST["dauer"] = minuten * 60 + 1800
    kopieren(z, f"{minuten} {600 if minuten >= 120 else 10}\n", "::/ultar-pruef/dauer-minuten", stick="ULTAR-PRUEF")
    try:
        g.fat(z, "mdel", "::/ultar-pruef/ergebnis-dauer.txt", stick="ULTAR-PRUEF")
    except Abbruch:
        pass
    g.fat(z, "mcopy", "-o", os.path.join(z["paket"], "dauerlast"), "::/ultar/dauerlast")
    z["dauer_minuten"] = minuten


def geraet_vorbereiten(z, name="geraet"):
    """Skripte und, wenn das Paket sie hat (Ordner proben), die Messprogramme auf die Startpartition."""
    proben = os.path.join(z["paket"], "proben")
    dateien = [os.path.join(g.HIER, x) for x in GERAETESKRIPTE]
    dateien += [os.path.join(proben, x) for x in sorted(os.listdir(proben))] if os.path.isdir(proben) else []
    try:
        g.fat(z, "mmd", "::/ultar/geraet")
    except Abbruch:
        pass  # vom vorigen Mal
    for d in dateien:
        g.fat(z, "mcopy", "-o", d, f"::/ultar/geraet/{os.path.basename(d)}")
    try:
        g.fat(z, "mdel", f"::/ultar-pruef/ergebnis-{name}.txt", stick="ULTAR-PRUEF")
    except Abbruch:
        pass


def sitzung_vorbereiten(z, stunden, schluessel):
    if not 0 < stunden <= 6:
        raise Abbruch("--stunden: bis 6")
    with open(schluessel) as f:
        zeile = f.read().strip()
    if "\n" in zeile or not re.match(r"(ssh-ed25519|ecdsa-sha2-nistp256) [A-Za-z0-9+/=]+( |$)", zeile):
        raise Abbruch("--schluessel: genau eine Zeile eines öffentlichen Schlüssels")
    FRIST["sitzung"] = round(stunden * 3600)
    geraet_vorbereiten(z, "sitzung")
    kopieren(z, zeile + "\n", "::/ultar/geraet/schluessel.pub")


def pruefkennwort():
    """Zufallskennwort des Prüfkontos: gemerkt (0600, bis „aufraeumen“), damit „sitzung“ den Desktop entsperren kann."""
    pw = "p" + os.urandom(9).hex() + "-Zx"
    with open(os.open(os.path.join(g.ABLAGE, "kennwort"), os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600), "w") as f:
        f.write(pw)
    return pw


def phase(name, neustart, stunden=0, schluessel=None, paket=None, schalter=()):
    paare = schalter_lesen(schalter)
    if paare and name != "sitzung":
        raise Abbruch("--schalter: nur mit der Phase sitzung")
    if paket and name != "installieren":
        raise Abbruch("--modell gehört zu „installieren“: nur dann entsteht der Stick, von dem der Installer es nimmt")
    z = g.lade()
    offen = [p for p in g.PHASEN if p not in z["erledigt"]]
    bereit = z["erledigt"][-1:] in (["erststart"], ["abschluss"])
    soll = name if bereit and name in g.WEITERE else offen[0] if offen else None
    if name != soll:
        raise Abbruch(f"als Nächstes ist {soll!r} dran, nicht {name!r} (vorher auswerten.py)")
    tpm = g.tpm_lesen()
    if tpm["sperre_ab"] and tpm["sperrzaehler"] is not None and tpm["sperrzaehler"] + 1 >= tpm["sperre_ab"]:
        raise Abbruch(f"TPM kurz vor der Sperre ({tpm['sperrzaehler']} von {tpm['sperre_ab']}): warten oder zurücksetzen")
    protokoll(f"PHASE {name}: vorbereiten; " + json.dumps(g.zustand(z)))
    if name == "installieren":
        m = modell.lesen(paket) if paket else None
        z["modell"] = m and {x: m[x] for x in ("kennung", "dateien")}
        stick_schreiben(z, name, "stick-n.img", SPEC.format(pw=pruefkennwort()) + (MIT_MODELL if m else ""), m)
    elif name == "reparieren":
        pruefdateien_weg(z)
        stick_schreiben(z, name, "stick-n1.img", REPARATUR)
    else:
        if name == "rettung":
            kerne_beschaedigen(z)
        if name == "dauer":
            dauer_vorbereiten(z, stunden)
        if name == "geraet":
            geraet_vorbereiten(z)
        if name == "sitzung":
            sitzung_vorbereiten(z, stunden, schluessel)
        ultar_start(z, name, paare)
    z["vorbereitet"] = name
    g.sichere(z)
    protokoll(f"PHASE {name}: bereit")
    if neustart and not g.TROCKEN:
        os.sync()
        g.lauf("systemctl", "reboot")


def aufraeumen():
    z = g.lade()
    g.eintrag_loeschen()
    try:
        pruefdateien_weg(z)
    except Abbruch as e:
        protokoll(f"Prüfdateien: {e}")
    for name in ("schluessel", "kennwort", "lauf.json"):
        pfad = os.path.join(g.ABLAGE, name)
        if os.path.exists(pfad):
            os.unlink(pfad)
    protokoll("AUFGERAEUMT (protokoll.txt und die Ergebnisse bleiben)")


def wiederherstellen():
    z = g.lade()
    if z["erledigt"] or z.get("vorbereitet") != "installieren":
        raise Abbruch("nur nach einer abgebrochenen Phase installieren")
    g.tabelle_wiederherstellen(z)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "pruefen":
        p = argparse.ArgumentParser(prog="vorbereiten.py pruefen")
        for x in ("ziel", "ubuntu", "stick", "paket"):
            p.add_argument(f"--{x}", required=True)
        p.add_argument("--untergrenze", required=True, type=int)
        return pruefen(p.parse_args(sys.argv[2:]))
    p = argparse.ArgumentParser(usage=__doc__)
    p.add_argument("phase", choices=g.PHASEN + g.WEITERE + ["wiederherstellen", "aufraeumen"])
    p.add_argument("--neustart", action="store_true")
    p.add_argument("--stunden", type=float, default=0)
    p.add_argument("--schluessel")
    p.add_argument("--schalter", action="append", default=[])
    p.add_argument("--modell")
    a = p.parse_args()
    if a.phase == "wiederherstellen":
        return wiederherstellen()
    return aufraeumen() if a.phase == "aufraeumen" else phase(a.phase, a.neustart, a.stunden, a.schluessel, a.modell, a.schalter)


if __name__ == "__main__":
    try:
        main()
    except (Abbruch, OSError, KeyError, ValueError) as e:
        protokoll(f"ABBRUCH: {e}")
        sys.exit(1)
