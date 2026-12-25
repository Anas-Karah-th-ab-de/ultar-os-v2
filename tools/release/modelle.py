#!/usr/bin/env python3
"""Die drei Schritte der Modellpakete, die nur der Inhaber gehen kann, je ein Befehl (OFFEN-PLAN 5.14a, 5.14d;
docs/archiv/integration/delivery.md "Model packs", docs/archiv/integration/ultar-modeld.md). Nur Standardbibliothek; signiert nichts,
veroeffentlicht nichts.

  modelle.py quellen [klein] [standard]
        schreibt tools/release/models/<id>.quelle.toml fuer die beiden Stufen ohne Grafikeinheit und haelt Fassung,
        Groesse und SHA-256 jeder Datei beim Anbieter fest (modell-holen.py festlegen). Danach: ansehen, einchecken, dann
        Actions -> "Delivery" -> kind models. Vorhandene Quellen bleiben, wie sie sind.
  modelle.py probe <https-adresse> [--trusted ORDNER]
        prueft, ob ein Server ausliefert, was ein Geraet braucht: ultar-models/packs.txt, je Paket Manifest und .sig (mit
        --trusted auch die Unterschrift), jeder Teil in der Groesse des Manifests, Fortsetzen mit Range, keine Umleitung.
        Laedt je Teil nur die letzten Bytes.
  modelle.py an <https-adresse> [--trusted ORDNER]
        dieselbe Probe; besteht sie, bekommt der Dienst ultar-modeld Netz und Adresse (rootfs/etc/ultar/services/modeld.toml
        und seinen Eintrag in der Pruefung der Dienstdateien). Einchecken bleibt Sache des Inhabers: ein neues Recht.
  modelle.py aus
        nimmt beides zurueck.

Adresse: der Ordner, unter dem ultar-models/ liegt. http nur auf diesem Rechner (Tests). ULTAR_MODELPACK: das Werkzeug fuer
die Unterschrift (Standard ultar-modelpack).
"""
import os
import re
import subprocess
import sys
import tempfile
import tomllib
import urllib.error
import urllib.parse
import urllib.request

WURZEL = os.environ.get("ULTAR_WURZEL") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
DIENST = os.path.join(WURZEL, "rootfs/etc/ultar/services/modeld.toml")
LISTE = os.path.join(WURZEL, "system/core/ultar-init/tests/shipped_services.rs")
QUELLEN = os.path.join(WURZEL, "tools/release/models")
NAME = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}\.modelpack\.toml$")
TEIL = re.compile(r"^[0-9a-f]{64}$")
GRUND = "fetches signed model packs from the store server"
# Stufe: Kennung, Speicher in MB (wie das Geraet ihn meldet: "4 GB" sind rund 3800), Namen, Dateien (Rolle, Ablage beim Anbieter,
# Datei, Lizenz). Beide rechnen ohne Grafikeinheit und sind mit den Anfragen des Helfers gemessen (docs/technik/helfer.md,
# "Welches Modell"); die Stufe gross hat ihr Manifest schon (tools/release/models).
STUFEN = {
    "klein": ("klein-qwen3-1.7b", 3500, ("المساعد المحلي: Qwen3 1.7B مع التعرف على الكلام", "Local assistant: Qwen3 1.7B with speech recognition",
                                       "Lokaler Helfer: Qwen3 1.7B mit Spracherkennung"),
              [("chat", "unsloth/Qwen3-1.7B-GGUF", "Qwen3-1.7B-Q4_K_M.gguf", "Apache-2.0"), ("stt", "ggerganov/whisper.cpp", "ggml-base.bin", "MIT")]),
    "standard": ("standard-ministral-3-3b", 7000, ("المساعد المحلي: Ministral 3 3B مع التعرف على الكلام", "Local assistant: Ministral 3 3B with speech recognition",
                                                  "Lokaler Helfer: Ministral 3 3B mit Spracherkennung"),
                 [("chat", "mistralai/Ministral-3-3B-Reasoning-2512-GGUF", "Ministral-3-3B-Reasoning-2512-Q4_K_M.gguf", "Apache-2.0"),
                  ("stt", "ggerganov/whisper.cpp", "ggml-small.bin", "MIT")]),
}


def die(msg):
    sys.exit(f"MODELLE: FEHLER ({msg})")


class KeineUmleitung(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


OPENER = urllib.request.build_opener(KeineUmleitung)


def adresse(text):
    u = urllib.parse.urlsplit(text)
    if not (u.scheme == "https" and u.hostname or u.scheme == "http" and u.hostname == "127.0.0.1") or u.query or u.fragment or u.username:
        die(f"{text}: nur eine https-Adresse ohne Anmeldung und Parameter")
    return text.rstrip("/")


def hole(url, ab=None, hoechstens=1 << 20):
    """(Status, Kopfzeilen, Bytes); mit `ab` ab diesem Byte."""
    r = urllib.request.Request(url, headers={"User-Agent": "ultar-modelle"} | ({} if ab is None else {"Range": f"bytes={ab}-"}))
    try:
        with OPENER.open(r, timeout=30) as a:
            return a.status, a.headers, a.read(hoechstens)
    except urllib.error.HTTPError as e:
        return e.code, e.headers, b""
    except (urllib.error.URLError, OSError) as e:
        die(f"{url}: {e}")


def datei(url):
    status, _, body = hole(url)
    if status != 200:
        die(f"{url}: Antwort {status}, erwartet 200" + (" (Umleitungen folgt das Geraet nicht)" if status in (301, 302, 303, 307, 308) else ""))
    return body


def unterschrift(name, manifest, sig, trusted):
    werkzeug = os.environ.get("ULTAR_MODELPACK", "ultar-modelpack")
    with tempfile.TemporaryDirectory() as t:
        pfad = os.path.join(t, name)
        for p, b in ((pfad, manifest), (pfad + ".sig", sig)):
            with open(p, "wb") as f:
                f.write(b)
        try:
            gut = subprocess.run([werkzeug, "verify", pfad, "--trusted", trusted], capture_output=True, text=True).returncode == 0
        except FileNotFoundError:
            die(f"{werkzeug} fehlt (cargo build --release -p ultar-modelpack)")
    if not gut:
        die(f"{name}: keine Unterschrift eines Schluessels aus {trusted}")


def teile(name, manifest):
    try:
        m = tomllib.loads(manifest.decode())
        if m["format"] != "ultar-modelpack-v1" or m["id"] + ".modelpack.toml" != name:
            die(f"{name}: anderes Format oder andere Kennung")
        for f in m["file"]:
            rest = f["size"]
            for t in f["parts"]:
                if not TEIL.match(t) or rest <= 0:
                    die(f"{name}: Teile von {f['name']}")
                yield t, min(rest, m["part_size"])
                rest -= m["part_size"]
            if rest > 0:
                die(f"{name}: {f['name']} ist groesser als seine Teile")
    except (KeyError, TypeError, UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        die(f"{name}: kein Manifest ({e!r})")


def probe(server, trusted):
    ordner = server + "/ultar-models/"
    namen = [z.strip() for z in datei(ordner + "packs.txt").decode("utf-8", "replace").splitlines() if z.strip()]
    if not namen:
        die("packs.txt nennt kein Paket")
    zahl = 0
    for name in namen:
        if not NAME.match(name):
            die(f"packs.txt: {name[:80]!r} ist kein Name eines Manifests")
        manifest, sig = datei(ordner + name), datei(ordner + name + ".sig")
        if trusted:
            unterschrift(name, manifest, sig, trusted)
        for teil, groesse in dict(teile(name, manifest)).items():
            ab = max(groesse - 16, 0)
            status, kopf, body = hole(ordner + teil, ab)
            bereich = f"bytes {ab}-{groesse - 1}/{groesse}"
            if status != 206 or (kopf.get("Content-Range") or "") != bereich or len(body) != groesse - ab:
                die(f"{name}: Teil {teil[:12]}…: Antwort {status}, Content-Range {kopf.get('Content-Range')!r}, {len(body)} Byte; "
                    f"erwartet 206, {bereich!r} – ohne das setzt kein Geraet einen Abbruch fort")
            zahl += 1
        print(f"  {name}: ok" + ("" if trusted else " (Unterschrift nicht geprueft, --trusted fehlt)"))
    print(f"MODELLE: OK {len(namen)} Paket(e), {zahl} Teil(e) unter {server}")


def ersetze(pfad, *paare):
    with open(pfad, encoding="utf-8") as f:
        s = f.read()
    for alt, neu in paare:
        s, n = re.subn(alt, neu, s)
        if n != 1:
            die(f"{pfad}: Stelle nicht (oder mehrfach) gefunden: {alt}")
    with open(pfad, "w", encoding="utf-8") as f:
        f.write(s)


def ist_an():
    with open(DIENST, encoding="utf-8") as f:
        return "--server" in f.read()


def zaehle(um):
    return r'(const NETWORK_KEPT: \[\(&str, &str\); )(\d+)(\] = \[\n)', lambda m: f"{m[1]}{int(m[2]) + um}{m[3]}"


def an(server):
    if ist_an():
        die("der Dienst hat schon eine Adresse (erst: modelle.py aus)")
    alt, neu = zaehle(1)
    ersetze(LISTE, (alt, lambda m: neu(m) + f'    ("modeld", "{GRUND}"),\n'))
    ersetze(DIENST, (r'(    "--models", "/data/ultar/models",\n)', lambda m: m[1] + f'    "--server", "{server}",\n'),
            (r'(?m)^netz = "aus"$', 'netz = "an"'))
    print(f"MODELLE: AN – ultar-modeld fragt {server}. Ansehen (git diff), dann: cargo test -p ultar-init --test shipped_services")


def aus():
    if not ist_an():
        die("der Dienst hat keine Adresse")
    alt, neu = zaehle(-1)
    ersetze(LISTE, (alt, neu), (re.escape(f'    ("modeld", "{GRUND}"),\n'), ""))
    ersetze(DIENST, (r'    "--server", "[^"]*",\n', ""), (r'(?m)^netz = "an"$', 'netz = "aus"'))
    print("MODELLE: AUS")


def quellen(stufen):
    for stufe in stufen or STUFEN:
        if stufe not in STUFEN:
            die(f"Stufe {stufe}: {', '.join(STUFEN)}")
        kennung, ram, namen, dateien = STUFEN[stufe]
        pfad = os.path.join(QUELLEN, f"{kennung}.quelle.toml")
        if not os.path.exists(pfad):
            kopf = f'id = "{kennung}"\ntier = "{stufe}"\nversion = "1"\nram_mb = {ram}\n[name]\n'
            kopf += "".join(f'{s} = "{n}"\n' for s, n in zip(("ar", "en", "de"), namen))
            kopf += "".join(f'\n[[datei]]\nrole = "{r}"\nrepo = "{a}"\npath = "{d}"\nlicence = "{li}"\n' for r, a, d, li in dateien)
            with open(pfad, "w", encoding="utf-8") as f:
                f.write(kopf)
        holen = os.path.join(os.path.dirname(os.path.abspath(__file__)), "modell-holen.py")
        if subprocess.run([sys.executable, "-I", holen, "festlegen", pfad]).returncode:
            die(f"{kennung}: nicht festgelegt (oben der Grund)")
    print("MODELLE: OK – ansehen (git diff tools/release/models), einchecken, dann Actions -> Delivery -> kind models")


def main(a):
    trusted = None
    if "--trusted" in a:
        i = a.index("--trusted")
        trusted, a = (a[i + 1] if i + 1 < len(a) else die("--trusted ORDNER")), a[:i] + a[i + 2:]
    if a[:1] == ["quellen"]:
        return quellen(a[1:])
    if a == ["aus"]:
        return aus()
    if len(a) == 2 and a[0] in ("probe", "an"):
        server = adresse(a[1])
        probe(server, trusted)
        return an(server) if a[0] == "an" else None
    sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
