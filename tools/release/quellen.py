#!/usr/bin/env python3
"""The source package of one delivery: the sources of its copyleft parts (GPL, LGPL, AGPL, MPL), packed beside it
(OFFEN-PLAN 7.34 f; docs/archiv/integration/release.md "Source package"). A build step of deliver.yml, on the computer that built.

  quellen.py bauen <kind> <out.tar> [--office] [--bereich <tree>]… [--android <SOURCES>] [--mit-eigenen] [--ablage <dir>]
        kind os|update   BusyBox and the C library in exactly the build computer's version (Ubuntu source packages),
                         the MPL crates, the dictionaries with their script
             apps        the C library, the MPL crates
             components  the sources of the Android runtime; of the Ubuntu packages in the area the list with addresses
        --office         also Ultar Office: ibisOffice (AGPL) at its pinned commit with our patches and scripts, the C library
                         of its runtime. The crates of ours that are linked into it belong to its source as well: with
                         --mit-eigenen they are packed, without they are named as missing (the owner's decision)
        --ablage         downloads kept here and used again (default: a temporary folder)
  quellen.py pruefen <out.tar>       every file against SHA256SUMS in it, nothing missing or added
  quellen.py --selbsttest            without the network

Every download is compared with a digest that was there before: Cargo.lock, the recipe, git's commit id, the checksums in the
source package's .dsc (that one comes over TLS from Launchpad, where every published version stays). The archive is
sorted and without times: the same sources give the same bytes.
Last line: "QUELLEN: ALLES OK …", "QUELLEN: UNVOLLSTAENDIG …" (exit 0, a decision is open) or "QUELLEN: FEHLER …" (exit 1).
"""
import hashlib
import io
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/ci"))
import laufzeit_sbom  # noqa: E402

LAUNCHPAD = "https://launchpad.net/ubuntu/+archive/primary/+sourcefiles"
KINDS = ("os", "update", "apps", "components")
OFFICE = "external/ibis-office"
RECIPE = "tools/ultar-paketbau/pakete/grafik-laufzeit/paket.toml"
SPEECH = "tools/sprachausgabe/baue-espeak.sh"
MAX = (2 << 30) - 1


class Fehler(Exception):
    pass


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for part in iter(lambda: f.read(1 << 20), b""):
            h.update(part)
    return h.hexdigest()


def load(url, path, digest=None, opener=urllib.request.urlopen):
    """<url> into <path>; what is there with the right digest stays."""
    if path.is_file() and digest and sha256(path) == digest:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    error = None
    for _ in range(5):
        try:
            with opener(url, timeout=120) as r, open(path, "wb") as f:
                for part in iter(lambda: r.read(1 << 20), b""):
                    f.write(part)
            error = f"SHA-256 {sha256(path)} statt {digest}" if digest and sha256(path) != digest else None
        except OSError as e:
            error = str(e)
        if not error:
            return
    path.unlink(missing_ok=True)
    raise Fehler(f"{url}: {error}")


def dsc_files(text):
    """[(sha256, name)] of a .dsc."""
    m = re.search(r"^Checksums-Sha256:\s*\n((?: .*\n)+)", text, re.M)
    out = [(l.split()[0], l.split()[2]) for l in m[1].splitlines()] if m else []
    if not out or any(not re.fullmatch(r"[0-9a-f]{64}", d) or "/" in n or n.startswith(".") for d, n in out):
        raise Fehler("Quellpaket ohne brauchbare Checksums-Sha256")
    return out


def debian_source(package, version, to, opener=urllib.request.urlopen):
    base = f"{LAUNCHPAD}/{quote(package)}/{quote(version, safe=':+~')}"
    dsc = to / f"{package}_{version.split(':', 1)[-1]}.dsc"
    load(f"{base}/{quote(dsc.name)}", dsc, None, opener)
    for digest, name in dsc_files(dsc.read_text(encoding="utf-8", errors="replace")):
        load(f"{base}/{quote(name)}", to / name, digest, opener)


def installed(names, root="/"):
    """{binary package: (source, version)} of the build computer."""
    status = (Path(root) / "var/lib/dpkg/status").read_text(encoding="utf-8", errors="replace")
    found = {f["Package"]: laufzeit_sbom.source_of(f) for f in laufzeit_sbom.status(status)}
    missing = [n for n in names if n not in found]
    if missing:
        raise Fehler(f"auf dem Baurechner nicht installiert: {', '.join(missing)}")
    return {n: found[n] for n in names}


def git_export(url, commit, to, keep):
    """The files of exactly <commit> with its submodules; git itself checks every object against the commit id."""
    work = keep / (re.sub(r"\W+", "-", url) + "-" + commit[:12])
    run = lambda *a: subprocess.run(["git", "-C", str(work), *a], check=True, capture_output=True)  # noqa: E731
    if not (work / ".fertig").is_file():
        work.mkdir(parents=True, exist_ok=True)
        for step in (["init", "-q"], ["fetch", "-q", "--depth", "1", url, commit], ["checkout", "-q", "--force", "FETCH_HEAD"],
                     ["submodule", "update", "--init", "--recursive", "--depth", "1"]):
            for attempt in range(5):
                try:
                    run(*step)
                    break
                except subprocess.CalledProcessError as e:
                    if attempt == 4:
                        raise Fehler(f"{url} {commit}: git {step[0]}: {e.stderr.decode(errors='replace')[-200:]}")
        (work / ".fertig").touch()
    if run("rev-parse", "HEAD").stdout.decode().strip() != commit:
        raise Fehler(f"{url}: nicht {commit}")
    with tarfile.open(to, "w:xz") as tar:
        for f in sorted(work.rglob("*")):
            rel = f.relative_to(work)
            if ".git" in rel.parts or rel.name == ".fertig" or not (f.is_file() or f.is_symlink()):
                continue
            tar.add(f, str(rel), recursive=False, filter=plain)


def plain(info):
    info.uid = info.gid = info.mtime = 0
    info.uname = info.gname = ""
    info.mode = 0o755 if info.mode & 0o100 else 0o644
    return info


def tracked(*paths):
    out = subprocess.run(["git", "ls-files", "-z", *paths], cwd=ROOT, check=True, capture_output=True).stdout.decode()
    return [f for f in out.split("\0") if f]


def copy(paths, to):
    for f in tracked(*paths):
        (to / f).parent.mkdir(parents=True, exist_ok=True)
        (to / f).write_bytes((ROOT / f).read_bytes())


def linked_crates():
    """The crates of ours that build.sh copies into ibisOffice's tree."""
    m = re.search(r"^for crate in (.*?); do$", (ROOT / OFFICE / "build.sh").read_text(encoding="utf-8"), re.M)
    if not m:
        raise Fehler(f"{OFFICE}/build.sh nennt die eigenen Kisten nicht mehr")
    return m[1].split()


def copyleft_crates():
    import lieferkette
    _, _, seen = lieferkette.crates()
    out = {}
    for _, p in seen:
        lic = p.get("license") or ""
        # "A OR B" leaves the choice: only what stays copyleft without one
        if p["source"] and p["source"].startswith("registry") and laufzeit_sbom.COPYLEFT.search(lic) and not re.search(r"\bOR\b", lic):
            out[(p["name"], p["version"])] = lic
    sums = {}
    for _, manifest in lieferkette.BAUTEN:
        for p in tomllib.loads((ROOT / manifest).with_name("Cargo.lock").read_text()).get("package", []):
            sums[(p["name"], p["version"])] = p.get("checksum")
    return [(n, v, lic, sums[(n, v)]) for (n, v), lic in sorted(out.items())]


def collect(to, kind, opts, keep):
    """Fills <to>; returns (lines of the overview, what is missing)."""
    view, open_points = [], []

    def fetch(part, call):
        folder = keep / part
        folder.mkdir(parents=True, exist_ok=True)
        call(folder)
        for f in sorted(folder.iterdir()):
            (to / part).mkdir(parents=True, exist_ok=True)
            (to / part / f.name).write_bytes(f.read_bytes())

    if kind in ("os", "update", "apps"):
        host = {"libc6-dev": "GNU C Library, statisch in den Programmen (LGPL-2.1-or-later)"}
        static = subprocess.run(["bash", str(ROOT / "scripts/static-busybox.sh")], check=True, capture_output=True, text=True).stdout
        if kind != "apps" and static.strip():   # else make-vmware.sh had none to put into the image
            host["busybox-static"] = "BusyBox, /bin/busybox (GPL-2.0-only)"
        for name, (src, version) in installed(host).items():
            fetch(f"ubuntu/{src}_{version.replace(':', '%3a')}", lambda d, s=src, v=version: debian_source(s, v, d))
            view.append(f"ubuntu/{src} {version}: {host[name]}; so gebaut von Ubuntu, unveraendert uebernommen")
        for name, version, lic, digest in copyleft_crates():
            f = f"{name}-{version}.crate"
            load(f"https://static.crates.io/crates/{name}/{f}", keep / "kisten" / f, digest)
            (to / "kisten").mkdir(exist_ok=True)
            (to / "kisten" / f).write_bytes((keep / "kisten" / f).read_bytes())
            view.append(f"kisten/{f}: {lic}, unveraendert")
    if kind in ("os", "update"):
        script = "tools/rechtschreibung/hole-woerterbuecher.sh"
        copy([script], to)
        words = to / "woerterbuecher"
        subprocess.run(["bash", str(ROOT / script), str(words)], check=True, stdout=subprocess.DEVNULL)
        view.append(f"woerterbuecher/: Hunspell Arabisch, Deutsch, Englisch, wie ausgeliefert ({script} nennt Herkunft und Umwandlung)")
        recipe = (ROOT / SPEECH).read_text(encoding="utf-8")
        version, digest = (re.search(rf"^{name}=(\S+)$", recipe, re.M)[1] for name in ("VERSION", "SHA"))
        url = f"https://github.com/espeak-ng/espeak-ng/archive/refs/tags/{version}.tar.gz"
        fetch("espeak-ng", lambda d: load(url, d / f"espeak-ng-{version}.tar.gz", digest))
        copy([str(Path(SPEECH).parent)], to)
        view.append(f"espeak-ng: eSpeak NG {version}, die Sprachausgabe (GPL-3.0-or-later), unveraendert; Bau in {SPEECH}")
    if opts["office"]:
        env = dict(re.findall(r"^(UPSTREAM_\w+)=(\S+)$", (ROOT / OFFICE / "upstream.env").read_text(), re.M))
        (to / "office").mkdir()
        git_export(env["UPSTREAM_URL"], env["UPSTREAM_COMMIT"], to / "office/ibis-office.tar.xz", keep / "git")
        copy([OFFICE], to / "office/ultar")
        view.append(f"office/ibis-office.tar.xz: ibisOffice {env['UPSTREAM_VERSION']} (AGPL-3.0-only), Commit {env['UPSTREAM_COMMIT']}")
        view.append(f"office/ultar/{OFFICE}: unsere Aenderungen (patches/) und der Bau (build.sh)")
        own = linked_crates()
        if opts["eigene"]:
            copy(own + ["Cargo.toml", "design/tokens.toml"], to / "office/ultar")
            view.append(f"office/ultar/: eigene Kisten, die in ibisOffice gelinkt sind: {' '.join(own)}")
        else:
            open_points.append(f"eigene Kisten in ibisOffice (AGPL-3.0): {' '.join(own)}")
        part = next(p for p in tomllib.loads((ROOT / RECIPE).read_text(encoding="utf-8"))["part"] if p["name"] == "glibc")
        url = part.get("mirror", part["source"]).replace("{version}", part["version"])
        fetch("office/glibc", lambda d: load(url, d / url.rsplit("/", 1)[1], part["sha256"]))
        copy([RECIPE], to)
        view.append(f"office/glibc: GNU C Library {part['version']} der Laufzeit (LGPL-2.1-or-later), Bau in {RECIPE}")
    for tree in opts["bereich"]:
        lines = {}
        for f in laufzeit_sbom.status((Path(tree) / "var/lib/dpkg/status").read_text(encoding="utf-8", errors="replace")):
            src, version = laufzeit_sbom.source_of(f)
            lines.setdefault((src, version), []).append(f["Package"])
        name = Path(tree).name
        (to / f"bereich-{name}.tsv").write_text("".join(
            f"{s}\t{v}\t{LAUNCHPAD.replace('+archive/primary/+sourcefiles', '+source')}/{quote(s)}/{quote(v, safe=':+~')}\t{' '.join(sorted(p))}\n"
            for (s, v), p in sorted(lines.items())), encoding="utf-8")
        view.append(f"bereich-{name}.tsv: {len(lines)} Quellpakete der Ubuntu-Pakete im Bereich (Name, Version, Adresse, Pakete)")
        open_points.append(f"Bereich {name}: die Quellpakete liegen bei Ubuntu, hier nur ihre Adressen")
    if opts["android"]:
        for c in laufzeit_sbom.sources_components(opts["android"], "android"):
            (to / "android").mkdir(exist_ok=True)
            git_export(c["externalReferences"][0]["url"], c["version"], to / f"android/{c['name']}.tar.xz", keep / "git")
            view.append(f"android/{c['name']}.tar.xz: Commit {c['version']}, {c['licenses'][0]['license']['name']}")
        copy(["tools/foreign/android-ultar", "tools/foreign/make-android-runtime.sh"], to)
        view.append("tools/foreign/: unsere Aenderungen und der Bau der Android-Laufzeit")
    return view, open_points


def pack(folder, out):
    """<folder> as a sorted tar without times and owners, SHA256SUMS first."""
    files = sorted(f for f in folder.rglob("*") if f.is_file() and f.name != "SHA256SUMS")
    sums = "".join(f"{sha256(f)}  {f.relative_to(folder)}\n" for f in files).encode()
    with tarfile.open(out, "w") as tar:
        info = tarfile.TarInfo("SHA256SUMS")
        info.size = len(sums)
        tar.addfile(plain(info), io.BytesIO(sums))
        for f in files:
            tar.add(f, str(f.relative_to(folder)), recursive=False, filter=plain)
    if os.path.getsize(out) > MAX:
        raise Fehler(f"{out}: groesser als 2 GiB")
    return len(files)


def check(path):
    """The number of files; raises when the archive is not what its SHA256SUMS says."""
    with tarfile.open(path) as tar:
        members = {m.name: m for m in tar.getmembers()}
        if len(members) != len(tar.getmembers()) or "SHA256SUMS" not in members or any(not m.isfile() for m in members.values()):
            raise Fehler("kein Quelltextpaket")
        want = {l[66:]: l[:64] for l in tar.extractfile("SHA256SUMS").read().decode().splitlines()}
        if set(want) != set(members) - {"SHA256SUMS"}:
            raise Fehler("andere Dateien als in SHA256SUMS")
        for name, digest in want.items():
            h = hashlib.sha256()
            f = tar.extractfile(name)
            for part in iter(lambda: f.read(1 << 20), b""):
                h.update(part)
            if h.hexdigest() != digest:
                raise Fehler(f"{name}: veraendert")
    return len(want)


def bauen(kind, out, opts, keep):
    with tempfile.TemporaryDirectory() as t:
        folder = Path(t) / "q"
        folder.mkdir()
        keep = Path(keep or Path(t) / "ablage").resolve()
        view, open_points = collect(folder, kind, opts, keep)
        if not view:
            raise Fehler("nichts gesammelt")
        text = ["Quelltexte der Copyleft-Teile dieser Lieferung von Ultar OS", f"Commit {opts['commit']}, Lieferung: {kind}", "", *view, ""]
        text += ["Nicht in diesem Paket:", *(f"- {p}" for p in open_points), ""] if open_points else []
        (folder / "UEBERSICHT.txt").write_text("\n".join(text), encoding="utf-8")
        n = pack(folder, out)
    check(out)
    for p in open_points:
        print(f"OFFEN {p}")
    size = os.path.getsize(out) // 1000000
    print(f"QUELLEN: {'UNVOLLSTAENDIG' if open_points else 'ALLES OK'} ({n} Dateien, {size} MB, {len(open_points)} offen)")


def selbsttest():
    cases = []

    def refused(name, call):
        try:
            call()
        except Fehler as e:
            cases.append((name, True, str(e)))
        else:
            cases.append((name, False, "angenommen"))
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        good, other = b"quelltext", b"anders"
        digest = hashlib.sha256(good).hexdigest()
        dsc = f"Source: bb\nChecksums-Sha256:\n {digest} 9 bb_1.orig.tar.gz\nFiles:\n x 9 bb_1.orig.tar.gz\n".encode()
        asked = []

        def world(content):
            def opener(url, timeout=0):
                asked.append(url)
                return io.BytesIO(dsc if url.endswith(".dsc") else content)
            return opener
        debian_source("bb", "1:1-2", t / "a", world(good))
        cases.append(("source package", sorted(p.name for p in (t / "a").iterdir()) == ["bb_1-2.dsc", "bb_1.orig.tar.gz"], asked))
        cases.append(("epoch only in the address", asked[0] == f"{LAUNCHPAD}/bb/1:1-2/bb_1-2.dsc", asked[0]))
        refused("changed source archive", lambda: debian_source("bb", "1:1-2", t / "b", world(other)))
        refused("path in a .dsc", lambda: dsc_files(f"Checksums-Sha256:\n {digest} 9 ../x\n"))
        for f, content in (("x/1.txt", b"1"), ("UEBERSICHT.txt", b"2")):
            (t / "q" / f).parent.mkdir(parents=True, exist_ok=True)
            (t / "q" / f).write_bytes(content)
        pack(t / "q", t / "1.tar")
        os.utime(t / "q/x/1.txt", (1, 1))
        pack(t / "q", t / "2.tar")
        cases.append(("same bytes whatever the time", (t / "1.tar").read_bytes() == (t / "2.tar").read_bytes(), ""))
        cases.append(("check", check(t / "1.tar") == 2, ""))
        raw = (t / "1.tar").read_bytes()
        at = raw.rindex(b"1" + b"\0" * 511)
        (t / "3.tar").write_bytes(raw[:at] + b"9" + raw[at + 1:])
        refused("changed file in the archive", lambda: check(t / "3.tar"))
        with tarfile.open(t / "2.tar", "a") as tar:
            tar.addfile(tarfile.TarInfo("mehr"), io.BytesIO())
        refused("added file", lambda: check(t / "2.tar"))
        refused("package not installed", lambda: installed(["gibt-es-nicht"]) if Path("/var/lib/dpkg/status").is_file() else (_ for _ in ()).throw(Fehler("ohne dpkg")))
        cases.append(("our crates in ibisOffice are found", "platform/ultar-ui" in linked_crates(), linked_crates()))
    wrong = [f"FAIL  {n}: {why}" for n, ok, why in cases if not ok]
    print("\n".join(wrong + [f"QUELLEN-SELBSTTEST: {'FEHLER' if wrong else 'ALLES OK'} ({len(cases)} Faelle)"]))
    return 1 if wrong else 0


def main(a):
    if a == ["--selbsttest"]:
        return selbsttest()
    try:
        if len(a) == 2 and a[0] == "pruefen":
            print(f"QUELLEN: ALLES OK ({check(a[1])} Dateien unveraendert)")
            return 0
        if len(a) >= 3 and a[0] == "bauen" and a[1] in KINDS:
            opts = {"office": False, "eigene": False, "bereich": [], "android": None,
                    "commit": subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()}
            keep, rest = None, a[3:]
            while rest:
                o = rest.pop(0)
                if o == "--office":
                    opts["office"] = True
                elif o == "--mit-eigenen":
                    opts["eigene"] = True
                elif o in ("--bereich", "--android", "--ablage") and rest:
                    v = rest.pop(0)
                    if o == "--bereich":
                        opts["bereich"].append(v)
                    elif o == "--android":
                        opts["android"] = v
                    else:
                        keep = v
                else:
                    sys.exit(__doc__)
            bauen(a[1], a[2], opts, keep)
            return 0
    except (Fehler, OSError, subprocess.CalledProcessError, tarfile.TarError) as e:
        print(f"QUELLEN: FEHLER ({e})")
        return 1
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
