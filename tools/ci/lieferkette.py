#!/usr/bin/env python3
"""Supply chain of the Rust workspace (PRE-PRODUCTION-READY P7.6, P7.7; docs/integration/release.md).

Reads `cargo metadata --locked` and `Cargo.lock` and
  * checks the licence of every third-party crate against ALLOWED (an SPDX expression: OR needs one
    allowed side, AND / WITH need all parts); a crate without a licence or with one that is not
    allowed fails the run,
  * writes a CycloneDX 1.5 SBOM (JSON) of every crate in the build graph: name, version, purl,
    licence, source and the SHA-256 checksum from Cargo.lock.

Usage: python3 tools/ci/lieferkette.py [--sbom out/supply-chain/ultar-os.cdx.json]
Verdict line: "LIEFERKETTE: ALLES OK" (exit 0) or "LIEFERKETTE: FEHLER" (exit 1).
"""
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


def kernel_licences():
    """The kernel and the loader are workspaces of their own and ship as one linked file each: no crate of their
    default build may carry a licence outside ALLOWED - own crates included, except the company's own marks."""
    bad, seen = [], 0
    for manifest in ("kernel/ultar-kern/Cargo.toml", "kernel/ultar-loader/Cargo.toml"):
        meta = json.loads(subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", manifest],
            cwd=ROOT, check=True, capture_output=True, text=True).stdout)
        used = {n["id"] for n in meta["resolve"]["nodes"]}
        for p in meta["packages"]:
            if p["id"] not in used:
                continue
            seen += 1
            lic = p.get("license") or ""
            if p["source"] is None and lic in ("", "Proprietary"):
                continue
            if not allowed(lic):
                bad.append(f"{p['name']} {p['version']} in {manifest}: {lic or 'keine Lizenz angegeben'}")
    return bad, seen


def main():
    sbom_path = Path(sys.argv[sys.argv.index("--sbom") + 1]) if "--sbom" in sys.argv else None
    meta = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    sums = {(p["name"], p["version"]): p.get("checksum") for p in lock.get("package", [])}
    used = {n["id"] for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    bad, components = [], []
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if p["id"] not in used:
            continue
        own = p["id"] in members or p["source"] is None
        lic = p.get("license") or ""
        if not own and not allowed(lic):
            bad.append(f"{p['name']} {p['version']}: {lic or 'keine Lizenz angegeben'}")
        comp = {
            "type": "application" if own else "library",
            "bom-ref": f"pkg:cargo/{p['name']}@{p['version']}",
            "name": p["name"],
            "version": p["version"],
            "purl": f"pkg:cargo/{p['name']}@{p['version']}",
        }
        if lic:
            comp["licenses"] = [{"expression": lic}]
        if sums.get((p["name"], p["version"])):
            comp["hashes"] = [{"alg": "SHA-256", "content": sums[(p["name"], p["version"])]}]
        if not own:
            comp["externalReferences"] = [{"type": "distribution", "url": p["source"]}]
        components.append(comp)
    kernel_bad, kernel_seen = kernel_licences()
    bad += kernel_bad
    if sbom_path:
        sbom_path.parent.mkdir(parents=True, exist_ok=True)
        version = (ROOT / "tools/release/VERSION").read_text().strip()
        sbom = {
            "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
            "metadata": {"component": {"type": "operating-system", "name": "ultar-os", "version": version}},
            "components": components,
        }
        sbom_path.write_text(json.dumps(sbom, indent=1, sort_keys=True) + "\n")
        print(f"sbom: {sbom_path} ({len(components)} Bestandteile)")
    third = sum(1 for c in components if c["type"] == "library")
    for b in bad:
        print(f"FAIL  Lizenz {b}")
    print(f"Lizenzen: {third} fremde Crates geprueft, {len(bad)} nicht erlaubt")
    print(f"Lizenzen Kern und Lader: {kernel_seen} Crates geprueft, {len(kernel_bad)} nicht erlaubt")
    print("LIEFERKETTE: ALLES OK" if not bad else "LIEFERKETTE: FEHLER")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
