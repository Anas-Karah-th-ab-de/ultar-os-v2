#!/usr/bin/env python3
"""What is in ONE package: the SBOM and the licence texts of a store app, the SBOM of a runtime area (OFFEN-PLAN 7.34 e;
docs/archiv/integration/delivery.md "Evidence of a delivery"). The SBOM of a whole delivery is tools/ci/lieferkette.py; a package,
though, travels alone: the store keeps it over many deliveries, and a person gets one app.

  paket_sbom.py baum <apps.list> <tree file>                 cargo's own answer to what every app is linked from, with the
                                                             features of this build (build-apps.sh, once; beside it .meta)
  paket_sbom.py texte <tree file> <payload folder> <crate>…  the licence texts of these crates and of the fonts in them, into
                                                             <payload>/lizenzen (they travel with the program)
  paket_sbom.py apps <apps.list> <tree file> <staging>       <staging>/<stem>.cdx.json for every app of its apps.tsv
  paket_sbom.py bereich <component folder> <tree> <out> [--android <SOURCES>]    <out>/<stem>.cdx.json of a runtime area
  paket_sbom.py --selbsttest                                 the rules on fixed cases (no cargo)

An SBOM names the package with the digest of its payload (or area archive), every file in it, the crates linked into our
programs with licence and checksum, the fonts in them, the C library of the build computer, and what came in ready-made
(ibisOffice and its runtime, the Rust toolchain). A file of the payload that belongs to none of them stops the build.
"""
import hashlib
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))  # python3 -I leaves the script's folder out
import laufzeit_sbom  # noqa: E402
import lieferkette  # noqa: E402

ROOT = lieferkette.ROOT
TARGET = "x86_64-unknown-linux-gnu"
KNOTEN = re.compile(r"(\d+) (\S+) v(\S+)(.*)$")


def app_lines(path):
    """[(crate, program, features, more crates)] of an apps.list."""
    out = []
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        f = line.split()
        if f and not f[0].startswith("#"):
            out.append((f[0], f[1], [] if f[2] == "-" else [f"{f[0]}/{f[2]}"], f[4].split(",") if len(f) > 4 else []))
    return out


def baum(liste, ziel):
    """The dependency tree of all apps in one go, as build-apps.sh builds them: features count over all of them."""
    args = []
    for crate, _, feats, more in app_lines(liste):
        args += ["-p", crate]
        for m in more:
            args += ["-p", m.split("/")[0]]
            feats = feats + ([m] if "/" in m else [])
        args += [a for f in feats for a in ("--features", f)]
    r = subprocess.run(["cargo", "tree", "--locked", "--target", TARGET, "-e", "normal", "--prefix", "depth", "--format", " {p}", *args],
                       cwd=ROOT, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"cargo tree: {r.stderr[-1500:]}")
    Path(ziel).write_text(r.stdout, encoding="utf-8")
    Path(ziel + ".meta").write_text(json.dumps(lieferkette.metadata("Cargo.toml")), encoding="utf-8")


def graph(text):
    """{(name, version): [children]} and the procedural macros (used while building, not in the program)."""
    kinder, makros, pfad = {}, set(), []
    for line in text.splitlines():
        m = KNOTEN.match(line)
        if not m:
            continue
        tiefe, knoten = int(m[1]), (m[2], m[3])
        if "(proc-macro)" in m[4]:
            makros.add(knoten)
        del pfad[tiefe:]
        kinder.setdefault(knoten, [])
        if pfad and knoten not in kinder[pfad[-1]]:
            kinder[pfad[-1]].append(knoten)
        pfad.append(knoten)
    return kinder, makros


def abschluss(kinder, makros, kisten):
    """Everything linked into the programs of <kisten> (crate names); a macro and what only it needs is not."""
    offen, da = [k for k in kinder if k[0] in kisten], set()
    fehlt = set(kisten) - {k[0] for k in offen}
    if fehlt:
        raise SystemExit(f"not in the tree: {', '.join(sorted(fehlt))}")
    while offen:
        k = offen.pop()
        if k not in da and k not in makros:
            da.add(k)
            offen += kinder[k]
    return da


def schriften(teile, eigene):
    """The fonts of the catalogue that our crates among <eigene> (packages of cargo metadata) carry inside."""
    quellen = "".join(f.read_text(encoding="utf-8", errors="replace")
                      for p in eigene for f in sorted((Path(p["manifest_path"]).parent / "src").rglob("*.rs")))
    dateien = lieferkette.tracked()
    out = []
    for t in teile:
        treffer = [f for m in t.get("dateien", []) for f in dateien if t["art"] == "schrift" and lieferkette.fnmatch.fnmatch(f, m)]
        if any(f'"{Path(f).name}"' in quellen or f"/{Path(f).name}\"" in quellen for f in treffer):
            out.append(t)
    return out


class Bestand:
    """The workspace once: packages, checksums, the tree of this build, the catalogue."""

    def __init__(self, baumdatei):
        meta = json.loads(Path(f"{baumdatei}.meta").read_text(encoding="utf-8"))
        self.pakete = {(p["name"], p["version"]): p for p in lieferkette.packages(meta)}
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
        self.summen = {(p["name"], p["version"]): p.get("checksum") for p in lock["package"]}
        self.kinder, self.makros = graph(Path(baumdatei).read_text(encoding="utf-8"))
        self.teile = lieferkette.catalogue()

    def inhalt(self, kisten):
        """(packages, fonts) linked into the programs of these crates."""
        paare = sorted(abschluss(self.kinder, self.makros, kisten))
        pakete = [self.pakete[k] for k in paare]
        return pakete, schriften(self.teile, [p for p in pakete if lieferkette.is_own(p)])


def texte(baumdatei, ziel, kisten):
    pakete, fonts = Bestand(baumdatei).inhalt(kisten)
    lieferkette.write_texts(Path(ziel) / "lizenzen", [("app", p) for p in pakete], fonts)
    # the C library is linked in statically: its licence text comes from the build computer's package
    lgpl = next((f for f in (Path("/usr/share/common-licenses/LGPL-2.1"),) if f.is_file()), None)
    if lgpl is None:
        raise SystemExit("no LGPL-2.1 on this computer (base-files): the C library's licence text")
    (Path(ziel) / "lizenzen/glibc-LGPL-2.1.txt").write_bytes(lgpl.read_bytes())


def payload_files(archiv):
    """[(path, size, sha256)] of the regular files of a .payload.tar.gz."""
    out = []
    with tarfile.open(archiv) as tar:
        for m in tar:
            if m.isfile():
                h = hashlib.sha256()
                f = tar.extractfile(m)
                for part in iter(lambda: f.read(1 << 20), b""):
                    h.update(part)
                out.append((m.name.removeprefix("./"), m.size, h.hexdigest()))
    return sorted(out)


def rust_teile():
    """The parts of make-rust-toolchain.sh's table (name, address, digest)."""
    text = (ROOT / "tools/werkstatt/make-rust-toolchain.sh").read_text(encoding="utf-8")
    version = re.search(r"^RUST=(\S+?);", text, re.M)[1]
    lizenz = {"rustc": "MIT OR Apache-2.0", "cargo": "MIT OR Apache-2.0", "rust-std": "MIT OR Apache-2.0", "musl": "MIT",
              "libgcc": "GPL-3.0-or-later WITH GCC-exception-3.1"}
    out = []
    for name, url, summe in re.findall(r"^(\S+?)\.(?:tar\.xz|apk) (https://\S+) ([0-9a-f]{64})$", text, re.M):
        v = version if name.startswith(("rust", "cargo")) else re.search(r"-(\d[\d.]*-r\d+)\.apk$", url)[1]
        out.append({"type": "application", "bom-ref": f"pkg:generic/{name}@{v}", "purl": f"pkg:generic/{name}@{v}", "name": name, "version": v,
                    "licenses": [{"expression": lizenz[name]}], "hashes": [{"alg": "SHA-256", "content": summe}],
                    "externalReferences": [{"type": "distribution", "url": url}]})
    return out


def fertige_teile(crate, teile):
    """[(folder in the payload, components)] of what an app carries ready-made."""
    if crate == "ultar-office-suite":
        ibis = [t for t in teile if t["name"] == "ibisOffice"]
        laufzeit = [c for c in lieferkette.recipe_components() if any(p["value"] in ("grafik-laufzeit", "buero-laufzeit") for p in c["properties"])]
        fonts = [t for t in teile if t["art"] == "schrift" and any(m.startswith("assets/fonts/") and m.count("/") == 2 for m in t.get("dateien", []))]
        alle = lieferkette.catalogue_components(ibis + fonts, lieferkette.tracked())
        return [("assets/libexec/", alle[:1]), ("assets/runtime/", laufzeit), ("assets/fonts/", alle[1:])]
    if crate == "ultar-codewerk":
        return [("rust/", rust_teile())]
    return []


def herkunft_der_dateien(dateien, programme, quellordner, fertig):
    """What of the payload nobody explains: neither our programs nor files of the app's folder nor a ready-made part."""
    fremd = []
    for pfad, _, _ in dateien:
        eigen = pfad in programme or pfad.startswith("lizenzen/") or pfad.startswith("assets/licenses/")
        eigen = eigen or (quellordner / pfad).is_file()
        if not eigen and not any(pfad.startswith(ordner) for ordner, _ in fertig):
            fremd.append(pfad)
    return fremd


def app_sbom(bestand, eintrag, meta, archiv, commit):
    """(SBOM, findings) of one app package."""
    crate, programm, _, more = eintrag
    kisten = [crate] + [m.split("/")[0] for m in more]
    pakete, fonts = bestand.inhalt(kisten)
    fertig = fertige_teile(crate, bestand.teile)
    dateien = payload_files(archiv)
    eigene = [p for p in pakete if p["name"] in kisten]
    programme = {t["name"] for p in eigene for t in p["targets"] if "bin" in t["kind"]}
    ordner = Path(next(p for p in eigene if p["name"] == crate)["manifest_path"]).parent
    fremd = herkunft_der_dateien(dateien, programme, ordner, fertig)
    comps = [lieferkette.crate_component(p, bestand.summen.get((p["name"], p["version"]))) for p in pakete]
    comps += lieferkette.catalogue_components(fonts, lieferkette.tracked())
    comps += laufzeit_sbom.debian_components("/", "baurechner", {"libc6-dev": laufzeit_sbom.BAURECHNER["libc6-dev"]})[0]
    comps += [c for _, teil in fertig for c in teil]
    schluessel = {(p["name"], p["version"]): f"pkg:cargo/{p['name']}@{p['version']}" for p in pakete}
    abhaengig = [{"ref": r, "dependsOn": sorted(schluessel[k] for k in bestand.kinder[n] if k in schluessel)} for n, r in sorted(schluessel.items())]
    doc = dokument(meta, "application", archiv, commit, comps, dateien)
    doc["dependencies"] = abhaengig
    return doc, [f"{meta['id']}: {p} belongs to no part of the package" for p in fremd]


def dokument(meta, art, archiv, commit, comps, dateien=()):
    haupt = {"type": art, "bom-ref": f"ultar:paket/{meta['id']}", "name": meta["id"], "version": meta["version"],
             "hashes": [{"alg": "SHA-256", "content": sha256(archiv)}],
             "properties": [{"name": "ultar:paket", "value": f"{meta['stem']}.uap"}, {"name": "ultar:geprueft", "value": Path(archiv).name},
                            {"name": "ultar:commit", "value": commit}]}
    if dateien:
        haupt["components"] = [{"type": "file", "name": n, "bom-ref": f"ultar:paket/{meta['id']}/{n}", "hashes": [{"alg": "SHA-256", "content": h}],
                                "properties": [{"name": "ultar:bytes", "value": str(s)}]} for n, s, h in dateien]
    eindeutig = {c["bom-ref"]: c for c in comps}
    return {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1, "metadata": {"component": haupt}, "components": list(eindeutig.values())}


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for part in iter(lambda: f.read(1 << 20), b""):
            h.update(part)
    return h.hexdigest()


def commit():
    return subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()


def ablegen(path, doc):
    Path(path).write_text(json.dumps(doc, indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def apps(liste, baumdatei, staging):
    staging = Path(staging)
    bestand, stand, schlecht = Bestand(baumdatei), commit(), []
    zeilen = {}
    for line in (staging / "apps.tsv").read_text(encoding="utf-8").splitlines():
        kennung, version, _, stem = line.split("\t")
        zeilen[kennung] = {"id": kennung, "version": version, "stem": stem}
    for eintrag in app_lines(liste):
        ordner = Path(next(p for (n, _), p in bestand.pakete.items() if n == eintrag[0])["manifest_path"]).parent
        kennung = tomllib.loads((ordner / "ultar-app.toml").read_text(encoding="utf-8"))["id"]
        meta = zeilen.pop(kennung, None)
        if meta is None:   # build-apps.sh said NOT PACKED
            continue
        doc, f = app_sbom(bestand, eintrag, meta, staging / f"{meta['stem']}.payload.tar.gz", stand)
        schlecht += f
        ablegen(staging / f"{meta['stem']}.cdx.json", doc)
        print(f"PAKET-SBOM: {meta['stem']} ({len(doc['components'])} parts, {len(doc['metadata']['component']['components'])} files)")
    schlecht += [f"{k}: not in {liste}" for k in zeilen]
    return schlecht


def bereich(komponente, tree, out, android=None):
    """The SBOM of a runtime area: its archive, every Debian package in it, the pinned sources of the Android runtime."""
    komponente = Path(komponente)
    m = tomllib.loads((komponente / "manifest.toml").read_text(encoding="utf-8"))
    archiv = komponente / m["component"]["archive"]
    meta = {"id": m["id"], "version": m["version"], "stem": archiv.name.removesuffix(".tar.gz")}
    comps, schlecht, _ = laufzeit_sbom.debian_components(tree, meta["id"])
    if android:
        comps += laufzeit_sbom.sources_components(android, meta["id"])
    doc = dokument(meta, "operating-system", archiv, commit(), comps)
    ablegen(Path(out) / f"{meta['stem']}.cdx.json", doc)
    print(f"PAKET-SBOM: {meta['stem']} ({len(comps)} packages)")
    return schlecht


BAUM = """0 app v1.0.0 (/r/apps/app)
1 lib-a v1.0.0
2 makro v2.0.0 (proc-macro)
3 syn v2.0.0
2 klein v0.1.0
1 ui v1.0.0 (/r/ui)
2 lib-a v1.0.0 (*)
0 andere v1.0.0 (/r/apps/andere)
1 ui v1.0.0 (/r/ui) (*)
1 syn v2.0.0 (*)
"""


def selbsttest():
    kinder, makros = graph(BAUM)
    namen = lambda *k: sorted(n for n, _ in abschluss(kinder, makros, k))  # noqa: E731
    faelle = [
        ("what is linked, without the macro and what only it needs", namen("app"), ["app", "klein", "lib-a", "ui"]),
        ("a subtree shown once counts for everybody", namen("andere"), ["andere", "klein", "lib-a", "syn", "ui"]),
    ]
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        (t / "app/assets").mkdir(parents=True)
        (t / "app/assets/bild.png").write_text("x")
        p = t / "p"
        for f in ("app", "assets/bild.png", "lizenzen/rust-kisten.txt", "rust/bin/cargo", "fremd.so"):
            (p / f).parent.mkdir(parents=True, exist_ok=True)
            (p / f).write_text(f)
        with tarfile.open(t / "a.tar.gz", "w:gz") as tar:
            tar.add(p, ".")
        dateien = payload_files(t / "a.tar.gz")
        faelle.append(("files of a payload with their digest", dateien[0][:2] + (dateien[0][2] == hashlib.sha256(b"app").hexdigest(),), ("app", 3, True)))
        faelle.append(("a file nobody explains", herkunft_der_dateien(dateien, {"app"}, t / "app", [("rust/", [])]), ["fremd.so"]))
        (t / "k").mkdir()
        (t / "k/x-1-amd64.tar.gz").write_bytes(b"b")
        (t / "k/manifest.toml").write_text('id = "x"\nversion = "1"\n[component]\narchive = "x-1-amd64.tar.gz"\n')
        (t / "b/var/lib/dpkg").mkdir(parents=True)
        (t / "b/etc").mkdir()
        (t / "b/etc/os-release").write_text('ID=ubuntu\nVERSION_ID="26.04"\n')
        (t / "b/var/lib/dpkg/status").write_text(laufzeit_sbom.CASES_STATUS)
        bad = bereich(t / "k", t / "b", t)
        doc = json.loads((t / "x-1-amd64.cdx.json").read_text())
        faelle.append(("an area: its archive and packages", (doc["metadata"]["component"]["hashes"][0]["content"], len(doc["components"]), len(bad)),
                       (hashlib.sha256(b"b").hexdigest(), 2, 2)))
    teile = rust_teile()
    faelle.append(("the toolchain's table", (len(teile), {c["name"] for c in teile}), (5, {"rustc", "cargo", "rust-std", "musl", "libgcc"})))
    buero = {ordner: len(c) for ordner, c in fertige_teile("ultar-office-suite", lieferkette.catalogue())}
    faelle.append(("what the office package carries ready-made: program, runtime, fonts", (sorted(buero), all(buero.values())),
                   (["assets/fonts/", "assets/libexec/", "assets/runtime/"], True)))
    falsch = [f"FAIL  {n}: {got!r} statt {want!r}" for n, got, want in faelle if got != want]
    print("\n".join(falsch + [f"PAKET-SBOM-SELBSTTEST: {'FEHLER' if falsch else 'ALLES OK'} ({len(faelle)} Faelle)"]))
    return 1 if falsch else 0


def main(a):
    if a == ["--selbsttest"]:
        return selbsttest()
    schlecht = []
    if len(a) == 3 and a[0] == "baum":
        baum(a[1], a[2])
    elif len(a) >= 4 and a[0] == "texte":
        texte(a[1], a[2], a[3:])
    elif len(a) == 4 and a[0] == "apps":
        schlecht = apps(*a[1:])
    elif len(a) in (4, 6) and a[0] == "bereich" and a[4:5] in ([], ["--android"]):
        schlecht = bereich(a[1], a[2], a[3], a[5] if len(a) == 6 else None)
    else:
        sys.exit(__doc__)
    for s in schlecht:
        print(f"FAIL  {s}")
    print(f"PAKET-SBOM: {'FEHLER' if schlecht else 'ALLES OK'}")
    return 1 if schlecht else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
