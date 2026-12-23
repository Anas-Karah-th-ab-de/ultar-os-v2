#!/usr/bin/env python3
"""SBOM and provenance of one delivery (OFFEN-PLAN 7.34 e; docs/integration/delivery.md "Evidence of a delivery").

GitHub's own attestations need GitHub Enterprise Cloud for a private repository, so the evidence is made here and signed
the way the installation media are: SSHSIG of the release key `os` through ULTAR_SIGNER (deliver.sh).

  nachweis.py herkunft <out> [--bau <delivery-in>]
        writes <out>/nachweise--ultar-provenance.json: an in-toto statement with the SLSA provenance (v1) of every file the
        delivery adds (all of <out> but ultar-delivery.json). --bau: the folder the build job handed over; its SBOM
        (ultar-sbom.cdx.json) and source package (ultar-quellen.tar) go into the delivery, its other files are named
        as what the delivery was made from
  nachweis.py eintragen <out>
        puts the evidence and its signatures into ultar-delivery.json (paths nachweise/…)
"""
import datetime
import hashlib
import json
import os
import re
import shutil
import sys

INDEX = "ultar-delivery.json"
PREFIX = "nachweise--"
PROVENANCE = PREFIX + "ultar-provenance.json"
SBOM, SOURCES = "ultar-sbom.cdx.json", "ultar-quellen.tar"
BUILD_TYPE = "https://ultar.code-craft.tech/nachweis/lieferung/v1"
MAX_ASSET = (2 << 30) - 1   # GitHub takes less than 2 GiB per file


def die(text):
    sys.exit(f"NACHWEIS: FEHLER ({text})")


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for part in iter(lambda: f.read(1 << 20), b""):
            h.update(part)
    return h.hexdigest()


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def store(path, doc):
    with open(path + ".part", "w", encoding="utf-8") as f:
        json.dump(doc, f, ensure_ascii=False, indent=1, sort_keys=True)
        f.write("\n")
    os.replace(path + ".part", path)


def entry(name, path):
    return {"name": name, "digest": {"sha256": sha256(path)}}


def herkunft(out, bau):
    doc = load(os.path.join(out, INDEX))
    asked, inputs = {}, []
    if bau:
        asked = load(os.path.join(bau, "ultar-build.json"))
        if asked.get("commit") != doc["commit"]:
            die(f"the build is of commit {asked.get('commit')}, the delivery of {doc['commit']}")
        have = sorted(os.listdir(bau))
        if SBOM not in have and doc["kind"] != "models":
            die(f"{SBOM} missing in the build")
        for name in have:
            if name in (SBOM, SOURCES):
                shutil.copyfile(os.path.join(bau, name), os.path.join(out, PREFIX + name))
            else:
                inputs.append(entry(name, os.path.join(bau, name)))
    subjects = [entry(n, os.path.join(out, n)) for n in sorted(os.listdir(out)) if n not in (INDEX, PROVENANCE)]
    if not subjects:
        die("an empty delivery")
    env = os.environ
    repo = f"{env.get('GITHUB_SERVER_URL', 'https://github.com')}/{env['GITHUB_REPOSITORY']}" if env.get("GITHUB_REPOSITORY") else "lokal"
    run = asked.get("run") or env.get("GITHUB_RUN_ID")
    store(os.path.join(out, PROVENANCE), {
        "_type": "https://in-toto.io/Statement/v1",
        "subject": subjects,
        "predicateType": "https://slsa.dev/provenance/v1",
        "predicate": {
            "buildDefinition": {
                "buildType": BUILD_TYPE,
                "externalParameters": {k: v for k, v in asked.items() if k not in ("commit", "run") and v} | {"kind": doc["kind"]},
                "internalParameters": {"tag": doc["tag"]},
                "resolvedDependencies": [{"uri": f"git+{repo}", "digest": {"gitCommit": doc["commit"]}}] + inputs},
            "runDetails": {
                "builder": {"id": f"{repo}/.github/workflows/deliver.yml"},
                "metadata": {"invocationId": f"{repo}/actions/runs/{run}" if run else "lokal",
                             "finishedOn": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")}}}})
    print(f"NACHWEIS: {PROVENANCE} ({len(subjects)} Dateien, {len(inputs)} Eingaben)")


def eintragen(out):
    doc = load(os.path.join(out, INDEX))
    names = [n for n in sorted(os.listdir(out)) if n.startswith(PREFIX)]
    signed = [n for n in names if re.search(r"(provenance|cdx)\.json$", n)]
    if PROVENANCE not in names or any(n + ".sig" not in names for n in signed):
        die("evidence without a signature")
    for n in names:
        path = os.path.join(out, n)
        if os.path.getsize(path) > MAX_ASSET:
            die(f"{n}: larger than 2 GiB")
        doc["files"]["nachweise/" + n[len(PREFIX):]] = {"asset": n, "size": os.path.getsize(path), "sha256": sha256(path)}
    store(os.path.join(out, INDEX), doc)
    print(f"NACHWEIS: {len(names)} Dateien im Verzeichnis der Lieferung")


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) in (2, 4) and a[0] == "herkunft" and a[2:3] in ([], ["--bau"]):
        herkunft(a[1], a[3] if len(a) == 4 else None)
    elif len(a) == 2 and a[0] == "eintragen":
        eintragen(a[1])
    else:
        sys.exit(__doc__)
