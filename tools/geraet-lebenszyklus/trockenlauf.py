#!/usr/bin/env python3
"""Trockenlauf der Geräteprüfung „Lebenszyklus“ (aufgerufen von tools/kern-test/lebenszyklus.sh mit TEIL=geraet):

   trockenlauf.py <Arbeitsordner> <uverity-mk> <Ordner mit uupdate-sign und lebenslauf>

Kein Gerät: Zielplatte, Stick und Ubuntu-Platte sind Abbilddateien, das TPM ist ein swtpm; vorbereiten.py, auswerten.py
und auftrag.sh laufen unverändert (GL_TROCKEN), der Neustart ist ein QEMU-Start. Zuerst die Fälle, in denen der
Wächter abbrechen muss, dann der ganze Ablauf mit einem von paket.sh gebauten Paket."""
import json, os, shutil, struct, subprocess, sys, time

HIER = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HIER, "..", "kern-test"))
import lebenszyklus as lz  # noqa: E402  dieselben ersten zwei Argumente

W, MK, BIN = sys.argv[1:4]
check = lz.check
BASIS = 3000  # Fassung N des Pakets; die alte Installation auf der Zielplatte ist darunter
TR = os.path.join(W, "trocken")
ABLAGE = os.path.join(W, "ablage")
UMGEBUNG = dict(os.environ, GL_TROCKEN=TR, GL_ABLAGE=ABLAGE, PYTHONDONTWRITEBYTECODE="1",
                GL_FRIST="150" if lz.KVM else "3600")


def rufe(skript, *args):
    r = subprocess.run([sys.executable, os.path.join(HIER, skript), *args], env=UMGEBUNG, capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def leg(name, inhalt):
    with open(os.path.join(TR, name), "w") as f:
        json.dump(inhalt, f)


def summe(pfad):
    return subprocess.run(["sha256sum", pfad], capture_output=True, text=True).stdout.split()[0]


def gpt(datei, mib, *teile):
    leer = os.path.join(W, "leer.bin")
    with open(leer, "wb") as f:
        f.truncate(4 << 20)
    subprocess.run([sys.executable, os.path.join(HIER, "..", "kern-test", "gptimg.py"), datei, "--size", str(mib),
                    *(f"{n}:linux:{leer}" for n in teile)], check=True)


def signiert_mit(medium, fassung):
    """Ein Medium der Fassung `fassung` aus dem des Lebenszyklus-Tests (nur der Kern in ultar-kernel zählt)."""
    ziel = os.path.join(W, "labor.img")
    subprocess.run(["cp", "--sparse=always", medium, ziel], check=True)
    kern = os.path.join(W, "kern-labor.efi")
    shutil.copy(os.path.join(W, "installer.efi"), kern)
    subprocess.run([MK, "kern-sign", "--image", kern, "--role", "kernel", "--version", str(fassung), "--key",
                    lz.sb.DEV_KEY], check=True, stdout=subprocess.DEVNULL)
    at, _ = lz.part(ziel, "ultar-kernel")
    with open(ziel, "r+b") as f, open(kern, "rb") as k:
        f.seek(at)
        f.write(k.read())
    return ziel


def waechter_faelle(dev, stick, ubuntu, paket):
    """Jeder dieser Aufrufe muss abbrechen, und keine Platte darf sich ändern."""
    platten = {"ZIEL-1": [{"datei": dev.disk, "anschluss": "nvme"}], "UBUNTU-1": [{"datei": ubuntu, "anschluss": "nvme"}],
               "STICK-1": [{"datei": stick, "anschluss": "usb"}]}
    basis = ["pruefen", "--ziel", "ZIEL-1", "--ubuntu", "UBUNTU-1", "--stick", "STICK-1", "--paket", paket,
             "--untergrenze", str(BASIS)]

    def mit(**w):
        a = list(basis)
        for k, v in w.items():
            a[a.index("--" + k) + 1] = v
        return a
    fremd = os.path.join(W, "fremd.img")
    gpt(fremd, 64, "ULTAR-EFI", "ultar-data", "Windows")
    zweite = os.path.join(W, "zweite.img")
    gpt(zweite, 64, "ultar-data")
    kaputt = shutil.copytree(paket, os.path.join(W, "paket-kaputt"), copy_function=os.link)
    os.unlink(os.path.join(kaputt, "kern-n.efi"))
    with open(os.path.join(kaputt, "kern-n.efi"), "wb") as f:
        f.write(b"anders")
    vorher = {p: summe(p) for p in (dev.disk, stick, ubuntu)}
    faelle = [
        ("andere Seriennummer der Zielplatte", mit(ziel="ZIEL-2"), platten, [ubuntu], "0 Platten gefunden"),
        ("Seriennummer doppelt", basis, dict(platten, **{"ZIEL-1": platten["ZIEL-1"] * 2}), [ubuntu], "2 Platten gefunden"),
        ("Ubuntu-Platte als Ziel genannt", mit(ziel="UBUNTU-1", ubuntu="ZIEL-1"), platten, [ubuntu], "nicht allein auf der Ubuntu"),
        ("Ziel und Ubuntu dieselbe Nummer", mit(ubuntu="ZIEL-1"), platten, [ubuntu], "drei verschiedene"),
        ("Zielplatte eingehängt", basis, platten, [ubuntu, dev.disk], "nicht allein auf der Ubuntu|eingehängt"),
        ("Zielplatte an USB", basis, dict(platten, **{"ZIEL-1": [{"datei": dev.disk, "anschluss": "usb"}]}), [ubuntu],
         "keine feste NVMe"),
        ("fremde Partition auf der Zielplatte", basis, dict(platten, **{"ZIEL-1": [{"datei": fremd, "anschluss": "nvme"}]}),
         [ubuntu], "fremde Partitionen"),
        ("zweite Platte mit ultar-data", basis, dict(platten, **{"X": [{"datei": zweite, "anschluss": "sata"}]}), [ubuntu],
         "eine weitere Platte"),
        ("Stick nicht an USB", basis, dict(platten, **{"STICK-1": [{"datei": stick, "anschluss": "sata"}]}), [ubuntu],
         "hängt nicht an USB"),
        ("Untergrenze über dem Paket (STAND 1.1m)", mit(untergrenze=str(BASIS + 1)), platten, [ubuntu], "verlangt mindestens"),
        ("Paket verändert", mit(paket=kaputt), platten, [ubuntu], "andere Prüfsumme"),
    ]
    for name, aufruf, p, benutzt, grund in faelle:
        leg("platten.json", p)
        leg("benutzt.json", benutzt)
        rc, out = rufe("vorbereiten.py", *aufruf)
        check(f"Wächter: {name} -> Abbruch", rc == 1 and any(g in out for g in grund.split("|")), out[-300:])
    leg("platten.json", platten)
    leg("benutzt.json", [ubuntu])
    rc, out = rufe("vorbereiten.py", "installieren")
    check("Wächter: ohne angelegten Lauf -> Abbruch", rc == 1 and "kein Lauf angelegt" in out, out[-300:])
    check("Wächter: keine Platte wurde dabei verändert", vorher == {p: summe(p) for p in vorher})
    rc, out = rufe("vorbereiten.py", *basis)
    check("pruefen legt den Lauf an und schreibt auf keine Platte", rc == 0 and vorher == {p: summe(p) for p in vorher}, out[-500:])
    rc, out = rufe("vorbereiten.py", "update")
    check("Phasen nur der Reihe nach", rc == 1 and "als Nächstes ist 'installieren'" in out, out[-300:])
    # die Ubuntu-Platte ändert sich zwischendurch: ab da kein Schreiben mehr
    with open(ubuntu, "r+b") as f:
        f.seek(700)
        alt = f.read(1)
        f.seek(700)
        f.write(bytes([alt[0] ^ 1]))
    rc, out = rufe("vorbereiten.py", "installieren")
    check("Wächter: Partitionstabelle der Ubuntu-Platte verändert -> Abbruch", rc == 1
          and "nicht mehr die vom Anfang" in out and summe(stick) == vorher[stick], out[-300:])
    with open(ubuntu, "r+b") as f:
        f.seek(700)
        f.write(alt)
    return vorher[ubuntu]


def startfolge_faelle():
    """Einträge der Firmware dürfen kommen und gehen (G1, 23.12.2026: „UEFI OS“ nach der Installation), alle anderen nicht."""
    sys.path.insert(0, HIER)
    import gemeinsam

    def text(folge):
        return (f"BootCurrent: 0003\nBootOrder: {folge}\nBoot0002* andere\tHD(1)/a.efi\nBoot0003* Ubuntu\tHD(1)/shimx64.efi\n"
                "      dp: 04 01\nBoot0098* UEFI: USB\tUSB(1,0)0000424f\n    data: 00 00 42 4f\n"
                "Boot009B* UEFI OS\tHD(1)/BOOTX64.EFI0000424f\n")
    anfang = {"bootorder": "0003,0098", "eigene": "0003"}
    faelle = [("neuer Eintrag der Firmware", anfang, "0003,009B,0098", True), ("Eintrag der Firmware weg", anfang, "0003", True),
              ("Lauf ohne Angabe, alles noch da", {"bootorder": "0003,0098"}, "0003,009B,0098", True),
              ("Lauf ohne Angabe, einer fehlt", {"bootorder": "0003,0098"}, "0003", False),
              ("Firmware vor Ubuntu", anfang, "009B,0003", False), ("fremder Eintrag dazu", anfang, "0003,0002,0098", False),
              ("Ubuntu fehlt", anfang, "0098", False),
              ("eigener Eintrag weg", {"bootorder": "0003,0002", "eigene": "0003,0002"}, "0003", False)]
    for name, z, folge, gut in faelle:
        try:
            ist = gemeinsam.pruefe_startfolge(dict(z), text(folge)) == folge
        except gemeinsam.Abbruch:
            ist = False
        check(f"Startreihenfolge: {name} -> {'weiter' if gut else 'Abbruch'}", ist == gut)


def ablauf(dev, stick):
    ende = []
    start = {"installieren": r"\[install-headless\] (installed|failed)[^\n]*\n",
             "reparieren": r"\[install-headless\] (repaired|failed)[^\n]*\n"}
    sys.path.insert(0, HIER)
    import gemeinsam
    for phase in gemeinsam.PHASEN + ["dauer"]:  # „geraet“ misst echte Hardware
        rc, out = rufe("vorbereiten.py", phase, *(["--stunden", "0.05"] if phase == "dauer" else []))
        check(f"{phase}: vorbereitet", rc == 0, out[-600:])
        if rc:
            return False
        if phase in start:
            # das Medium dieses Tests installiert mit dem Dienst install-headless, der die Spec woanders sucht
            at, _ = lz.part(stick, "ULTAR-INSTALL")
            spec = os.path.join(W, "spec.txt")
            subprocess.run(["mcopy", "-n", "-o", "-i", f"{stick}@@{at}", "::/ultar-fern.conf", spec], check=True)
            subprocess.run(["mcopy", "-o", "-i", f"{stick}@@{at}", spec, "::/ultar-install.conf"], check=True)
            log, _ = dev.start(phase, until=start[phase], medium=stick, pin=False)
        else:
            log, ended = dev.start(phase, zweit=stick, pin=False, timeout=2000)
            check(f"{phase}: der Start endet von selbst (Frist oder Neustart)", ended, log[-400:])
        rc, out = rufe("auswerten.py", phase)
        for zeile in out.splitlines():
            if zeile[:4] in ("ok  ", "FAIL", "ABBR"):
                check(f"{phase}: {zeile[6:]}", zeile.startswith("ok"))
        check(f"{phase}: ausgewertet", rc == 0, out[-600:])
        if rc:
            return False
        ende.append(out)
    return "GERAET-LEBENSZYKLUS: ALLES OK" in ende[-2] and "GERAET-DAUERLAUF: ALLES OK" in ende[-1]


def main():
    t0 = time.time()
    os.makedirs(TR)
    paket = os.path.join(W, "paket")
    umg = dict(os.environ, BIN=BIN, UVERITY_MK=os.path.abspath(MK))
    r = subprocess.run(["bash", os.path.join(HIER, "paket.sh"), signiert_mit(os.path.join(W, "medium-1.img"), BASIS),
                        str(BASIS), paket], capture_output=True, text=True, env=umg)
    check("paket.sh baut Sticks und Bündel aus dem Labormedium", r.returncode == 0, (r.stdout + r.stderr)[-600:])
    if r.returncode:
        return
    r = subprocess.run(["bash", os.path.join(HIER, "paket.sh"), os.path.join(W, "labor.img"), str(BASIS + 1),
                        paket + "-falsch"], capture_output=True, text=True, env=umg)
    check("paket.sh lehnt ein Medium mit anderer Rollback-Nummer ab", r.returncode != 0
          and "LAB_ROLLBACK_INDEX" in r.stdout + r.stderr, (r.stdout + r.stderr)[-300:])
    dev = lz.Device("geraet", mib=8192)
    gpt(dev.disk, 8192, "ULTAR-EFI", "ultar-data")
    shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", dev.vars)  # wie G1: Secure Boot aus
    os.symlink(dev.tpm, os.path.join(TR, "tpm"))
    stick, ubuntu = os.path.join(W, "stick-geraet.img"), os.path.join(W, "ubuntu.img")
    with open(stick, "wb") as f:
        f.truncate(os.path.getsize(os.path.join(paket, "stick-n.img")) + (64 << 20))
    gpt(ubuntu, 256, "EFI System", "ubuntu")
    startfolge_faelle()
    ubuntu_vorher = waechter_faelle(dev, stick, ubuntu, paket)
    if all(lz.sb.RESULTS):
        check("der ganze Ablauf mit den Skripten des Geräts", ablauf(dev, stick))
    rc, out = rufe("vorbereiten.py", "aufraeumen")
    reste = [x for x in ("schluessel", "kennwort", "lauf.json") if os.path.exists(os.path.join(ABLAGE, x))]
    check("aufraeumen: Schlüsselabschrift, Prüfkennwort und Lauf weg", rc == 0 and not reste, f"{reste} {out[-300:]}")
    check("die Ubuntu-Platte ist Byte für Byte die vom Anfang", summe(ubuntu) == ubuntu_vorher)
    print(f"note  {dev.n} starts in {time.time() - t0:.0f} s")


if __name__ == "__main__":
    main()
    lz.verdict("GERAET-TROCKEN")
