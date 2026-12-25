#!/usr/bin/env python3
"""Supply chain of everything that is shipped (PRE-PRODUCTION-READY P7.6, P7.7; docs/archiv/integration/release.md).

Reads `cargo metadata --locked` of the workspace, the kernel, the loader and the browser's engine host, the recipes of
tools/ultar-paketbau and tools/ci/fremdbestandteile.toml (fonts, firmware, models, foreign programs) and
  * checks the licence of every third-party crate against ALLOWED (an SPDX expression: OR needs one
    allowed side, AND / WITH need all parts); a crate without a licence or with one that is not
    allowed fails the run,
  * checks the catalogue: every foreign file in the repository has an entry, every named file exists,
  * writes a CycloneDX 1.5 SBOM (JSON): name, version, purl, licence, source, SHA-256, where it is used,
  * writes the licence texts that travel with the image (--lizenztexte).

Usage: python3 tools/ci/lieferkette.py [--sbom out/supply-chain/ultar-os.cdx.json]
       … --sbom F [--lieferung ultar-build.json] [--baurechner] [--bereich <tree>]… [--android <SOURCES>]… [--buildroot <manifest.csv>]…
                                                                 the SBOM of one delivery: besides, the single packages
                                                                 of the build computer that go into the image and of
                                                                 every runtime area (tools/ci/laufzeit_sbom.py)
       python3 -I tools/ci/lieferkette.py --pruefe-abbild <tree>    the licence texts in a finished system tree (no cargo)
       python3 tools/ci/lieferkette.py --lizenztexte <folder>    the texts for /usr/share/ultar/lizenzen
       python3 -I tools/ci/lieferkette.py --katalog              the catalogue only (no cargo)
       python3 -I tools/ci/lieferkette.py --selbsttest           the rules on fixed cases (no cargo)
Verdict line: "LIEFERKETTE: ALLES OK" (exit 0) or "LIEFERKETTE: FEHLER" (exit 1).
"""
import fnmatch
import hashlib
import json
import re
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))  # python3 -I leaves the script's folder out
import laufzeit_sbom  # noqa: E402

# Licences a third-party crate may carry (permissive or weak copyleft per file); anything else needs a
# decision of the owner first.
ALLOWED = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0",
    "bzip2-1.0.6", "CC0-1.0", "CDLA-Permissive-2.0", "IJG", "ISC", "MIT", "MIT-0", "MPL-2.0",
    "Unicode-3.0", "Unicode-DFS-2016", "Unlicense", "Zlib",
}

ROOT = Path(__file__).resolve().parents[2]
KATALOG = "tools/ci/fremdbestandteile.toml"
ORTE = {"abbild", "buendel", "komponente", "quellbaum"}
# (name in the SBOM, manifest): the workspaces whose programs are shipped
BAUTEN = (("system", "Cargo.toml"), ("kern", "kernel/ultar-kern/Cargo.toml"),
          ("lader", "kernel/ultar-loader/Cargo.toml"), ("browser", "external/wpe-host/Cargo.toml"))
# where files of others lie in the repository: each needs an entry in the catalogue
FREMDE_ORTE = ("assets/fonts/*.ttf", "assets/fonts/*.otf", "ocr/*.onnx", "ocr/*.txt", "kernel/ultar-kern/fonts/*.psf",
               "rootfs/lib/firmware/*", "rootfs/usr/share/misc/*", "rootfs/*.bin", "rootfs/*.gguf", "rootfs/*.ttf")
TEXTDATEI = re.compile(r"(?i)^(licen[cs]e|copying|notice|copyright|unlicen[cs]e|copyrights?)([-_.].*)?$")


def tokens(expr):
    return re.findall(r"\(|\)|[A-Za-z0-9.+\-]+(?: WITH [A-Za-z0-9.+\-]+)?|OR|AND", expr.replace("/", " OR "))


def allowed(expr):
    """Evaluates an SPDX expression: OR binds weaker than AND, WITH stays with its licence."""
    toks = tokens(expr)
    pos = 0

    def atom():
        nonlocal pos
        t = toks[pos]
        pos += 1
        if t == "(":
            v = alt()
            pos += 1  # ")"
            return v
        return t in ALLOWED

    def conj():
        nonlocal pos
        v = atom()
        while pos < len(toks) and toks[pos] == "AND":
            pos += 1
            v = atom() and v
        return v

    def alt():
        nonlocal pos
        v = conj()
        while pos < len(toks) and toks[pos] == "OR":
            pos += 1
            v = conj() or v
        return v

    try:
        return bool(toks) and alt() and pos == len(toks)
    except IndexError:
        return False


def metadata(manifest):
    # the system's programs are built with features (gui, bus, werkzeug …): every one counts, so that no crate goes out
    # unchecked (46 were missing until 23.12.2026). The kernel as shipped: its feature `displaylink` (GPL) never is
    features = ["--all-features"] if manifest == "Cargo.toml" else []
    cmd = ["cargo", "metadata", "--format-version", "1", "--locked", *features, "--manifest-path", manifest]
    # with an empty CARGO_HOME it loads the crates' manifests: a broken download gets two more attempts, and what
    # cargo says is shown (a builder left the licence texts out without a reason, 23.12.2026)
    for attempt in range(3):
        run = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        if run.returncode == 0:
            return json.loads(run.stdout)
        print(run.stderr[-2000:], file=sys.stderr)
        if attempt < 2:
            time.sleep(20)
    raise SystemExit(f"cargo metadata failed: {manifest}")


def packages(meta):
    used = {n["id"] for n in meta["resolve"]["nodes"]}
    return sorted((p for p in meta["packages"] if p["id"] in used), key=lambda p: (p["name"], p["version"]))


def is_own(p):
    """Ours: a crate of this repository that is not a copy of somebody else's (folders named `vendor`)."""
    return p["source"] is None and "/vendor/" not in p["manifest_path"]


def crate_findings(where, p):
    """Every third-party crate needs an allowed licence. The kernel and the loader ship as one linked file each: there
    our own crates may carry the company's mark (or none) and otherwise only an allowed licence (GPL gate)."""
    lic = p.get("license") or ""
    if is_own(p) and (where not in ("kern", "lader") or lic in ("", "Proprietary")):
        return []
    return [] if allowed(lic) else [f"{p['name']} {p['version']} ({where}): {lic or 'keine Lizenz angegeben'}"]


def crate_component(p, checksum):
    ref = f"pkg:cargo/{p['name']}@{p['version']}"
    comp = {"type": "application" if is_own(p) else "library", "bom-ref": ref, "name": p["name"],
            "version": p["version"], "purl": ref}
    if p.get("license"):
        comp["licenses"] = [{"expression": p["license"]}]
    if checksum:
        comp["hashes"] = [{"alg": "SHA-256", "content": checksum}]
    if p["source"]:
        comp["externalReferences"] = [{"type": "distribution", "url": p["source"]}]
    return comp


def crates():
    """(components, findings, [(where, package)]) of all shipped workspaces; a crate used in several is one component."""
    comps, bad, seen = {}, [], []
    for where, manifest in BAUTEN:
        lock = tomllib.loads((ROOT / manifest).with_name("Cargo.lock").read_text())
        sums = {(p["name"], p["version"]): p.get("checksum") for p in lock.get("package", [])}
        for p in packages(metadata(manifest)):
            seen.append((where, p))
            bad += crate_findings(where, p)
            key = (p["name"], p["version"])
            comp = comps.setdefault(key, crate_component(p, sums.get(key)))
            comp.setdefault("properties", []).append({"name": "ultar:bau", "value": where})
    return list(comps.values()), bad, seen


def tracked():
    out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True).stdout
    return [f for f in out.decode().split("\0") if f]


def catalogue_findings(parts, files):
    """What is wrong with the catalogue `parts` for the repository's `files` (paths)."""
    bad, known = [], set()
    for t in parts:
        name = t.get("name", "?")
        for field in ("name", "lizenz", "quelle", "art", "ort"):
            if not t.get(field):
                bad.append(f"{name}: Feld {field} fehlt")
        if t.get("ort") not in ORTE:
            bad.append(f"{name}: ort {t.get('ort')!r}")
        if t.get("lizenz") == "NOASSERTION" and t.get("ort") != "quellbaum":
            bad.append(f"{name}: ohne geklaerte Lizenz in der Auslieferung")
        if t.get("ort") != "quellbaum" and not t.get("texte") and not t.get("textweg"):
            bad.append(f"{name}: weder texte noch textweg")
        for pattern in t.get("dateien", []):
            hit = fnmatch.filter(files, pattern)
            known.update(hit)
            if not hit:
                bad.append(f"{name}: keine Datei zu {pattern}")
        bad += [f"{name}: Lizenztext {f} fehlt" for f in t.get("texte", []) if f not in files]
    foreign = {f for pattern in FREMDE_ORTE for f in fnmatch.filter(files, pattern) if not f.endswith(".md")}
    texts = {f for f in foreign if TEXTDATEI.match(Path(f).name)}
    return bad + [f"{f}: fremde Datei ohne Eintrag in {KATALOG}" for f in sorted(foreign - texts - known)
                  if Path(f).name not in ("OFL.txt", "LIZENZ.txt")]


def catalogue():
    return tomllib.loads((ROOT / KATALOG).read_text(encoding="utf-8"))["teil"]


def catalogue_components(parts, files):
    out = []
    for t in parts:
        comp = {"type": {"schrift": "file", "daten": "data", "modell": "machine-learning-model", "firmware": "firmware",
                         "programm": "application"}.get(t["art"], "library"),
                "bom-ref": f"ultar:{t['name']}", "name": t["name"], "version": t.get("version", ""),
                "properties": [{"name": "ultar:ort", "value": t["ort"]}]}
        lic = t["lizenz"]
        # NOASSERTION is SPDX' word for "not settled", no licence expression
        comp["licenses"] = [{"license": {"name": lic}}] if lic == "NOASSERTION" else [{"expression": lic}]
        if t.get("urheber"):
            comp["copyright"] = t["urheber"]
        if t["quelle"].startswith("http"):
            comp["externalReferences"] = [{"type": "distribution", "url": t["quelle"]}]
        # the files as parts of the component, each with its digest
        inner = [{"type": "file", "name": f, "bom-ref": f"ultar:datei/{f}",
                  "hashes": [{"alg": "SHA-256", "content": hashlib.sha256((ROOT / f).read_bytes()).hexdigest()}]}
                 for pattern in t.get("dateien", []) for f in sorted(fnmatch.filter(files, pattern))]
        if inner:
            comp["components"] = inner
        out.append(comp)
    return out


def recipe_components():
    """The shipped parts of tools/ultar-paketbau's recipes, and LLVM (a build tool there, but linked into Mesa)."""
    out = {}
    for recipe in sorted((ROOT / "tools/ultar-paketbau/pakete").glob("*/paket.toml")):
        for part in tomllib.loads(recipe.read_text(encoding="utf-8"))["part"]:
            if part.get("kind") != "runtime" and part["name"] != "llvm":
                continue
            ref = f"pkg:generic/{part['name']}@{part['version']}"
            comp = out.setdefault(ref, {
                "type": "library", "bom-ref": ref, "purl": ref, "name": part["name"], "version": part["version"],
                "licenses": [{"expression": part["license"]}],
                "hashes": [{"alg": "SHA-256", "content": part["sha256"]}],
                "externalReferences": [{"type": "distribution", "url": part["source"].replace("{version}", part["version"])}],
                "properties": []})
            comp["properties"].append({"name": "ultar:paket", "value": recipe.parent.name})
    return list(out.values())


def licence_files(p):
    """The licence texts in the crate's source, also of C code it carries (llama.cpp, OpenH264)."""
    base = Path(p["manifest_path"]).parent
    named = [base / p["license_file"]] if p.get("license_file") else []
    found = {f for f in base.rglob("*") if TEXTDATEI.match(f.name) and f.suffix not in (".rs", ".py", ".sh")}
    return sorted(f for f in found | set(named) if f.is_file())


def write_texts(to, seen, parts):
    """<to>/rust-kisten.txt: every third-party crate, then every distinct text with the crates it belongs to.
    <to>/UEBERSICHT.txt: the catalogue; <to>/teile/: its texts. Sorted, so that every builder writes the same."""
    third = {(p["name"], p["version"]): p for _, p in seen if not is_own(p)}
    texts, without, lines = {}, [], []
    for (name, version), p in sorted(third.items()):
        lines.append(f"{name} {version} | {p.get('license') or '?'} | {p.get('repository') or p['source'] or ''}")
        files = licence_files(p)
        if not files:
            without.append(f"{name} {version} | {p.get('license')} | {', '.join(p.get('authors') or []) or name + ' contributors'}")
        for f in files:
            text = f.read_bytes().decode("utf-8", "replace").replace("\r\n", "\n").strip() + "\n"
            texts.setdefault(text, set()).add(f"{name} {version}")
    to.mkdir(parents=True, exist_ok=True)
    rule = "=" * 100
    out = ["Rust crates of others in Ultar OS: name version | licence | source", "", *lines, "",
           "Crates whose source archive carries no licence text: name version | licence | authors",
           "(the licence texts themselves are below)", "", *without, ""]
    for text, users in sorted(texts.items(), key=lambda t: (sorted(t[1]), t[0])):
        out += [rule, "Belongs to: " + ", ".join(sorted(users)), rule, "", text]
    (to / "rust-kisten.txt").write_text("\n".join(out), encoding="utf-8")
    view = ["Third-party parts of Ultar OS besides the Rust crates (rust-kisten.txt)", ""]
    for t in parts:
        if t["ort"] == "quellbaum":
            continue
        view += [f"{t['name']} {t.get('version', '')}".rstrip(), f"  licence: {t['lizenz']}", f"  source:  {t['quelle']}"]
        view += [f"  {t['urheber']}"] if t.get("urheber") else []
        view += [f"  text:    {f}" for f in ([f"teile/{x.replace('/', '_')}" for x in t.get("texte", [])] or [t["textweg"]])] + [""]
        for f in t.get("texte", []):
            (to / "teile").mkdir(exist_ok=True)
            (to / "teile" / f.replace("/", "_")).write_bytes((ROOT / f).read_bytes())
    (to / "UEBERSICHT.txt").write_text("\n".join(view), encoding="utf-8")
    print(f"lizenztexte: {to} ({len(third)} fremde Crates, {len(texts)} Texte, {len(without)} ohne eigenen Text)")
    return len(third)


# parts of the image: (pattern below the tree, the texts that must lie in it; "a|b": one of them) - only when it is there
BEDINGT = (
    ("bin/busybox", ("usr/share/ultar/lizenzen/busybox/copyright", "usr/share/ultar/lizenzen/busybox/GPL-2")),
    ("lib/firmware/i915/*", ("lib/firmware/LICENSE.i915|lib/firmware/LICENSE.linux-firmware*",)),
    ("lib/firmware/intel/vpu/*", ("lib/firmware/LICENSE.intel_vpu|lib/firmware/LICENSE.linux-firmware*",)),
    ("lib/firmware/iwlwifi-*", ("lib/firmware/LICENCE.iwlwifi_firmware|lib/firmware/LICENSE.linux-firmware*",)),
    ("lib/firmware/intel/ibt-*", ("lib/firmware/LICENCE.ibt_firmware",)),
    ("usr/lib/ultar/pkg/grafik-laufzeit", tuple(f"usr/share/ultar/lizenzen/grafik-laufzeit/{p}/*"
                                                for p in ("glibc", "zlib", "libdrm", "vulkan-loader", "mesa", "llvm"))),
    ("usr/lib/ultar/pkg/espeak-ng", tuple(f"usr/share/ultar/lizenzen/espeak-ng/{f}"
                                          for f in ("COPYING", "QUELLE.txt", "baue-espeak.sh", "eingebaut.c"))),
    ("usr/share/ultar/fonts/Zsye", ("usr/share/ultar/fonts/Zsye/OFL.txt",)),
    ("usr/lib/ultar/web/share/ultar-web/filter.json", tuple(f"usr/lib/ultar/web/share/licenses/{f}"
                                                            for f in ("EasyList.txt", "GPL-3.txt"))),
    ("usr/share/ultar/rechtschreibung/ar.dic", ("usr/share/ultar/rechtschreibung/README_ar.txt",)),
    ("usr/share/ultar/rechtschreibung/de_DE.dic", ("usr/share/ultar/rechtschreibung/README_de_DE_frami.txt",)),
    ("usr/share/ultar/rechtschreibung/en_US.dic", ("usr/share/ultar/rechtschreibung/README_en_US.txt",)),
)


def image_findings(tree, parts, lock_names):
    """What is missing of the licence texts in the finished system tree: of every part of the catalogue that lies in the
    image, of every crate of others (<lock_names>: "name version"), of what the build computer added."""
    base, bad = tree / "usr/share/ultar/lizenzen", []

    def text(path):
        return path.is_file() and path.stat().st_size > 0

    crates_file = base / "rust-kisten.txt"
    if text(crates_file):
        listed = {l.split(" | ")[0] for l in crates_file.read_text(encoding="utf-8").splitlines() if " | " in l}
        bad += [f"rust-kisten.txt: {n} fehlt" for n in sorted(lock_names - listed)]
    else:
        bad.append("usr/share/ultar/lizenzen/rust-kisten.txt fehlt")
    view = (base / "UEBERSICHT.txt").read_text(encoding="utf-8") if text(base / "UEBERSICHT.txt") else ""
    for t in parts:
        if t["ort"] != "abbild":
            continue
        if t["name"] not in view:
            bad.append(f"UEBERSICHT.txt: {t['name']} fehlt")
        bad += [f"{t['name']}: teile/{f.replace('/', '_')} fehlt" for f in t.get("texte", [])
                if not text(base / "teile" / f.replace("/", "_"))]
    bad += [] if text(base / "ULTAR-OS.txt") else ["ULTAR-OS.txt (LICENSE) fehlt"]
    bad += [f"glibc/{f} fehlt" for f in ("copyright", "LGPL-2.1") if not text(base / "glibc" / f)]
    for what, texts in BEDINGT:
        if any(tree.glob(what)):
            bad += [f"{what} ist im Abbild, {x} nicht" for x in texts
                    if not any(text(p) for one in x.split("|") for p in tree.glob(one))]
    return bad


def shipped_crates():
    """"name version" of every crate from a registry or a git address in the lock files."""
    return {f"{p['name']} {p['version']}" for _, manifest in BAUTEN
            for p in tomllib.loads((ROOT / manifest).with_name("Cargo.lock").read_text()).get("package", []) if p.get("source")}


def image_selftest(tmp):
    tree = Path(tmp)
    base = tree / "usr/share/ultar/lizenzen"
    part = {"name": "F", "ort": "abbild", "texte": ["a/OFL.txt"]}
    for f, content in (("rust-kisten.txt", "x 1 | MIT | q\n"), ("UEBERSICHT.txt", "F 1\n"), ("teile/a_OFL.txt", "t"), ("ULTAR-OS.txt", "t"),
                       ("glibc/copyright", "t"), ("glibc/LGPL-2.1", "t")):
        (base / f).parent.mkdir(parents=True, exist_ok=True)
        (base / f).write_text(content)
    good = image_findings(tree, [part, {"name": "G", "ort": "komponente"}], {"x 1"})
    crate = image_findings(tree, [part], {"x 1", "y 2"})
    (tree / "bin").mkdir()
    (tree / "bin/busybox").write_text("x")
    busybox = image_findings(tree, [part], {"x 1"})
    (tree / "usr/lib/ultar/web/share/ultar-web").mkdir(parents=True)
    (tree / "usr/lib/ultar/web/share/ultar-web/filter.json").write_text("[]")
    lists = image_findings(tree, [part], {"x 1"})
    (base / "teile/a_OFL.txt").write_text("")
    return [("texts of the image complete", good, []), ("crate without an entry in the image", crate, ["rust-kisten.txt: y 2 fehlt"]),
            ("BusyBox without its texts", len(busybox), 2),
            ("filter lists without their texts", len(lists) - len(busybox), 2),
            ("empty text of a part", [b for b in image_findings(tree, [part], set()) if "teile" in b], ["F: teile/a_OFL.txt fehlt"])]


def selftest():
    own = {"name": "a", "version": "1", "source": None, "manifest_path": "/r/a/Cargo.toml"}
    gpl = own | {"license": "GPL-2.0-only"}
    copy = own | {"manifest_path": "/r/x/vendor/a/Cargo.toml"}
    part = {"name": "f", "lizenz": "OFL-1.1", "quelle": "q", "art": "schrift", "ort": "abbild",
            "dateien": ["assets/fonts/F*.ttf"], "texte": ["assets/fonts/OFL.txt"]}
    files = ["assets/fonts/F1.ttf", "assets/fonts/OFL.txt"]
    cases = [
        ("OR needs one side", allowed("GPL-2.0-only OR Apache-2.0"), True),
        ("AND needs both", allowed("MIT AND GPL-2.0-only"), False),
        ("GPL alone", allowed("GPL-3.0-or-later"), False),
        ("own crate in the system", crate_findings("system", own), []),
        ("own GPL crate in the kernel", len(crate_findings("kern", gpl)), 1),
        ("own unmarked crate in the kernel", crate_findings("kern", own), []),
        ("copied crate without a licence", len(crate_findings("system", copy)), 1),
        ("copied crate is not ours", is_own(copy), False),
        ("complete catalogue", catalogue_findings([part], files), []),
        ("font without an entry", len(catalogue_findings([part], files + ["assets/fonts/web/G.ttf"])), 1),
        ("firmware without an entry", len(catalogue_findings([part], files + ["rootfs/lib/firmware/x.bin"])), 1),
        ("entry without a file", len(catalogue_findings([part], files[1:])), 1),
        ("licence text missing", len(catalogue_findings([part], files[:1])), 1),
        ("unsettled licence shipped", len(catalogue_findings([part | {"lizenz": "NOASSERTION"}], files)), 1),
        ("unsettled licence, source tree only",
         catalogue_findings([part | {"lizenz": "NOASSERTION", "ort": "quellbaum"}], files), []),
    ]
    with tempfile.TemporaryDirectory() as t:
        cases += laufzeit_sbom.selftest(t)
    with tempfile.TemporaryDirectory() as t:
        cases += image_selftest(t)
    wrong = [f"{n}: {got!r} statt {want!r}" for n, got, want in cases if got != want]
    for w in wrong:
        print(f"FAIL  {w}")
    print(f"LIEFERKETTE-SELBSTTEST: {'ALLES OK' if not wrong else 'FEHLER'} ({len(cases)} Faelle)")
    return 1 if wrong else 0


def runtime_components():
    """(components, findings) of the single packages named on the command line."""
    out, bad = [], []
    if "--baurechner" in sys.argv:
        comps, missing, found = laufzeit_sbom.debian_components("/", "baurechner", laufzeit_sbom.BAURECHNER)
        out, bad = out + comps, bad + missing
        # the image gets BusyBox only when this computer has a static one (scripts/static-busybox.sh, make-vmware.sh)
        static = subprocess.run(["bash", "scripts/static-busybox.sh"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
        need = ["libc6-dev"] + (["busybox-static"] if static.strip() else [])
        bad += [f"baurechner: {n} nicht installiert" for n in need if n not in found]
    for tree in arguments("--bereich"):
        comps, missing, _ = laufzeit_sbom.debian_components(tree, tree.name)
        out, bad = out + comps, bad + missing
    for path in arguments("--android"):
        out += laufzeit_sbom.sources_components(path, "android")
    for path in arguments("--buildroot"):
        out += laufzeit_sbom.buildroot_components(path, "browser")
    return out, bad


def write_sbom(path, components, delivery=None):
    path.parent.mkdir(parents=True, exist_ok=True)
    version = (ROOT / "tools/release/VERSION").read_text().strip()
    sbom = {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"type": "operating-system", "name": "ultar-os", "version": version}},
        "components": components,
    }
    if delivery:   # which delivery it describes; the files themselves are the subjects of the signed provenance
        asked = json.loads(delivery.read_text(encoding="utf-8"))
        sbom["metadata"]["properties"] = [{"name": f"ultar:{k}", "value": str(v)} for k, v in sorted(asked.items()) if v]
    path.write_text(json.dumps(sbom, indent=1, sort_keys=True) + "\n")
    print(f"sbom: {path} ({len(components)} Bestandteile)")


def arguments(name):
    return [Path(sys.argv[i + 1]) for i, a in enumerate(sys.argv) if a == name]


def argument(name):
    return (arguments(name) or [None])[0]


def main():
    if "--selbsttest" in sys.argv:
        return selftest()
    parts = catalogue()
    if argument("--pruefe-abbild"):
        bad = image_findings(argument("--pruefe-abbild"), parts, shipped_crates())
        for b in bad:
            print(f"FAIL  {b}")
        print("LIZENZTEXTE IM ABBILD: ALLES OK" if not bad else f"LIZENZTEXTE IM ABBILD: FEHLER ({len(bad)})")
        return 1 if bad else 0
    files = tracked()
    bad = [f"Katalog {b}" for b in catalogue_findings(parts, files)]
    if "--katalog" not in sys.argv:
        components, crate_bad, seen = crates()
        bad += [f"Lizenz {b}" for b in crate_bad]
        extra = catalogue_components(parts, files) + recipe_components()
        if argument("--sbom"):
            single, missing = runtime_components()
            bad += missing
            write_sbom(argument("--sbom"), components + extra + single, argument("--lieferung"))
            print(f"Einzelpakete der Laufzeiten und des Baurechners: {len(single)}")
        if argument("--lizenztexte"):
            write_texts(argument("--lizenztexte"), seen, parts)
        third = sum(1 for c in components if c["type"] == "library")
        kernel = sum(1 for where, _ in seen if where in ("kern", "lader"))
        print(f"Lizenzen: {third} fremde Crates geprueft, {len(crate_bad)} nicht erlaubt")
        print(f"Lizenzen Kern und Lader: {kernel} Crates geprueft")
        print(f"Weitere fremde Bestandteile in der SBOM: {len(extra)}")
    for b in bad:
        print(f"FAIL  {b}")
    print(f"Katalog: {len(parts)} Eintraege")
    print("LIEFERKETTE: ALLES OK" if not bad else "LIEFERKETTE: FEHLER")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
