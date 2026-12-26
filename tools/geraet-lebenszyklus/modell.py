"""Ein Modellpaket auf dem Stick der Geräteprüfung (vorbereiten.py installieren --modell PFAD; OFFEN-PLAN 5.14c): der Installer
wählt es mit `assistant = stick`, der erste Start baut es ein. PFAD ist ein Paket (<kennung>.modelpack.toml und seine Teile oder
der Ordner darüber, system/core/ultar-modelpack) oder eine .gguf-Datei, aus der hier eines wird.

Das Paket bekommt hinter den Partitionen des Stickabbilds eine eigene, ULTAR-MODELLE (FAT32), und wird mit dem Wegwerfschlüssel
des Prüfpakets unterschrieben (paket.sh, modell.pem): Nur die Abbilder dieses Prüfpakets vertrauen ihm. Der Schlüssel des Stores
ist nicht nötig. Zwischenplatz auch nicht: Die Teile gehen aus der Quelle gleich auf den Stick und werden zurückgelesen."""
import base64, hashlib, os, re, subprocess, tempfile

import gemeinsam as g
from gemeinsam import Abbruch, protokoll

PARTITION, ORDNER, ENDUNG = "ULTAR-MODELLE", "ultar-models", ".modelpack.toml"
NAME = re.compile(r"[A-Za-z0-9](?!.*\.\.)[A-Za-z0-9._-]{0,127}")
BLOCK = 1 << 22


def toml(text):
    import tomllib  # erst hier: ohne --modell läuft das Werkzeug auch mit einem Python vor 3.11
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        raise Abbruch(f"Modellpaket: das Etikett ist nicht lesbar: {e}") from None


def stuecke(pfad, versatz, n):
    with open(pfad, "rb") as f:
        f.seek(versatz)
        while n and (b := f.read(min(n, BLOCK))):
            n -= len(b)
            yield b


def zerlegt(pfad, laenge):
    """(SHA-256 der ganzen Datei, [(SHA-256, Datei, Versatz, Bytes)] ihrer Teile)."""
    ganz, teile, n = hashlib.sha256(), [], os.path.getsize(pfad)
    for versatz in range(0, n, laenge):
        h, groesse = hashlib.sha256(), min(laenge, n - versatz)
        for b in stuecke(pfad, versatz, groesse):
            h.update(b)
            ganz.update(b)
        teile.append((h.hexdigest(), pfad, versatz, groesse))
    return ganz.hexdigest(), teile


def paket(manifest, teile):
    """Was die Phasen brauchen; `dateien` und `kennung` merkt sich der Lauf, damit auswerten.py vergleicht."""
    m = toml(manifest)
    dateien = [[d["name"], d["size"], d["sha256"]] for d in m["file"]]
    if not all(NAME.fullmatch(x) for x in [m["id"], *(d[0] for d in dateien)]):
        raise Abbruch(f"Modellpaket: kein schlichter Name: {m['id']} {dateien}")
    return {"kennung": m["id"], "dateien": dateien, "manifest": manifest, "teile": teile}


def aus_gguf(pfad):
    """Ein Paket nur für diesen Stick: Stufe standard, ohne Grafikeinheit, Speicherbedarf nach der Größe der Datei."""
    n, name = os.path.getsize(pfad), os.path.basename(pfad)
    with open(pfad, "rb") as f:
        if f.read(4) != b"GGUF" or not name.endswith(".gguf") or name.startswith("mmproj"):
            raise Abbruch(f"{pfad} ist weder ein Modellpaket noch ein Sprachmodell (.gguf)")
    kennung = re.sub(r"[^a-z0-9]+", "-", os.path.splitext(name)[0].lower()).strip("-")[:60]
    laenge = 1 << 30 if n > 1 << 30 else 64 << 20
    ganz, teile = zerlegt(pfad, laenge)
    return paket(f'''format = "ultar-modelpack-v1"
id = "{kennung}"
tier = "standard"
version = "1"
part_size = {laenge}

[needs]
ram_mb = {(n >> 20) + 1024}

[name]
ar = "{kennung}"
en = "{kennung}"

[[file]]
role = "chat"
name = "{name}"
size = {n}
sha256 = "{ganz}"
licence = "LicenseRef-Pruefung"
parts = [{", ".join(f'"{t[0]}"' for t in teile)}]
''', teile)


def aus_ordner(pfad):
    """Ein fertiges Paket; jedes Teil wird vorher geprüft."""
    if pfad.endswith(ENDUNG):
        manifeste = [pfad]
    else:
        tiefer = os.path.join(pfad, ORDNER)
        ordner = tiefer if os.path.isdir(tiefer) else pfad
        manifeste = [os.path.join(ordner, x) for x in os.listdir(ordner) if x.endswith(ENDUNG)]
    if len(manifeste) != 1:
        raise Abbruch(f"{pfad}: {len(manifeste)} Modellpakete, genau eines erwartet")
    with open(manifeste[0], encoding="utf-8") as f:
        manifest = f.read()
    teile = []
    for soll in [t for d in toml(manifest)["file"] for t in d["parts"]]:
        quelle = os.path.join(os.path.dirname(manifeste[0]), soll)
        if not os.path.isfile(quelle):
            raise Abbruch(f"Modellpaket: das Teil {soll[:16]}… fehlt")
        ist, eines = zerlegt(quelle, max(1, os.path.getsize(quelle)))
        if ist != soll:
            raise Abbruch(f"Modellpaket: das Teil {soll[:16]}… hat eine andere Prüfsumme")
        teile += eines
    return paket(manifest, teile)


def lesen(pfad):
    """Das Paket unter PFAD, geprüft; schreibt nichts."""
    m = aus_ordner(pfad) if os.path.isdir(pfad) or pfad.endswith(ENDUNG) else aus_gguf(pfad)
    protokoll(f"MODELL {m['kennung']}: {len(m['teile'])} Teile, {gigabyte(m)}")
    return m


def groesse(m):
    return sum(d[1] for d in m["dateien"])


def gigabyte(m):
    return f"{groesse(m) / 1e9:.1f} GB".replace(".", ",")


def platz(m):
    """Bytes der Partition: die Teile, dazu 1 % und 64 MiB für das Dateisystem."""
    return ((groesse(m) * 101 // 100 >> 20) + 64) << 20


def sekunden(m):
    """Wie lange der erste Start auf den Einbau wartet: 1 min und 1 min je GB (am G1 8,5 GB in unter 6 min)."""
    return 60 + groesse(m) * 60 // 10**9


def unterschrift(manifest, schluessel):
    """Form: ultar-modelpack, sign.rs."""
    def ssl(*a):
        r = subprocess.run(["openssl", *a], capture_output=True)
        if r.returncode:
            raise Abbruch(f"openssl: {r.stderr.decode(errors='replace').strip()[-200:]}")
        return r.stdout
    oeffentlich = ssl("pkey", "-in", schluessel, "-pubout", "-outform", "DER")[-32:]
    with tempfile.NamedTemporaryFile() as t:
        t.write(f"ultar-modelpack-v1\n{hashlib.sha256(manifest).hexdigest()}\n".encode())
        t.flush()
        s = ssl("pkeyutl", "-sign", "-rawin", "-inkey", schluessel, "-in", t.name)
    return f"{hashlib.sha256(oeffentlich).hexdigest()[:16]}\n{base64.b64encode(s).decode()}".encode()


def mtools(z, at, *werkzeug, eingabe=()):
    """Ein Schreibbefehl auf der neuen Partition; der Wächter läuft unmittelbar davor."""
    _, stick = g.waechter(z, stick=True)
    with tempfile.TemporaryFile() as fehler:
        p = subprocess.Popen([werkzeug[0], "-i", f"{stick}@@{at}", *werkzeug[1:]], stdin=subprocess.PIPE,
                             stdout=subprocess.DEVNULL, stderr=fehler)
        try:
            for b in eingabe:
                p.stdin.write(b)
            p.stdin.close()
        except BrokenPipeError:
            pass  # der Grund steht in seiner Ausgabe
        if p.wait():
            fehler.seek(0)
            raise Abbruch(f"{werkzeug[0]}: {fehler.read().decode(errors='replace').strip()[-300:]}")


def beilegen(z, m):
    """Partition anlegen, formatieren, füllen, zurücklesen."""
    schluessel = os.path.join(z["paket"], "modell.pem")
    if not os.path.exists(schluessel):
        raise Abbruch("das Prüfpaket kennt keinen Schlüssel für Modellpakete (modell.pem): mit diesem paket.sh neu bauen")
    _, stick = g.waechter(z, stick=True)
    n = platz(m)
    at = g.partition_anhaengen(stick, PARTITION, n)
    haufen = 1  # Sektoren je Cluster: so groß wie möglich, aber genug Cluster für FAT32
    while haufen < 64 and n // (1024 * haufen) >= 70000:
        haufen *= 2
    g.lauf("mkfs.vfat", "-I", "-F", "32", "-s", str(haufen), "-n", "ULTAR-KI", "--offset", str(at // 512), stick, str(n >> 10))
    mtools(z, at, "mmd", f"::/{ORDNER}")
    for summe, quelle, versatz, laenge in m["teile"]:
        mtools(z, at, "mcopy", "-o", "-", f"::/{ORDNER}/{summe}", eingabe=stuecke(quelle, versatz, laenge))
    text, name = m["manifest"].encode(), f"::/{ORDNER}/{m['kennung']}{ENDUNG}"
    mtools(z, at, "mcopy", "-o", "-", name, eingabe=[text])
    mtools(z, at, "mcopy", "-o", "-", f"{name}.sig", eingabe=[unterschrift(text, schluessel)])
    if not g.TROCKEN:
        with open(stick, "rb") as f:  # vom Stick lesen, nicht aus dem Speicher
            os.fsync(f.fileno())
            os.posix_fadvise(f.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
    for summe in dict.fromkeys(t[0] for t in m["teile"]):
        h = hashlib.sha256()
        with subprocess.Popen(["mcopy", "-n", "-i", f"{stick}@@{at}", f"::/{ORDNER}/{summe}", "-"], stdout=subprocess.PIPE) as p:
            for b in iter(lambda: p.stdout.read(BLOCK), b""):
                h.update(b)
        if h.hexdigest() != summe:
            raise Abbruch(f"der Stick liest das Teil {summe[:16]}… anders zurück, als es geschrieben wurde")
    protokoll(f"STICK Modellpaket {m['kennung']} auf {PARTITION} geschrieben und zurückgelesen")
