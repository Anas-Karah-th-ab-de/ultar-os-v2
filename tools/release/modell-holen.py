#!/usr/bin/env python3
"""Holt die Dateien eines Modellpakets von Hugging Face und schneidet sie zum Paket (OFFEN-PLAN 5.14d,
docs/archiv/integration/delivery.md "Model packs"). Nur Standardbibliothek; signiert nichts.

  modell-holen.py holen <id>.quelle.toml <arbeitsordner> <ziel>
        jede Datei der Quelle in genau der festgehaltenen Fassung laden (setzt nach einem Abbruch fort), Groesse und
        SHA-256 gegen die Quelle, Lizenz gegen die Angabe des Anbieters und des Modells selbst (GGUF general.license)
        pruefen, dann `ultar-modelpack make`: <ziel>/<id>.modelpack.toml und die Teile <sha256>
  modell-holen.py festlegen <id>.quelle.toml
        fragt fuer jede Datei Fassung (Commit), Groesse und SHA-256 beim Anbieter ab und schreibt sie in die Quelle –
        einmal, von Hand, vor dem Pull Request; danach zaehlt nur, was im Repo steht

Quelle (tools/release/models/<id>.quelle.toml):
  id, tier, version, ram_mb, gpu (optional, "vulkan"), part_mb (optional), [name] ar/en/de und je Datei [[datei]] mit
  role, repo ("wer/was"), path, licence, dazu von `festlegen`: revision, size, sha256

Erlaubt sind nur Apache-2.0 und MIT. Umgebung: ULTAR_MODELLQUELLE (Standard https://huggingface.co; http nur auf diesem
Rechner, fuer Tests), ULTAR_MODELPACK (Standard ultar-modelpack), ULTAR_MODELL_MAX_GB (Standard 12: was auf einem
Runner von GitHub samt Teilen Platz hat; groessere Pakete gehen mit model-stick.sh auf den Stick).
"""
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request

BASE = os.environ.get("ULTAR_MODELLQUELLE", "https://huggingface.co").rstrip("/")
LIZENZEN = {"apache-2.0": "Apache-2.0", "mit": "MIT"}
REPO = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,95}/[A-Za-z0-9][A-Za-z0-9._-]{0,95}$")
PFAD = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$")
VERSUCHE = 5


def die(msg):
    sys.exit(f"MODELL-HOLEN: FEHLER ({msg})")


def erlaubt(url):
    u = urllib.parse.urlsplit(url)
    return u.scheme == "https" or (u.scheme == "http" and u.hostname == "127.0.0.1")


class NurVerschluesselt(urllib.request.HTTPRedirectHandler):
    """Der Anbieter leitet auf seinen Speicher um: nur verschluesselt."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not erlaubt(newurl):
            raise urllib.error.HTTPError(newurl, code, "Umleitung auf eine unverschluesselte Adresse", headers, fp)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = urllib.request.build_opener(NurVerschluesselt)


def frage(pfad, headers=None):
    return OPENER.open(urllib.request.Request(BASE + pfad, headers={"User-Agent": "ultar-modelle", **(headers or {})}), timeout=60)


def lies_quelle(datei):
    with open(datei, "rb") as f:
        q = tomllib.load(f)
    if os.path.basename(datei) != q.get("id", "") + ".quelle.toml" or not re.match(r"^[a-z0-9][a-z0-9._-]{0,63}$", q["id"]):
        die(f"{datei}: id und Dateiname")
    for k in ("tier", "version", "ram_mb"):
        if k not in q:
            die(f"{datei}: {k} fehlt")
    if not {"ar", "en", "de"} <= set(q.get("name", {})):
        die(f"{datei}: [name] ar, en, de")
    if not q.get("datei"):
        die(f"{datei}: keine [[datei]]")
    for d in q["datei"]:
        if not REPO.match(d.get("repo", "")) or not PFAD.match(d.get("path", "")) or ".." in d["path"]:
            die(f"{datei}: repo/path {d.get('repo')} {d.get('path')}")
        if d.get("licence") not in LIZENZEN.values():
            die(f"{d['path']}: Lizenz {d.get('licence')!r} nicht erlaubt (nur Apache-2.0, MIT)")
    return q


def fest(d):
    if not re.match(r"^[0-9a-f]{40}$", d.get("revision", "")) or not re.match(r"^[0-9a-f]{64}$", d.get("sha256", "")) \
            or not isinstance(d.get("size"), int) or d["size"] <= 0:
        die(f"{d['path']}: revision, size, sha256 fehlen (modell-holen.py festlegen)")


def angaben(repo, revision):
    with frage(f"/api/models/{repo}/revision/{revision}?blobs=true") as r:
        return json.load(r)


def lizenz_beim_anbieter(repo, doc):
    karte = (doc.get("cardData") or {}).get("license")
    marken = [t[len("license:"):] for t in doc.get("tags", []) if t.startswith("license:")]
    alle = {str(x).lower() for x in ([karte] if isinstance(karte, str) else karte or []) + marken}
    if len(alle) != 1:
        die(f"{repo}: Lizenz beim Anbieter nicht eindeutig ({', '.join(sorted(alle)) or 'keine'})")
    return alle.pop()


def pruefe_lizenz(d, doc):
    dort = lizenz_beim_anbieter(d["repo"], doc)
    if LIZENZEN.get(dort) != d["licence"]:
        die(f"{d['repo']}: Lizenz beim Anbieter {dort!r}, in der Quelle {d['licence']!r}")


def gguf_text(pfad, feld):
    """Ein Textfeld aus den Metadaten einer GGUF-Datei (None: keine GGUF-Datei oder kein solches Feld)."""
    breite = {0: 1, 1: 1, 2: 2, 3: 2, 4: 4, 5: 4, 6: 4, 7: 1, 10: 8, 11: 8, 12: 8}
    with open(pfad, "rb") as f:
        def zahl(fmt):
            return struct.unpack(fmt, f.read(struct.calcsize(fmt)))[0]

        def text():
            n = zahl("<Q")
            if n > 1 << 26:
                raise ValueError("Textlaenge")
            return f.read(n)
        if f.read(4) != b"GGUF":
            return None
        try:
            zahl("<I"), zahl("<Q")
            for _ in range(zahl("<Q")):
                name, art = text().decode("utf-8", "replace"), zahl("<I")
                if art == 8:
                    wert = text()
                    if name == feld:
                        return wert.decode("utf-8", "replace")
                elif art == 9:
                    teil, n = zahl("<I"), zahl("<Q")
                    if teil == 8:
                        for _ in range(n):
                            text()
                    else:
                        f.seek(breite[teil] * n, 1)
                else:
                    f.seek(breite[art], 1)
        except (struct.error, KeyError, ValueError):
            die(f"{os.path.basename(pfad)}: GGUF-Metadaten unlesbar")
    return None


def summe(pfad):
    h = hashlib.sha256()
    with open(pfad, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def lade(d, ziel):
    """Laedt eine Datei; ein Abbruch setzt dort fort, wo er war."""
    teil, ohne = ziel + ".part", 0
    url = f"/{d['repo']}/resolve/{d['revision']}/{urllib.parse.quote(d['path'])}"
    while True:
        da = os.path.getsize(teil) if os.path.exists(teil) else 0
        if da >= d["size"]:
            break
        grund = "endete zu frueh"
        try:
            with frage(url, {"Range": f"bytes={da}-"} if da else None) as r, \
                    open(teil, "ab" if da and r.status == 206 else "wb") as w:
                while True:
                    block = r.read(1 << 20)
                    if not block:
                        break
                    w.write(block)
                    if w.tell() > d["size"]:
                        die(f"{d['path']}: groesser als festgehalten")
        except urllib.error.HTTPError as e:
            if e.code in (401, 403, 404, 416):
                die(f"{d['path']}: HTTP {e.code}")
            grund = f"HTTP {e.code}"
        except OSError as e:
            grund = str(e)
        weiter = os.path.exists(teil) and os.path.getsize(teil) > da
        ohne = 0 if weiter else ohne + 1
        if ohne >= VERSUCHE:
            die(f"{d['path']}: {grund} (nach {VERSUCHE} Versuchen ohne Fortschritt)")
        if ohne:
            time.sleep(float(os.environ.get("ULTAR_MODELL_PAUSE", "3")) * ohne)
    if os.path.getsize(teil) != d["size"] or summe(teil) != d["sha256"]:
        os.remove(teil)
        die(f"{d['path']}: SHA-256 oder Groesse nicht die festgehaltene")
    os.replace(teil, ziel)


def holen(quelle, arbeit, ziel):
    q = lies_quelle(quelle)
    for d in q["datei"]:
        fest(d)
    grenze = float(os.environ.get("ULTAR_MODELL_MAX_GB", "12"))
    gesamt = sum(d["size"] for d in q["datei"])
    if gesamt > grenze * 1e9:
        die(f"{q['id']}: {gesamt / 1e9:.1f} GB, erlaubt {grenze:g} – dieses Paket mit model-stick.sh auf den Stick")
    if os.path.isdir(ziel) and os.listdir(ziel):
        die(f"{ziel} ist nicht leer")
    os.makedirs(arbeit, exist_ok=True)
    aufruf = [os.environ.get("ULTAR_MODELPACK", "ultar-modelpack"), "make", ziel, "--id", q["id"], "--tier", q["tier"],
              "--version", str(q["version"]), "--ram-mb", str(q["ram_mb"])]
    aufruf += ["--gpu", q["gpu"]] if q.get("gpu") else []
    aufruf += ["--part-mb", str(q["part_mb"])] if q.get("part_mb") else []
    for s in ("ar", "en", "de"):
        aufruf += [f"--name-{s}", q["name"][s]]
    for d in q["datei"]:
        pruefe_lizenz(d, angaben(d["repo"], d["revision"]))
        lokal = os.path.join(arbeit, os.path.basename(d["path"]))
        if not (os.path.exists(lokal) and os.path.getsize(lokal) == d["size"] and summe(lokal) == d["sha256"]):
            lade(d, lokal)
        im_modell = gguf_text(lokal, "general.license")
        if im_modell and LIZENZEN.get(im_modell.lower()) != d["licence"]:
            die(f"{d['path']}: im Modell steht die Lizenz {im_modell!r}, in der Quelle {d['licence']!r}")
        print(f"MODELL-HOLEN: {d['path']} {d['size']} Byte, {d['licence']}", flush=True)
        aufruf += ["--file", f"{d['role']}={lokal}={d['licence']}"]
    r = subprocess.run(aufruf, stdout=subprocess.PIPE, text=True)
    if r.returncode != 0:
        die("ultar-modelpack make")
    print(f"MODELL-HOLEN: OK {q['id']} {q['version']}: {gesamt} Byte, {len(os.listdir(ziel)) - 1} Teile")


def festlegen(quelle):
    q = lies_quelle(quelle)
    with open(quelle, encoding="utf-8") as f:
        kopf, *bloecke = re.split(r"(?m)^(?=\[\[datei\]\])", f.read())
    if len(bloecke) != len(q["datei"]):
        die(f"{quelle}: [[datei]] nicht am Zeilenanfang")
    for i, d in enumerate(q["datei"]):
        doc = angaben(d["repo"], d.get("revision") or "main")
        pruefe_lizenz(d, doc)
        eintrag = next((s for s in doc.get("siblings", []) if s.get("rfilename") == d["path"]), None)
        if not eintrag or not (eintrag.get("lfs") or {}).get("sha256"):
            die(f"{d['repo']}: {d['path']} fehlt dort oder hat keine SHA-256")
        neu = {"revision": f'"{doc["sha"]}"', "size": eintrag["size"], "sha256": f'"{eintrag["lfs"]["sha256"]}"'}
        zeilen = [z for z in bloecke[i].rstrip("\n").split("\n") if not re.match(r"^(revision|size|sha256)\s*=", z)]
        bloecke[i] = "\n".join([zeilen[0]] + [z for z in zeilen[1:] if z] + [f"{k} = {v}" for k, v in neu.items()]) + "\n\n"
        fest(d | {"revision": doc["sha"], "size": eintrag["size"], "sha256": eintrag["lfs"]["sha256"]})
    with open(quelle + ".part", "w", encoding="utf-8") as f:
        f.write((kopf + "".join(bloecke)).rstrip("\n") + "\n")
    lies = tomllib.loads(open(quelle + ".part", encoding="utf-8").read())
    if len(lies["datei"]) != len(q["datei"]):
        die("die Quelle waere danach unlesbar")
    os.replace(quelle + ".part", quelle)
    print(f"MODELL-HOLEN: OK {q['id']} festgelegt ({sum(d['size'] for d in lies['datei'])} Byte)")


def main(a):
    if not erlaubt(BASE):
        die("ULTAR_MODELLQUELLE: nur https")
    try:
        if len(a) == 4 and a[0] == "holen":
            return holen(*a[1:])
        if len(a) == 2 and a[0] == "festlegen":
            return festlegen(a[1])
    except (urllib.error.URLError, json.JSONDecodeError, tomllib.TOMLDecodeError) as e:
        die(str(e))
    sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
