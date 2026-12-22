#!/usr/bin/env python3
"""Supply chain of everything that is shipped (PRE-PRODUCTION-READY P7.6, P7.7; docs/integration/release.md).

Reads `cargo metadata --locked` of the workspace, the kernel, the loader and the browser's engine host, the recipes of
tools/ultar-paketbau and tools/ci/fremdbestandteile.toml (fonts, firmware, models, foreign programs) and
  * checks the licence of every third-party crate against ALLOWED (an SPDX expression: OR needs one
    allowed side, AND / WITH need all parts); a crate without a licence or with one that is not
    allowed fails the run,
  * checks the catalogue: every foreign file in the repository has an entry, every named file exists,
  * writes a CycloneDX 1.5 SBOM (JSON): name, version, purl, licence, source, SHA-256, where it is used,
  * writes the licence texts that travel with the image (--lizenztexte).

Usage: python3 tools/ci/lieferkette.py [--sbom out/supply-chain/ultar-os.cdx.json]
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
import tomllib
from pathlib import Path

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
    return json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", manifest],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout)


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
    wrong = [f"{n}: {got!r} statt {want!r}" for n, got, want in cases if got != want]
    for w in wrong:
        print(f"FAIL  {w}")
    print(f"LIEFERKETTE-SELBSTTEST: {'ALLES OK' if not wrong else 'FEHLER'} ({len(cases)} Faelle)")
    return 1 if wrong else 0


def write_sbom(path, components):
    path.parent.mkdir(parents=True, exist_ok=True)
    version = (ROOT / "tools/release/VERSION").read_text().strip()
    sbom = {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"type": "operating-system", "name": "ultar-os", "version": version}},
        "components": components,
    }
    path.write_text(json.dumps(sbom, indent=1, sort_keys=True) + "\n")
    print(f"sbom: {path} ({len(components)} Bestandteile)")


def argument(name):
    return Path(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else None


def main():
    if "--selbsttest" in sys.argv:
        return selftest()
    parts, files = catalogue(), tracked()
    bad = [f"Katalog {b}" for b in catalogue_findings(parts, files)]
    if "--katalog" not in sys.argv:
        components, crate_bad, seen = crates()
        bad += [f"Lizenz {b}" for b in crate_bad]
        extra = catalogue_components(parts, files) + recipe_components()
        if argument("--sbom"):
            write_sbom(argument("--sbom"), components + extra)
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
