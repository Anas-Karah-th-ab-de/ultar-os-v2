"""Single packages for the SBOM of tools/ci/lieferkette.py (OFFEN-PLAN 7.34 f): Debian/Ubuntu packages of an area or of the
build computer (dpkg's status file), the packages of a Buildroot run (`make legal-info`, manifest.csv) and the pinned
sources of the Android runtime (its file SOURCES). Reads only; nothing here is executed from the tree."""
import csv
import re
from pathlib import Path
from urllib.parse import quote

# what the build computer puts into the image: package -> why
BAURECHNER = {"libc6-dev": "statisch in den Programmen (glibc)", "busybox-static": "/bin/busybox",
              "linux-firmware": "/lib/firmware", "linux-firmware-intel-graphics": "/lib/firmware",
              "linux-firmware-intel-wireless": "/lib/firmware", "linux-firmware-intel-misc": "/lib/firmware",
              "gcc": "Uebersetzer der C-Teile", "binutils": "Binder"}
LICENCE_LINE = re.compile(r"^License:[ \t]*(\S.*?)[ \t]*$", re.M)
COPYLEFT = re.compile(r"(?i)\b(A?GPL|LGPL|MPL|EPL|CDDL|EUPL|GFDL)")


def status(text):
    """The installed packages of a dpkg status file: [{field: value}]."""
    out = []
    for block in text.split("\n\n"):
        fields = dict(re.findall(r"^([A-Za-z-]+): (.*)$", block, re.M))
        if fields.get("Package") and fields.get("Status", "").endswith(" installed"):
            out.append(fields)
    return sorted(out, key=lambda f: (f["Package"], f.get("Architecture", "")))


def source_of(fields):
    """(source package, its version): `Source: name (version)`, else the package's own."""
    m = re.match(r"(\S+)(?: \((\S+)\))?$", fields.get("Source", fields["Package"]))
    return m[1], m[2] or fields["Version"]


def licences(copyright_file):
    """The licence names of a machine-readable copyright file, in order; [] when it is free text."""
    seen = {}
    for name in LICENCE_LINE.findall(copyright_file):
        seen.setdefault(name, None)
    return list(seen)


def release_of(root):
    text = (root / "etc/os-release").read_text(encoding="utf-8")
    fields = dict(re.findall(r'^([A-Z_]+)="?([^"\n]*)"?$', text, re.M))
    return fields.get("ID", "linux"), fields.get("VERSION_ID", "")


def copyright_of(root, package):
    path = root / "usr/share/doc" / package / "copyright"
    try:   # a link may point at another package's folder, never out of the tree
        if path.resolve().is_relative_to(root.resolve()) and path.is_file():
            return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        pass
    return None


def debian_components(root, where, only=None):
    """(components, findings) of the packages installed below <root>; <only>: {name: why}, all of them needed."""
    root = Path(root)
    distro, version = release_of(root)
    out, bad, found = [], [], set()
    for f in status((root / "var/lib/dpkg/status").read_text(encoding="utf-8", errors="replace")):
        name = f["Package"]
        if only is not None and name not in only:
            continue
        found.add(name)
        src, src_version = source_of(f)
        text = copyright_of(root, name)
        lic = licences(text) if text else []
        ref = f"pkg:deb/{distro}/{quote(name, safe='')}@{quote(f['Version'], safe='')}?arch={f.get('Architecture', '')}&distro={distro}-{version}"
        comp = {"type": "library", "bom-ref": f"{ref}#{where}", "purl": ref, "name": name, "version": f["Version"],
                "properties": [{"name": "ultar:bereich", "value": where}, {"name": "ultar:quellpaket", "value": f"{src} {src_version}"}],
                "licenses": [{"license": {"name": l}} for l in lic] or [{"license": {"name": f"siehe usr/share/doc/{name}/copyright"}}]}
        if only:
            comp["properties"].append({"name": "ultar:zweck", "value": only[name]})
        if text is None:
            bad.append(f"{where}: {name} ohne usr/share/doc/{name}/copyright")
        out.append(comp)
    if not out:
        bad.append(f"{where}: keine Pakete in {root}")
    return out, bad, found


def buildroot_components(manifest, where):
    """The packages of Buildroot's legal-info/manifest.csv."""
    out = []
    with open(manifest, encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            name, version = row["PACKAGE"], row["VERSION"]
            ref = f"pkg:generic/{quote(name, safe='')}@{quote(version, safe='')}"
            comp = {"type": "library", "bom-ref": f"{ref}#{where}", "purl": ref, "name": name, "version": version,
                    "licenses": [{"license": {"name": row["LICENSE"] or "unbekannt"}}],
                    "properties": [{"name": "ultar:bereich", "value": where}]}
            if row.get("SOURCE SITE", "").startswith("http"):
                comp["externalReferences"] = [{"type": "distribution", "url": f"{row['SOURCE SITE'].rstrip('/')}/{row['SOURCE ARCHIVE']}"}]
            out.append(comp)
    return out


def sources_components(path, where):
    """`name address commit licence` per line (tools/foreign/make-android-runtime.sh, SOURCES)."""
    out = []
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if line.startswith("#") or len(parts) != 4:
            continue
        name, url, commit, lic = parts
        ref = f"pkg:generic/{name}@{commit}"
        out.append({"type": "library", "bom-ref": f"{ref}#{where}", "purl": ref, "name": name, "version": commit,
                    "licenses": [{"license": {"name": lic}}], "properties": [{"name": "ultar:bereich", "value": where}],
                    "externalReferences": [{"type": "vcs", "url": url}]})
    return out


CASES_STATUS = """Package: libfoo1
Status: install ok installed
Architecture: amd64
Source: foo (1.2-3)
Version: 1.2-3+b1

Package: weg
Status: deinstall ok config-files
Version: 1

Package: bar
Status: install ok installed
Architecture: all
Version: 2:4.0~rc1
"""


def selftest(tmp):
    """[(name, got, want)] for lieferkette.py --selbsttest; <tmp>: an empty folder."""
    root = Path(tmp)
    (root / "var/lib/dpkg").mkdir(parents=True)
    (root / "etc").mkdir()
    (root / "etc/os-release").write_text('ID=ubuntu\nVERSION_ID="26.04"\n')
    (root / "var/lib/dpkg/status").write_text(CASES_STATUS)
    (root / "usr/share/doc/libfoo1").mkdir(parents=True)
    (root / "usr/share/doc/libfoo1/copyright").write_text("Format: x\n\nFiles: *\nLicense: LGPL-2.1+\n\nFiles: b\nLicense: MIT\n text\n\nLicense: MIT\n")
    (root / "usr/share/doc/bar").symlink_to("/etc")
    comps, bad, _ = debian_components(root, "bereich")
    (root / "SOURCES").write_text("# kopf\natl https://x/atl.git abc GPL-3.0-or-later\nultar-additions pfad\n")
    (root / "manifest.csv").write_text('"PACKAGE","VERSION","LICENSE","LICENSE FILES","SOURCE ARCHIVE","SOURCE SITE"\n"wpe","2.54","LGPL-2.1+","C","w.tar.xz","https://w"\n')
    return [
        ("installed packages only", [c["name"] for c in comps], ["bar", "libfoo1"]),
        ("source package and version", comps[1]["properties"][1]["value"], "foo 1.2-3"),
        ("epoch in the address", comps[0]["purl"], "pkg:deb/ubuntu/bar@2%3A4.0~rc1?arch=all&distro=ubuntu-26.04"),
        ("licences of the copyright file", [l["license"]["name"] for l in comps[1]["licenses"]], ["LGPL-2.1+", "MIT"]),
        ("copyright missing, link out of the tree not followed", bad, ["bereich: bar ohne usr/share/doc/bar/copyright"]),
        ("only the named packages", [c["name"] for c in debian_components(root, "b", {"bar": "w"})[0]], ["bar"]),
        ("pinned sources", [(c["name"], c["version"]) for c in sources_components(root / "SOURCES", "a")], [("atl", "abc")]),
        ("Buildroot", [(c["name"], c["externalReferences"][0]["url"]) for c in buildroot_components(root / "manifest.csv", "b")],
         [("wpe", "https://w/w.tar.xz")]),
    ]
