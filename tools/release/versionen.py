#!/usr/bin/env python3
"""One version for everything that is shipped (OFFEN-PLAN 7.29 a).

`tools/release/VERSION` is the source. The same number must stand in
  - the workspace version of the root `Cargo.toml` (`[workspace.package]`),
  - every own crate that writes its version out instead of `version.workspace = true`
    and is not listed below as being on its own version line,
  - Ultar Flash (`tools/ultar-flash/Update.cs`, compared with the release tag for its update check).

  versionen.py            check; exit 1 and one line per difference
  versionen.py --set X.Y.Z  write X.Y.Z into all of these places (then commit)
  versionen.py --selbsttest  the check finds a planted difference
"""
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
# crates on their own version line (vendored or published apart from the OS); a path relative to ROOT
OWN_LINE = {
    "kernel/ultar-kern/vendor",
    "third_party",
    "server",
    "tools/fuzz",
}
SEMVER = re.compile(r"^\d+\.\d+\.\d+$")


def own_line(path: pathlib.Path, root: pathlib.Path) -> bool:
    rel = path.relative_to(root).as_posix()
    return any(rel == p or rel.startswith(p + "/") for p in OWN_LINE)


def members(root: pathlib.Path):
    """The crates of the workspace (globs of `members` resolved) with a written-out version."""
    text = (root / "Cargo.toml").read_text()
    block = re.search(r"(?ms)^\[workspace\]\s*$.*?^members\s*=\s*\[(.*?)\]", text)
    if not block:
        return []
    out = []
    for pat in re.findall(r'"([^"]+)"', block.group(1)):
        for d in sorted(root.glob(pat)):
            manifest = d / "Cargo.toml"
            if manifest.is_file() and not own_line(manifest, root):
                out.append(manifest)
    return out


def workspace_version(root: pathlib.Path):
    m = re.search(r'(?ms)^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)', (root / "Cargo.toml").read_text())
    v = m and re.search(r'^version\s*=\s*"([^"]+)"', m.group(1), re.M)
    return v.group(1) if v else None


def crate_version(manifest: pathlib.Path):
    m = re.search(r'(?ms)^\[package\]\s*$(.*?)(?=^\[|\Z)', manifest.read_text())
    if not m:
        return None
    if re.search(r'^version\.workspace\s*=\s*true', m.group(1), re.M):
        return "workspace"
    v = re.search(r'^version\s*=\s*"([^"]+)"', m.group(1), re.M)
    return v.group(1) if v else None


FLASH = "tools/ultar-flash/Update.cs"
FLASH_RE = re.compile(r'(public const string Version = ")([0-9.]+)(")')


def check(root: pathlib.Path):
    bad = []
    src = (root / "tools/release/VERSION").read_text().strip()
    if not SEMVER.match(src):
        return [f"tools/release/VERSION: {src!r} is not X.Y.Z"]
    ws = workspace_version(root)
    if ws != src:
        bad.append(f"Cargo.toml [workspace.package]: {ws} (VERSION {src})")
    for manifest in members(root):
        v = crate_version(manifest)
        if v not in (None, "workspace", src):
            bad.append(f"{manifest.relative_to(root)}: {v} (VERSION {src})")
    flash = root / FLASH
    if flash.is_file():
        m = FLASH_RE.search(flash.read_text())
        if not m or m.group(2) != src:
            bad.append(f"{FLASH}: {m.group(2) if m else 'no version'} (VERSION {src})")
    return bad


def set_version(root: pathlib.Path, new: str):
    if not SEMVER.match(new):
        sys.exit(f"versionen: {new!r} is not X.Y.Z")
    old = (root / "tools/release/VERSION").read_text().strip()
    (root / "tools/release/VERSION").write_text(new + "\n")
    cargo = root / "Cargo.toml"
    text = cargo.read_text()
    text = re.sub(r'(?ms)(^\[workspace\.package\]\s*$.*?^version\s*=\s*")[^"]+(")', lambda m: m.group(1) + new + m.group(2), text, count=1)
    cargo.write_text(text)
    for manifest in members(root):
        t = manifest.read_text()
        n = re.sub(r'(?ms)(^\[package\]\s*$.*?^version\s*=\s*")' + re.escape(old) + r'(")', lambda m: m.group(1) + new + m.group(2), t, count=1)
        if n != t:
            manifest.write_text(n)
    flash = root / FLASH
    if flash.is_file():
        flash.write_text(FLASH_RE.sub(lambda m: m.group(1) + new + m.group(3), flash.read_text(), count=1))


def selftest():
    with tempfile.TemporaryDirectory() as t:
        r = pathlib.Path(t)
        (r / "tools/release").mkdir(parents=True)
        (r / "tools/ultar-flash").mkdir(parents=True)
        (r / "a").mkdir()
        (r / "b").mkdir()
        (r / "tools/release/VERSION").write_text("1.2.3\n")
        (r / "Cargo.toml").write_text('[workspace]\nmembers = ["a", "b"]\n\n[workspace.package]\nversion = "1.2.3"\n')
        (r / "a/Cargo.toml").write_text('[package]\nname = "a"\nversion = "1.2.3"\n')
        (r / "b/Cargo.toml").write_text('[package]\nname = "b"\nversion.workspace = true\n')
        (r / FLASH).write_text('class U { public const string Version = "1.2.3"; }\n')
        assert check(r) == [], check(r)
        (r / FLASH).write_text('class U { public const string Version = "0.6.0"; }\n')
        (r / "a/Cargo.toml").write_text('[package]\nname = "a"\nversion = "1.2.2"\n')
        found = check(r)
        assert len(found) == 2 and "Update.cs" in found[1] and "a/Cargo.toml" in found[0], found
        (r / "a/Cargo.toml").write_text('[package]\nname = "a"\nversion = "1.2.3"\n')
        set_version(r, "1.3.0")
        assert check(r) == [], check(r)
        assert '"1.3.0"' in (r / "a/Cargo.toml").read_text() and "1.3.0" in (r / FLASH).read_text()
    print("versionen: Selbsttest ok")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--selbsttest"]:
        selftest()
        sys.exit(0)
    if sys.argv[1:2] == ["--set"] and len(sys.argv) == 3:
        set_version(ROOT, sys.argv[2])
    bad = check(ROOT)
    for b in bad:
        print("FAIL  versionen:", b)
    if bad:
        sys.exit(1)
    print("versionen: alle Versionen", (ROOT / "tools/release/VERSION").read_text().strip())
