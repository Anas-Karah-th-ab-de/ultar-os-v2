#!/usr/bin/env python3
"""Checks a delivery of Ultar OS on the recipient's computer (docs/archiv/integration/release.md "Integrity check for recipients").
One file, Python 3.9 or newer and ssh-keygen, no network.

  pruefe-lieferung.py <folder> --signierer <ultar-allowed-signers> [--fingerabdruck SHA256:…] [--commit <sha>] [--teil]

  <folder>          the files of one delivery as downloaded, with nachweise--ultar-provenance.json and its .sig
  --signierer       the release key; compare its fingerprint with the one you got on another way (letter, phone, contract):
  --fingerabdruck   then this tool refuses any other key
  --commit          the source commit you expect
  --teil            files of the delivery may be missing in the folder (only the image was downloaded); a file that is
                    there and not in the evidence is refused all the same

Checked: the release key signed the provenance and the SBOM; every file is the one the provenance names; nothing else lies
there; the SBOM belongs to it; the delivery's own index, when present, names the same files; every .sig of an
installation medium. Last line: "LIEFERUNG: ALLES OK" (exit 0) or "LIEFERUNG: FEHLER" (exit 1).
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

WHO, NAMESPACE = "release@ultar.code-craft.tech", "ultar-release"
PROVENANCE, SBOM, INDEX = "nachweise--ultar-provenance.json", "nachweise--ultar-sbom.cdx.json", "ultar-delivery.json"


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


def check(folder, signers, fingerprint=None, commit=None, partial=False):
    """The provenance when all is well; raises Bad."""
    have = keys(signers)
    if not have:
        raise Bad(f"kein Freigabeschluessel fuer {WHO} in {signers}")
    if fingerprint and have != [fingerprint]:
        raise Bad(f"Fingerabdruck {' '.join(have)} statt {fingerprint}")
    print("Freigabeschluessel:", " ".join(have), "(stimmt)" if fingerprint else "- mit dem auf anderem Weg erhaltenen vergleichen")
    names = sorted(os.listdir(folder))
    if PROVENANCE not in names:
        raise Bad(f"{PROVENANCE} fehlt")
    signed(os.path.join(folder, PROVENANCE), signers)
    with open(os.path.join(folder, PROVENANCE), encoding="utf-8") as f:
        doc = json.load(f)
    if doc.get("_type") != "https://in-toto.io/Statement/v1" or doc.get("predicateType") != "https://slsa.dev/provenance/v1":
        raise Bad("keine SLSA-Herkunft")
    want = {s["name"]: s["digest"]["sha256"] for s in doc["subject"]}
    build = doc["predicate"]["buildDefinition"]
    source = build["resolvedDependencies"][0]["digest"]["gitCommit"]
    if commit and source != commit:
        raise Bad(f"gebaut aus {source}, erwartet {commit}")
    kind = build["externalParameters"]["kind"]
    if SBOM not in want and kind != "models":
        raise Bad("die Herkunft nennt keine SBOM")
    own = {PROVENANCE, PROVENANCE + ".sig", SBOM + ".sig", INDEX}   # signed or checked by themselves
    for name in names:
        if name not in want and name not in own:
            raise Bad(f"{name}: gehoert nicht zur Lieferung")
    missing = [n for n in want if n not in names]
    if missing and not partial:
        raise Bad("fehlt: " + ", ".join(missing[:5]))
    for name in names:
        if name in want and sha256(os.path.join(folder, name)) != want[name]:
            raise Bad(f"{name}: veraendert")
    if SBOM in names:
        signed(os.path.join(folder, SBOM), signers)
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
    p.add_argument("folder")
    p.add_argument("--signierer", required=True)
    p.add_argument("--fingerabdruck")
    p.add_argument("--commit")
    p.add_argument("--teil", action="store_true")
    a = p.parse_args()
    try:
        check(a.folder, a.signierer, a.fingerabdruck, a.commit, a.teil)
    except (Bad, OSError, ValueError, KeyError, IndexError, TypeError) as e:
        print(f"FAIL  {e if isinstance(e, Bad) else type(e).__name__ + ': ' + str(e)}")
        print("LIEFERUNG: FEHLER")
        return 1
    print("LIEFERUNG: ALLES OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
