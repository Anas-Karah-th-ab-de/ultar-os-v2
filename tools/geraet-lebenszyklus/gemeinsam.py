"""Gemeinsames der Geräteprüfung „Lebenszyklus“ (vorbereiten.py, auswerten.py): Platten nach Seriennummer, der Wächter
vor jedem Schreiben, Lesen des A/B-Aufbaus, TPM (nur lesen), Protokoll. Beschreibung: docs/archiv/integration/installer-boot.md,
„Life cycle on a device“.

Trockenlauf: GL_TROCKEN=<Ordner> nimmt Abbilddateien statt Platten (platten.json: {"<Seriennummer>": "<Datei>"}), schreibt
efibootmgr-Aufrufe nur ins Protokoll und liest einen swtpm-Ordner statt /dev/tpmrm0. Der Wächter ist derselbe."""
import datetime, fcntl, hashlib, json, os, re, stat, struct, subprocess, sys, zlib

HIER = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HIER, "..", "kern-test"))
import tpmnv  # noqa: E402

TROCKEN = os.environ.get("GL_TROCKEN")
ABLAGE = os.environ.get("GL_ABLAGE", "/root/ultar-lebenszyklus")
EINTRAG = "Ultar Lebenszyklus"
TEILE = ["ULTAR-EFI", "ULTAR-BOOTCTL", "ultar-kernel-a", "ultar-kernel-b", "ultar-system-a", "ultar-system-b", "ultar-data"]
# Reihenfolge der Phasen; vorbereiten.py verlangt, dass die vorige ausgewertet und gut ist
PHASEN = ["installieren", "erststart", "update", "probe", "defekt", "defekt-1", "defekt-2", "defekt-3", "rueckkehr",
          "rettung", "reparieren", "abschluss"]
WEITERE = ["dauer", "geraet", "sitzung"]  # nur auf Verlangen, nach „erststart“ oder „abschluss“


class Abbruch(Exception):
    """Etwas stimmt nicht: nichts (weiter) geschrieben."""


def lauf(*cmd, ok=True):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if ok and r.returncode:
        raise Abbruch(f"{' '.join(cmd)}: {r.stderr.strip()[-300:]}")
    return r.stdout


def protokoll(zeile):
    os.makedirs(ABLAGE, mode=0o700, exist_ok=True)
    t = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    with open(os.path.join(ABLAGE, "protokoll.txt"), "a") as f:
        f.write(f"{t} {zeile}\n")
    print(zeile, flush=True)


def lade():
    try:
        with open(os.path.join(ABLAGE, "lauf.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        raise Abbruch("kein Lauf angelegt: zuerst vorbereiten.py pruefen …") from None


def sichere(z):
    pfad = os.path.join(ABLAGE, "lauf.json")
    with open(os.open(pfad + ".neu", os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600), "w") as f:
        json.dump(z, f, indent=1)
    os.replace(pfad + ".neu", pfad)


# --- Platten ---------------------------------------------------------------------------------------------------------

def platten():
    """Seriennummer -> [(Gerätedatei, Anschluss, abnehmbar)] aller ganzen Platten; leere Seriennummern fehlen."""
    if TROCKEN:
        with open(os.path.join(TROCKEN, "platten.json")) as f:
            d = json.load(f)
        return {s: [(p["datei"], p["anschluss"], p["anschluss"] == "usb") for p in ps] for s, ps in d.items()}
    out = {}
    for p in json.loads(lauf("lsblk", "-J", "-d", "-b", "-o", "NAME,SERIAL,TYPE,TRAN,RM"))["blockdevices"]:
        if p["type"] == "disk" and (p.get("serial") or "").strip():
            out.setdefault(p["serial"].strip(), []).append((f"/dev/{p['name']}", p.get("tran") or "?", bool(p["rm"])))
    return out


def platte(serie):
    """Die eine Platte mit genau dieser Seriennummer."""
    funde = platten().get(serie, [])
    if len(funde) != 1:
        raise Abbruch(f"Seriennummer {serie!r}: {len(funde)} Platten gefunden, genau eine erwartet")
    return funde[0]


def benutzte_platten():
    """Platten unter allem, was eingehängt ist oder als Auslagerung dient (auch durch LVM, LUKS, RAID hindurch)."""
    if TROCKEN:
        with open(os.path.join(TROCKEN, "benutzt.json")) as f:
            return set(json.load(f))
    quellen = {q for q in lauf("findmnt", "-rno", "SOURCE").split() if q.startswith("/dev/")}
    quellen |= {z.split()[0] for z in open("/proc/swaps").read().splitlines()[1:] if z.startswith("/dev/")}
    out = set()
    for q in quellen:
        q = q.split("[")[0]
        for zeile in lauf("lsblk", "-nsro", "NAME,TYPE", q, ok=False).splitlines():
            name, art = zeile.split()[:2]
            if art == "disk":
                out.add(f"/dev/{name}")
    return out


def wurzelplatten():
    if TROCKEN:
        return benutzte_platten()
    q = lauf("findmnt", "-rno", "SOURCE", "/").strip().split("[")[0]
    return {f"/dev/{z.split()[0]}" for z in lauf("lsblk", "-nsro", "NAME,TYPE", q).splitlines() if z.split()[1] == "disk"}


def gpt(pfad):
    """Name -> [(Byte-Anfang, Bytes, Nummer)] der Partitionstabelle, Prüfsummen geprüft; {} ohne gültige GPT."""
    with open(pfad, "rb") as f:
        f.seek(512)
        h = bytearray(f.read(512))
        if h[:8] != b"EFI PART":
            return {}
        soll = struct.unpack_from("<I", h, 16)[0]
        h[16:20] = bytes(4)
        n = struct.unpack_from("<I", h, 12)[0]
        lba, zahl, groesse, summe = struct.unpack_from("<QIII", h, 72)
        if not 92 <= n <= 512 or zlib.crc32(bytes(h[:n])) != soll or zahl > 1024 or groesse != 128:
            return {}
        f.seek(lba * 512)
        e = f.read(zahl * groesse)
    if zlib.crc32(e) != summe:
        return {}
    out = {}
    for i in range(zahl):
        x = e[i * 128:(i + 1) * 128]
        if x[:16] != bytes(16):
            a, b = struct.unpack_from("<QQ", x, 32)
            out.setdefault(x[56:].decode("utf-16-le", "replace").rstrip("\0"), []).append((a * 512, (b + 1 - a) * 512, i + 1))
    return out


def waechter(z, stick=False, abgebrochen=False):
    """Vor JEDEM Schreiben: die Zielplatte ist genau die freigegebene, die Ubuntu-Platte eine andere und unverändert.
    Liefert (Zielpfad, Stickpfad oder None). `abgebrochen`: statt der Partitionsnamen muss die Zielplatte den Rest einer
    abgebrochenen Installation tragen (nur für vorbereiten.py wiederherstellen)."""
    if not TROCKEN and os.geteuid() != 0:
        raise Abbruch("als root ausführen")
    if len({z["ziel"], z["ubuntu"], z["stick"]}) != 3:
        raise Abbruch("Ziel, Ubuntu und Stick müssen drei verschiedene Seriennummern haben")
    ziel, anschluss, abnehmbar = platte(z["ziel"])
    ubuntu, _, _ = platte(z["ubuntu"])
    if anschluss != "nvme" or abnehmbar:
        raise Abbruch(f"Zielplatte {ziel} ist keine feste NVMe ({anschluss})")
    if wurzelplatten() != {ubuntu}:
        raise Abbruch(f"das laufende System liegt auf {sorted(wurzelplatten())}, nicht allein auf der Ubuntu-Platte {ubuntu}")
    benutzt = benutzte_platten()
    if ziel in benutzt:
        raise Abbruch(f"auf der Zielplatte {ziel} ist etwas eingehängt oder in Benutzung")
    namen = gpt(ziel)
    if abgebrochen:
        if not datenanfang(ziel):
            raise Abbruch(f"Zielplatte {ziel} trägt nicht den Rest einer abgebrochenen Ultar-Installation")
    elif len(namen.get("ULTAR-EFI", [])) != 1 or len(namen.get("ultar-data", [])) != 1:
        raise Abbruch(f"Zielplatte {ziel} trägt nicht genau je eine Partition ULTAR-EFI und ultar-data")
    fremd = [n for n in namen if n not in TEILE]
    if fremd:
        raise Abbruch(f"Zielplatte {ziel} trägt fremde Partitionen: {fremd}")
    stickpfad = None
    if stick or z["stick"] in platten():
        stickpfad, an, _ = platte(z["stick"])
        if an != "usb":
            raise Abbruch(f"Stick {stickpfad} hängt nicht an USB ({an})")
        if stickpfad in benutzt:
            raise Abbruch(f"auf dem Stick {stickpfad} ist etwas eingehängt")
    # der Installer nimmt mit `disk = *` die eine Platte mit ultar-data: es darf keine zweite geben
    for serie, funde in platten().items():
        for pfad, _, _ in funde:
            if pfad not in (ziel, stickpfad) and "ultar-data" in gpt(pfad):
                raise Abbruch(f"eine weitere Platte ({serie}, {pfad}) trägt ultar-data")
    if z.get("ubuntu_gpt") and anfang(ubuntu) != z["ubuntu_gpt"]:
        raise Abbruch(f"die Partitionstabelle der Ubuntu-Platte {ubuntu} ist nicht mehr die vom Anfang")
    return ziel, stickpfad


def datenanfang(pfad):
    """Rest einer abgebrochenen Installation: der Installer nullt zuerst die Partitionstabelle und schreibt sie zuletzt
    (platform/ultar-installer-ui, engine/write.rs). Vorn und hinten nur Nullen, Startpartition bei 1 MiB, unser Kern
    dahinter, dann der LUKS2-Kopf: dessen Byte-Anfang. Sonst None."""
    with open(pfad, "rb") as f:
        ende = f.seek(0, 2)
        f.seek(0)
        if any(f.read(34 * 512)) or f.seek(ende - 33 * 512) and any(f.read(33 * 512)):
            return None
        f.seek((1 << 20) + 3)
        if f.read(8) != b"mkfs.fat":
            return None
        kern = False
        for at in range(65 << 20, 16 << 30, 1 << 20):
            f.seek(at)
            k = f.read(8)
            kern |= k[:2] == b"MZ"
            if k[:8] == b"LUKS\xba\xbe\x00\x02":
                return at if kern else None
    return None


def anfang(pfad):
    """SHA-256 der ersten MiB (MBR, GPT) einer Platte."""
    with open(pfad, "rb") as f:
        return hashlib.sha256(f.read(1 << 20)).hexdigest()


def zum_schreiben(pfad):
    """Öffnet ausschließend: der Linux-Kern lehnt eine Platte ab, von der etwas eingehängt ist (O_EXCL)."""
    fd = os.open(pfad, os.O_RDWR | (0 if TROCKEN else os.O_EXCL))
    if not TROCKEN and not stat.S_ISBLK(os.fstat(fd).st_mode):
        os.close(fd)
        raise Abbruch(f"{pfad} ist keine Platte")
    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    return os.fdopen(fd, "r+b", buffering=0)


ART_EFI, ART_DATEN = (bytes.fromhex(x) for x in ("28732ac11ff8d211ba4b00a0c93ec93b", "af3dc60f838472478e793d69d8477de4"))


def eintrag(art, a, b, name):
    """Ein Eintrag der Partitionstabelle: Sektoren a bis b."""
    return art + os.urandom(16) + struct.pack("<QQQ", a, b, 0) + name.encode("utf-16-le").ljust(72, b"\0")


def tabelle_schreiben(pfad, e, kennung):
    """Die Partitionstabelle mit den 128 Einträgen `e`, von vorn bis ans Ende des Datenträgers; die zweite Ausfertigung zuerst."""
    with open(pfad, "rb") as f:
        lbas = f.seek(0, 2) // 512

    def kopf(hier, dort, tabelle):
        h = bytearray(struct.pack("<8sIIIIQQQQ16sQIII", b"EFI PART", 0x10000, 92, 0, 0, hier, dort, 34, lbas - 34, kennung,
                                  tabelle, 128, 128, zlib.crc32(e)))
        struct.pack_into("<I", h, 16, zlib.crc32(h))
        return bytes(h).ljust(512, b"\0")
    mbr = bytearray(512)
    mbr[446:462] = struct.pack("<8BII", 0, 0, 2, 0, 0xEE, 255, 255, 255, 1, min(lbas - 1, 0xFFFFFFFF))
    mbr[510:] = b"\x55\xaa"
    with zum_schreiben(pfad) as f:
        for at, was in (((lbas - 33) * 512, bytes(e) + kopf(lbas - 1, 1, lbas - 33)), (0, bytes(mbr) + kopf(1, lbas - 1, 2) + bytes(e))):
            f.seek(at)
            f.write(was)
        os.fsync(f.fileno())
    if not TROCKEN:
        lauf("blockdev", "--rereadpt", pfad, ok=False)
        lauf("udevadm", "settle", ok=False)


def partition_anhaengen(pfad, name, n):
    """Eine Partition `name` von mindestens `n` Bytes hinter der letzten; die Tabelle reicht danach bis ans Ende des
    Datenträgers. Liefert ihren Byte-Anfang. Der Aufrufer hat den Wächter gefragt."""
    vorhanden = gpt(pfad)
    with open(pfad, "rb") as f:
        lbas = f.seek(0, 2) // 512
        f.seek(512)
        h = f.read(512)
        e = bytearray(f.read(128 * 128))
    if not vorhanden or struct.unpack_from("<QII", h, 72) != (2, 128, 128):
        raise Abbruch(f"{pfad}: die Partitionstabelle ist nicht wie erwartet")
    ende = max(at + laenge for teile in vorhanden.values() for at, laenge, _ in teile)
    a = -(-ende // (1 << 20)) * 2048
    b = a - (-n // 512) - 1
    if b > lbas - 34:
        raise Abbruch(f"der Stick ist zu klein: für {name} fehlen {(b - lbas + 34 >> 11) + 1} MiB")
    i = next(i for i in range(0, len(e), 128) if e[i:i + 16] == bytes(16))
    e[i:i + 128] = eintrag(ART_DATEN, a, b, name)
    tabelle_schreiben(pfad, e, h[56:72])
    return a * 512


def tabelle_wiederherstellen(z):
    """Nach einer abgebrochenen Installation: eine Tabelle mit ULTAR-EFI und ultar-data, damit der nächste Lauf die
    Platte als die freigegebene erkennt. Der Installer ersetzt sie wieder ganz."""
    ziel, _ = waechter(z, stick=True, abgebrochen=True)
    daten = datenanfang(ziel) // 512
    with open(ziel, "rb") as f:
        lbas = f.seek(0, 2) // 512
    e = bytearray(128 * 128)
    e[:256] = eintrag(ART_EFI, 2048, 2048 + (64 << 11) - 1, "ULTAR-EFI") + eintrag(ART_DATEN, daten, (lbas - 34) // 2048 * 2048 - 1, "ultar-data")
    tabelle_schreiben(ziel, e, os.urandom(16))
    waechter(z, stick=True)
    protokoll(f"TABELLE nach abgebrochener Installation neu geschrieben: {ziel}, ultar-data ab {daten * 512 >> 20} MiB")


def schreibe_teil(z, name, versatz, daten):
    """Schreibt in EINE Partition der Zielplatte; der Wächter läuft unmittelbar davor."""
    ziel, _ = waechter(z)
    at, n, _ = teil(ziel, name) or (0, 0, 0)
    if versatz < 0 or versatz + len(daten) > n:
        raise Abbruch(f"{name}: außerhalb der Partition")
    with zum_schreiben(ziel) as f:
        f.seek(at + versatz)
        f.write(daten)
        os.fsync(f.fileno())


def teil(pfad, name):
    """(Byte-Anfang, Bytes, Nummer) der einen Partition `name`; None, wenn es sie nicht genau einmal gibt."""
    funde = gpt(pfad).get(name, [])
    return funde[0] if len(funde) == 1 else None


def lies_teil(pfad, name, versatz, n):
    if not teil(pfad, name):
        raise Abbruch(f"{pfad}: keine (eindeutige) Partition {name}")
    at = teil(pfad, name)[0]
    with open(pfad, "rb") as f:
        f.seek(at + versatz)
        return f.read(n)


def fat(z, *werkzeug, stick=False):
    """mtools auf ULTAR-EFI der Zielplatte (oder ULTAR-PRUEF/ULTAR-INSTALL des Sticks: `stick` = Name)."""
    ziel, stickpfad = waechter(z, stick=bool(stick))
    pfad, name = (stickpfad, stick) if stick else (ziel, "ULTAR-EFI")
    if not teil(pfad, name):
        raise Abbruch(f"{pfad}: keine Partition {name}")
    at = teil(pfad, name)[0]
    return lauf(werkzeug[0], "-i", f"{pfad}@@{at}", *werkzeug[1:])


# --- Startkette ------------------------------------------------------------------------------------------------------

def kernfassung(pfad, name):
    """Rollback-Nummer im Startbild-Trailer (UKS2) hinter dem Kern der Partition; None ohne."""
    if not teil(pfad, name):
        return None
    at, n, _ = teil(pfad, name)
    with open(pfad, "rb") as f:
        f.seek(at)
        k = f.read(65536)
        if k[:2] != b"MZ":
            return None
        pe = struct.unpack_from("<I", k, 0x3C)[0]
        if k[pe:pe + 4] != b"PE\0\0":
            return None
        teile, opt = struct.unpack_from("<H", k, pe + 6)[0], struct.unpack_from("<H", k, pe + 20)[0]
        o = pe + 24
        ende = struct.unpack_from("<I", k, o + 60)[0]
        if opt >= 112 + 5 * 8:
            a, b = struct.unpack_from("<II", k, o + 112 + 4 * 8)
            ende = max(ende, a + b)
        for i in range(teile):
            b, a = struct.unpack_from("<II", k, o + opt + i * 40 + 16)
            ende = max(ende, a + b if b else 0)
        if ende + 256 > n:
            return None
        f.seek(at + ende)
        t = f.read(256)
    if t[:4] != b"UKS2" or t[4] != 1 or struct.unpack_from("<Q", t, 8)[0] != ende:
        return None
    return struct.unpack_from("<Q", t, 16)[0]


def slottabelle(pfad):
    beste = None
    if not teil(pfad, "ULTAR-BOOTCTL"):
        return None
    for v in (0, 32768):
        t = lies_teil(pfad, "ULTAR-BOOTCTL", v, 64)
        if t[:5] == b"USLT\x01" and zlib.crc32(t[:60]) == struct.unpack_from("<I", t, 60)[0]:
            s = {"standard": "ab"[t[5]], "probe": None if t[6] == 0xFF else ["ab"[t[6]], t[7]],
                 "a": t[8], "b": t[9], "folge": struct.unpack_from("<I", t, 12)[0]}
            if beste is None or s["folge"] > beste["folge"]:
                beste = s
    return beste


def eigene_eintraege(text):
    """(ganze Startreihenfolge, davon die nicht von der Firmware angelegten) aus `efibootmgr -v`. Die Firmware (AMI) hängt an
    ihre automatischen Einträge die Kennung 0000424f; sie kommen und gehen mit jeder startbaren Partition."""
    folge = re.search(r"^BootOrder: (\S+)", text, re.M).group(1)
    auto = set(re.findall(r"^Boot([0-9A-F]{4})\*? .*0000424f$", text, re.M))
    return folge, ",".join(e for e in folge.split(",") if e not in auto)


def pruefe_startfolge(z, text):
    """Ubuntu zuerst, von Hand gesetzte Einträge unverändert; nur Einträge der Firmware dürfen dazukommen oder fehlen."""
    folge, eigene = eigene_eintraege(text)
    if "eigene" in z:
        soll = z["eigene"]
    else:  # Lauf von vor dieser Prüfung: was fehlt, lässt sich nicht mehr einordnen, also gilt es als von Hand gesetzt
        firmware = set(folge.split(",")) - set(eigene.split(","))
        soll = ",".join(e for e in z["bootorder"].split(",") if e not in firmware)
    if folge.split(",")[0] != z["bootorder"].split(",")[0] or eigene != soll:
        raise Abbruch(f"BootOrder ist {folge} (eigene Einträge {eigene}), am Anfang war sie {z['bootorder']} (eigene {soll})")
    z["eigene"] = soll
    return folge


def eintrag_setzen(z, pfad, nummer):
    """Einmaliger Start (BootNext) der Partition `nummer` von `pfad`; die Startreihenfolge bleibt, Ubuntu zuerst."""
    if TROCKEN:
        protokoll(f"TROCKEN BootNext -> {os.path.basename(pfad)} Partition {nummer}")
        return
    eintrag_loeschen()
    folge = pruefe_startfolge(z, lauf("efibootmgr", "-v"))
    lauf("efibootmgr", "-q", "-c", "-d", pfad, "-p", str(nummer), "-L", EINTRAG, "-l", "\\EFI\\BOOT\\BOOTX64.EFI")
    lauf("efibootmgr", "-q", "-o", folge)
    text = lauf("efibootmgr")
    neu = re.findall(r"^Boot([0-9A-F]{4})\*? " + EINTRAG, text, re.M)
    if len(neu) != 1 or re.search(r"^BootOrder: (\S+)", text, re.M).group(1) != folge:
        eintrag_loeschen()
        raise Abbruch("Starteintrag oder Startreihenfolge nicht wie erwartet; Eintrag wieder entfernt")
    lauf("efibootmgr", "-q", "-n", neu[0])
    if not re.search(rf"^BootNext: {neu[0]}", lauf("efibootmgr"), re.M):
        eintrag_loeschen()
        raise Abbruch("BootNext nicht gesetzt")
    protokoll(f"BootNext Boot{neu[0]} ({pfad} Partition {nummer}), BootOrder unverändert {folge}")


def eintrag_loeschen():
    if TROCKEN:
        return
    for n in re.findall(r"^Boot([0-9A-F]{4})\*? " + EINTRAG, lauf("efibootmgr"), re.M):
        lauf("efibootmgr", "-q", "-b", n, "-B")
    lauf("efibootmgr", "-q", "-N", ok=False)


# --- TPM (nur Lesebefehle, keiner davon kostet einen PIN-Versuch) --------------------------------------------------------

def tpm_lesen():
    """{"untergrenze", "sperrzaehler", "sperre_ab"} – None, wo nichts zu lesen ist."""
    out = {"untergrenze": None, "sperrzaehler": None, "sperre_ab": None}
    try:
        with tpmnv.Tpm(os.path.join(TROCKEN, "tpm")) if TROCKEN else tpmnv.Device() as t:
            f = t.floor()
            out["untergrenze"] = f and f["floor"]
            for name, eigenschaft in (("sperrzaehler", 0x20E), ("sperre_ab", 0x20F)):
                rc, r = t.send(struct.pack(">HIIIII", 0x8001, 22, 0x17A, 6, eigenschaft, 1))
                if rc == 0 and len(r) >= 27 and struct.unpack_from(">I", r, 19)[0] == eigenschaft:
                    out[name] = struct.unpack_from(">I", r, 23)[0]
    except (OSError, tpmnv.TpmError) as e:
        out["fehler"] = str(e)
    return out


def zustand(z):
    """Was vor und nach jeder Phase ins Protokoll kommt."""
    ziel, stick = waechter(z)
    d = {"zielplatte": ziel, "kern_a": kernfassung(ziel, "ultar-kernel-a"), "kern_b": kernfassung(ziel, "ultar-kernel-b"),
         "tabelle": slottabelle(ziel), "tpm": tpm_lesen()}
    if not TROCKEN:
        dmi = "/sys/class/dmi/id/"
        d["geraet"] = open(dmi + "product_name").read().strip()
        d["firmware"] = f"{open(dmi + 'bios_version').read().strip()} ({open(dmi + 'bios_date').read().strip()})"
        sb = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"
        d["secure_boot"] = open(sb, "rb").read()[-1] if os.path.exists(sb) else None
        d["bootorder"] = re.search(r"^BootOrder: (\S+)", lauf("efibootmgr"), re.M).group(1)
        d["linux"] = os.uname().release
    return d
