#!/usr/bin/env python3
"""Checks a delivery of Ultar OS on the recipient's computer (docs/archiv/integration/release.md "Integrity check for recipients").
One file, Python 3.9 or newer and ssh-keygen, no network.

  pruefe-lieferung.py <folder> --signierer <ultar-allowed-signers> [--fingerabdruck SHA256:…] [--commit <sha>] [--teil]
  pruefe-lieferung.py <package.uap> --signierer <ultar-allowed-signers> [--fingerabdruck …] [--commit …]

  <package.uap>     one store package alone (since 2026-12-24), whichever delivery it came with; beside it its own evidence
                    nachweise--<stem>.provenance.json, nachweise--<stem>.cdx.json, each with .sig, and an area's archive

  <folder>          the files of one delivery as downloaded, with nachweise--ultar-provenance.json and its .sig
  --signierer       the release key; compare its fingerprint with the one you got on another way (letter, phone, contract):
  --fingerabdruck   then this tool refuses any other key
  --commit          the source commit you expect
  --teil            files of the delivery may be missing in the folder (only the image was downloaded); a file that is
                    there and not in the evidence is refused all the same

Checked: the release key signed the provenance and every SBOM; every file is the one the provenance names; nothing else lies
there; the SBOM belongs to it (a package's: it was made from the very payload inside); the delivery's own index, when
present, names the same files; every .sig of an installation medium. Last line: "LIEFERUNG: ALLES OK" (exit 0) or "LIEFERUNG: FEHLER" (exit 1).
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tarfile

WHO, NAMESPACE = "release@ultar.code-craft.tech", "ultar-release"
PREFIX = "nachweise--"
PROVENANCE, SBOM, INDEX = PREFIX + "ultar-provenance.json", PREFIX + "ultar-sbom.cdx.json", "ultar-delivery.json"


class Bad(Exception):
    pass


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for part in iter(lambda: f.read(1 << 20), b""):
            h.update(part)
    return h.hexdigest()


def keys(signers):
    """The fingerprints of the release key's lines; other lines of the file are no release keys."""
    out = []
    with open(signers, encoding="utf-8") as f:
        for line in f:
            m = re.search(r"(ssh-ed25519 [A-Za-z0-9+/=]+)", line)
            if m and line.split()[0] == WHO:
                r = subprocess.run(["ssh-keygen", "-lf", "-"], input=m[1] + "\n", capture_output=True, text=True)
                out += r.stdout.split()[1:2]
    return out


def signed(path, signers):
    if not os.path.isfile(path + ".sig"):
        raise Bad(f"{os.path.basename(path)}: keine Unterschrift (.sig)")
    with open(path, "rb") as f:
        r = subprocess.run(["ssh-keygen", "-Y", "verify", "-f", signers, "-I", WHO, "-n", NAMESPACE, "-s", path + ".sig"],
                           stdin=f, capture_output=True)
    if r.returncode != 0:
        raise Bad(f"{os.path.basename(path)}: Unterschrift gilt nicht")


def release_key(signers, fingerprint):
    have = keys(signers)
    if not have:
        raise Bad(f"kein Freigabeschluessel fuer {WHO} in {signers}")
    if fingerprint and have != [fingerprint]:
        raise Bad(f"Fingerabdruck {' '.join(have)} statt {fingerprint}")
    print("Freigabeschluessel:", " ".join(have), "(stimmt)" if fingerprint else "- mit dem auf anderem Weg erhaltenen vergleichen")


def statement(folder, name, signers, commit):
    """(document, {file: digest}, source commit) of a signed provenance."""
    if not os.path.isfile(os.path.join(folder, name)):
        raise Bad(f"{name} fehlt")
    signed(os.path.join(folder, name), signers)
    with open(os.path.join(folder, name), encoding="utf-8") as f:
        doc = json.load(f)
    if doc.get("_type") != "https://in-toto.io/Statement/v1" or doc.get("predicateType") != "https://slsa.dev/provenance/v1":
        raise Bad("keine SLSA-Herkunft")
    source = doc["predicate"]["buildDefinition"]["resolvedDependencies"][0]["digest"]["gitCommit"]
    if commit and source != commit:
        raise Bad(f"gebaut aus {source}, erwartet {commit}")
    return doc, {s["name"]: s["digest"]["sha256"] for s in doc["subject"]}, source


def package(path, signers, commit=None):
    """One store package with its own evidence, without the rest of its delivery."""
    folder, name = os.path.split(os.path.abspath(path))
    stem = name.removesuffix(".uap")
    sbom, archive = f"{PREFIX}{stem}.cdx.json", stem + ".tar.gz"
    doc, want, source = statement(folder, f"{PREFIX}{stem}.provenance.json", signers, commit)
    if not {name, sbom} <= set(want) <= {name, sbom, archive}:
        raise Bad(f"die Herkunft ist nicht die von {name}")
    for n in sorted(want):
        if not os.path.isfile(os.path.join(folder, n)):
            raise Bad(f"fehlt: {n}")
        if sha256(os.path.join(folder, n)) != want[n]:
            raise Bad(f"{n}: veraendert")
    signed(os.path.join(folder, sbom), signers)
    with open(os.path.join(folder, sbom), encoding="utf-8") as f:
        bom = json.load(f)
    main = bom["metadata"]["component"]
    if archive not in want:   # an app: the SBOM names the digest of the payload inside
        with tarfile.open(os.path.join(folder, name)) as tar:
            if hashlib.sha256(tar.extractfile("ultar-payload.tar.gz").read()).hexdigest() != main["hashes"][0]["content"]:
                raise Bad(f"{sbom}: andere Nutzlast")
    run = doc["predicate"]["runDetails"]["metadata"]["invocationId"]
    print(f"Paket {main['name']} {main['version']}, Quelle {source}, Bau {run}")
    print(f"Inhalt: {len(bom['components'])} Teile, {len(main.get('components', []))} Dateien ({sbom})")


def check(folder, signers, commit=None, partial=False):
    """The provenance when all is well; raises Bad."""
    names = sorted(os.listdir(folder))
    doc, want, source = statement(folder, PROVENANCE, signers, commit)
    build = doc["predicate"]["buildDefinition"]
    kind = build["externalParameters"]["kind"]
    if SBOM not in want and kind != "models":
        raise Bad("die Herkunft nennt keine SBOM")
    evidence = [n for n in want if n.startswith(PREFIX) and n.endswith(".json")]   # the SBOMs, a package's own provenance
    own = {PROVENANCE, PROVENANCE + ".sig", INDEX} | {n + ".sig" for n in evidence}   # signed or checked by themselves
    for name in names:
        if name not in want and name not in own:
            raise Bad(f"{name}: gehoert nicht zur Lieferung")
    missing = [n for n in want if n not in names]
    if missing and not partial:
        raise Bad("fehlt: " + ", ".join(missing[:5]))
    for name in names:
        if name in want and sha256(os.path.join(folder, name)) != want[name]:
            raise Bad(f"{name}: veraendert")
    for name in evidence:
        if name in names:
            signed(os.path.join(folder, name), signers)
    if kind == "os":
        for name in names:
            if name in want and name + ".sig" in want:
                signed(os.path.join(folder, name), signers)
    if INDEX in names:   # unsigned: must say what the signed provenance says
        with open(os.path.join(folder, INDEX), encoding="utf-8") as f:
            index = json.load(f)
        listed = {e["asset"]: e["sha256"] for e in index["files"].values() if "release" not in e}
        if index.get("tag") != build["internalParameters"]["tag"] or index.get("commit") != source:
            raise Bad(f"{INDEX}: andere Lieferung")
        if {n: d for n, d in listed.items() if n not in own} != want:
            raise Bad(f"{INDEX}: andere Dateien als in der Herkunft")
        older = sorted({e["release"] for e in index["files"].values() if "release" in e})
        if older:
            print("Dateien aus frueheren Lieferungen (mit deren Herkunft pruefen):", ", ".join(older))
    print(f"Lieferung {build['internalParameters']['tag']} ({kind}), Quelle {source}, Bau {doc['predicate']['runDetails']['metadata']['invocationId']}")
    print(f"Dateien: {len([n for n in names if n in want])} geprueft, {len(missing)} nicht im Ordner")
    return doc


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("folder", metavar="folder|package.uap")
    p.add_argument("--signierer", required=True)
    p.add_argument("--fingerabdruck")
    p.add_argument("--commit")
    p.add_argument("--teil", action="store_true")
    a = p.parse_args()
    try:
        release_key(a.signierer, a.fingerabdruck)
        if a.folder.endswith(".uap"):
            package(a.folder, a.signierer, a.commit)
        else:
            check(a.folder, a.signierer, a.commit, a.teil)
    except (Bad, OSError, ValueError, KeyError, IndexError, TypeError, tarfile.TarError) as e:
        print(f"FAIL  {e if isinstance(e, Bad) else type(e).__name__ + ': ' + str(e)}")
        print("LIEFERUNG: FEHLER")
        return 1
    print("LIEFERUNG: ALLES OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
