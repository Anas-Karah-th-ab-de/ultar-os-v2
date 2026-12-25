#!/usr/bin/env python3
"""Runtime components (`[[component]]`) of the Ultar Store's catalogue, for the shell scripts.

Used on the builder by tools/release/pack-upload.sh (kind "components") and on the release server by
publish-component.sh and publish-store.sh. Reads and writes text only; runs nothing it reads.
The rules mirror system/core/ultar-catalog/src/component.rs (Component::is_valid, Catalog::parse) and
the service's component manifest (docs/archiv/integration/ultar-foreign.md, „Der Linux-Bereich als Komponente“).

  check <manifest.toml> <catalog-table.toml> <archive-file> [<sha256-of-archive>]
        the unsigned component: manifest and catalogue table agree with each other and with the
        archive (size; SHA-256 computed unless given). Prints: catalogue id, arch, version, stem.
  fill <catalog-table.toml> <uap-size> <uap-sha256>
        fills @SIZE:package@ / @SHA256:package@ in place.
  put <catalogue> <catalog-table.toml> <out>
        out = the catalogue without a component of the same id and arch, plus the table.
        Prints the package and archive files of every component in out (one per line).
  carry <old-catalogue> <new-catalogue> [<component id to remove> ...]
        appends every component table of the old catalogue to the new one (whose own components,
        if any, win). Prints the package and archive files of the carried components.
        The ids named after the catalogues are not carried, for no architecture (a component taken
        out of the store, OFFEN-PLAN 2.16); each must be a component of the old catalogue and none of
        the new one, and the Linux area only goes together with the parts that lie in it.
  carry-apps <old-catalogue> <new-catalogue> [<id to remove> ...]
        appends every app table (`[[app]]` with its sub-tables) of the old catalogue whose id the
        new one does not name: an upload with some apps updates those and keeps the others.
        The ids named after the catalogues are not carried (an app taken out of the store,
        OFFEN-PLAN 2.16); each must be an app of the old catalogue and none of the new one.
        Prints the package file of every carried app.
  validate <catalogue>
        the whole catalogue as the Store's parser takes it (components and unique ids).
  files <catalogue>
        every file the catalogue names: the package of every app, package and archive of every
        component (one per line; the GitHub delivery's ultar-delivery.json must hold each of them).
"""
import hashlib
import os
import re
import sys
import tomllib

IDS = {
    "foreign.linux-programs": ("linux", ""),
    "foreign.windows-programs": ("windows", "windows-"),
    "foreign.android-apps": ("android", "android-"),
}
DEBARCH = {"x86_64": "amd64", "aarch64": "arm64"}
PREFIX = "foreign.linux-runtime-"
MAX_UAP = 4 << 20
PARTS = {"windows", "android"}
# the area the parts lie in
BASE_COMPONENT = "foreign.linux-programs"
ID = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")
SHA = re.compile(r"^[0-9a-f]{64}$")
VERSION = re.compile(r"^[A-Za-z0-9.+_-]{1,64}$")
HEADER = re.compile(r"^\s*\[")
COMPONENT_HEADER = re.compile(r"^\s*\[\[\s*component\s*\]\]\s*(#.*)?$")
SUB_HEADER = re.compile(r"^\s*\[\s*component\.")
APP_HEADER = re.compile(r"^\s*\[\[\s*app\s*\]\]\s*(#.*)?$")
APP_SUB_HEADER = re.compile(r"^\s*\[\[?\s*app\.")
PLACEHOLDER_SIZE, PLACEHOLDER_SHA = "@SIZE:package@", "@SHA256:package@"


def die(msg):
    sys.exit("component-catalog: " + msg)


def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def plain(name, end):
    return isinstance(name, str) and ID.match(name) and ".." not in name \
        and name.startswith(PREFIX) and name.endswith(end)


def is_int(v):
    return isinstance(v, int) and not isinstance(v, bool) and v >= 0


def loc_ok(v):
    return isinstance(v, dict) and all(isinstance(v.get(k), str) and v[k] for k in ("ar", "en")) \
        and all(isinstance(x, str) for x in v.values())


def component_problem(c):
    """Why the Store's parser would refuse this [[component]] (None: it takes it)."""
    for key in ("id", "category", "icon", "publisher", "source", "version", "arch", "package",
                "sha256", "archive", "sha256_archive"):
        if not isinstance(c.get(key), str):
            return "field %s" % key
    for key in ("name", "summary", "description"):
        if not loc_ok(c.get(key)):
            return "texts %s (ar and en)" % key
    if not ID.match(c["id"]) or ".." in c["id"]:
        return "id"
    if c["source"] not in ("ultar", "linux", "windows", "android"):
        return "source"
    if not c["version"]:
        return "version"
    if not plain(c["package"], ".uap"):
        return "package name"
    if not SHA.match(c["sha256"]):
        return "sha256"
    if not is_int(c.get("size_download")) or c["size_download"] > MAX_UAP:
        return "size_download"
    if not plain(c["archive"], ".tar.gz"):
        return "archive name"
    if not SHA.match(c["sha256_archive"]):
        return "sha256_archive"
    if not is_int(c.get("size_archive")):
        return "size_archive"
    if c["arch"] not in DEBARCH:
        return "arch"
    provides = c.get("provides", [])
    if not isinstance(provides, list) or not all(p in PARTS for p in provides):
        return "provides"
    for key in ("file_types", "requires"):
        if not isinstance(c.get(key, []), list) or not all(isinstance(x, str) for x in c.get(key, [])):
            return key
    if "size_installed" in c and not is_int(c["size_installed"]):
        return "size_installed"
    return None


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def check(manifest_path, table_path, archive_path, given_sha=None):
    m = load(manifest_path)
    comp = m.get("component")
    if m.get("id") != "foreign.linux-runtime" or m.get("kind") != "data":
        die("manifest: id must be foreign.linux-runtime and kind data")
    for key in ("name", "version", "arch", "publisher"):
        if not isinstance(m.get(key), str) or not m[key]:
            die("manifest: %s" % key)
    if not VERSION.match(m["version"]) or m["arch"] not in DEBARCH:
        die("manifest: version or arch")
    if not isinstance(comp, dict):
        die("manifest: no [component]")
    for key in ("archive", "sha256", "components"):
        if not isinstance(comp.get(key), str):
            die("manifest: [component] %s" % key)
    for key in ("size", "unpacked"):
        if not is_int(comp.get(key)):
            die("manifest: [component] %s" % key)
    if set(comp) - {"archive", "size", "sha256", "unpacked", "components", "android"}:
        die("manifest: unknown [component] fields")
    if "android" in comp and not (isinstance(comp["android"], str) and VERSION.match(comp["android"])):
        die("manifest: [component] android")
    parts = comp["components"].split()
    if not all(p in PARTS for p in parts):
        die("manifest: [component] components")
    archive = comp["archive"]
    if not plain(archive, ".tar.gz") or os.path.basename(archive_path) != archive:
        die("manifest: archive name %r (file %s)" % (archive, os.path.basename(archive_path)))
    size = os.stat(archive_path).st_size
    if comp["size"] != size or m.get("size") != size:
        die("manifest: archive size %s/%s, the file has %d" % (comp["size"], m.get("size"), size))
    digest = given_sha or sha256_file(archive_path)
    if comp["sha256"] != digest:
        die("manifest: archive SHA-256 differs from the file")
    stem = archive[: -len(".tar.gz")]

    raw = open(table_path, encoding="utf-8").read()
    if raw.count(PLACEHOLDER_SIZE) != 1 or raw.count(PLACEHOLDER_SHA) != 1:
        die("catalogue table: exactly one %s and one %s" % (PLACEHOLDER_SIZE, PLACEHOLDER_SHA))
    rest = raw.replace(PLACEHOLDER_SIZE, "").replace(PLACEHOLDER_SHA, "")
    if re.search(r"@[A-Za-z0-9:_-]+@", rest):
        die("catalogue table: unfilled placeholders")
    try:
        doc = tomllib.loads(raw.replace(PLACEHOLDER_SIZE, "0").replace(PLACEHOLDER_SHA, "0" * 64))
    except tomllib.TOMLDecodeError as e:
        die("catalogue table: not TOML (%s)" % e)
    if set(doc) != {"component"} or not isinstance(doc["component"], list) or len(doc["component"]) != 1:
        die("catalogue table: exactly one [[component]] table and nothing else")
    c = doc["component"][0]
    problem = component_problem(c)
    if problem:
        die("catalogue table: %s" % problem)
    if c["id"] not in IDS:
        die("catalogue table: id %s (one of %s)" % (c["id"], ", ".join(sorted(IDS))))
    source, word = IDS[c["id"]]
    if c["source"] != source:
        die("catalogue table: source %s for %s" % (c["source"], c["id"]))
    if stem != "%s%s-%s%s" % (PREFIX, m["version"], word, DEBARCH[m["arch"]]):
        die("archive %s is not the file name of %s %s %s" % (archive, c["id"], m["version"], m["arch"]))
    if (c["id"] == "foreign.android-apps") != ("android" in comp):
        die("only „Android apps“ has android = in its manifest")
    if c["id"] == "foreign.windows-programs" and "windows" not in parts:
        die("„Windows programs“ without Wine in the area")
    if c["id"] == "foreign.linux-programs" and parts:
        die("„Linux programs“ from an area with parts %s" % parts)
    expect = {"version": m["version"], "arch": m["arch"], "package": stem + ".uap",
              "archive": archive, "size_archive": size, "sha256_archive": digest,
              "size_installed": comp["unpacked"]}
    for key, want in expect.items():
        if c.get(key) != want:
            die("catalogue table: %s = %r, the manifest says %r" % (key, c.get(key), want))
    lost = [p for p in parts if p not in c.get("provides", []) and p != source]
    if lost:
        die("catalogue table: provides misses %s" % lost)
    print(c["id"], m["arch"], m["version"], stem)


def blocks(text):
    """Splits a catalogue into the text without components and the component tables' texts."""
    base, comps, cur = [], [], None
    for line in text.splitlines(keepends=True):
        if COMPONENT_HEADER.match(line):
            cur = [line]
            comps.append(cur)
        elif cur is not None and HEADER.match(line) and not SUB_HEADER.match(line):
            cur = None
            base.append(line)
        elif cur is not None:
            cur.append(line)
        else:
            base.append(line)
    return "".join(base), ["".join(b) for b in comps]


def parsed(block):
    doc = tomllib.loads(block)
    return doc["component"][0]


def files_of(c):
    return [c["package"], c["archive"]]


def validate_text(text):
    try:
        doc = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        die("catalogue: not TOML (%s)" % e)
    comps = doc.get("component", [])
    ids = [a.get("id") for a in doc.get("app", [])] + [c.get("id") for c in comps]
    for c in comps:
        problem = component_problem(c)
        if problem:
            die("catalogue: component %s: %s" % (c.get("id"), problem))
    if comps and len(ids) != len(set(ids)):
        die("catalogue: an id twice (apps and components share one set of ids)")
    if re.search(r"^[^#\n]*@(SIZE|SHA256):", text, re.M):
        die("catalogue: unfilled placeholders")
    return comps


def table_body(text):
    """A table from its [[component]] header on (comments before it would stay behind later)."""
    lines = text.splitlines(keepends=True)
    for i, line in enumerate(lines):
        if COMPONENT_HEADER.match(line):
            return "".join(lines[i:])
    die("no [[component]] table")


def joined(base, tables):
    out = base.rstrip("\n") + "\n" if base.strip() else base
    for t in tables:
        out += "\n" + table_body(t).strip("\n") + "\n"
    return out


def put(catalogue, table_path, out):
    base, comps = blocks(open(catalogue, encoding="utf-8").read())
    table = open(table_path, encoding="utf-8").read()
    new = parsed(table)
    keep = [b for b in comps if (parsed(b)["id"], parsed(b)["arch"]) != (new["id"], new["arch"])]
    text = joined(base, keep + [table])
    comps = validate_text(text)
    with open(out, "w", encoding="utf-8") as f:
        f.write(text)
    for c in comps:
        print("\n".join(files_of(c)))


def carry(old, new_path, *drop):
    new_text = open(new_path, encoding="utf-8").read()
    have = {(c["id"], c["arch"]) for c in tomllib.loads(new_text).get("component", [])}
    _, comps = blocks(open(old, encoding="utf-8").read())
    for gone in drop:
        if gone not in {parsed(b)["id"] for b in comps}:
            die("carry: %s is not a component of the current set" % gone)
        if gone in {i for i, _ in have}:
            die("carry: %s is removed and delivered at once" % gone)
    take = [b for b in comps if (parsed(b)["id"], parsed(b)["arch"]) not in have and parsed(b)["id"] not in drop]
    left = {i for i, _ in have} | {parsed(b)["id"] for b in take}
    parts = sorted(i for i in left if IDS.get(i, ("", ""))[0] in PARTS)
    if BASE_COMPONENT in drop and parts:
        die("carry: %s is needed by %s" % (BASE_COMPONENT, ", ".join(parts)))
    text = joined(new_text, take)
    validate_text(text)
    with open(new_path, "w", encoding="utf-8") as f:
        f.write(text)
    for b in take:
        print("\n".join(files_of(parsed(b))))


def app_blocks(text):
    """The app tables of a catalogue: each `[[app]]` with its `[app.…]`/`[[app.…]]` sub-tables."""
    apps, cur = [], None
    for line in text.splitlines(keepends=True):
        if APP_HEADER.match(line):
            cur = [line]
            apps.append(cur)
        elif cur is not None and HEADER.match(line) and not APP_SUB_HEADER.match(line):
            cur = None
        elif cur is not None:
            cur.append(line)
    return ["".join(b) for b in apps]


def carry_apps(old, new_path, *drop):
    new_text = open(new_path, encoding="utf-8").read()
    have = {a.get("id") for a in tomllib.loads(new_text).get("app", [])}
    old_blocks = app_blocks(open(old, encoding="utf-8").read())
    old_ids = {tomllib.loads(b)["app"][0].get("id") for b in old_blocks}
    for gone in drop:
        if not ID.match(gone) or gone not in old_ids:
            die("carry-apps: %s is not an app of the current set" % gone)
        if gone in have:
            die("carry-apps: %s is removed and delivered at once" % gone)
    take = []
    for block in old_blocks:
        app = tomllib.loads(block)["app"][0]
        if app.get("id") not in have and app.get("id") not in drop:
            if not ID.match(str(app.get("package", ""))):
                die("carry-apps: %s has no package file" % app.get("id"))
            take.append((app, block))
    text = new_text.rstrip("\n") + "\n"
    for _, block in take:
        text += "\n" + block.strip("\n") + "\n"
    validate_text(text)
    with open(new_path, "w", encoding="utf-8") as f:
        f.write(text)
    for app, _ in take:
        print(app["package"])


def fill(table_path, size, digest):
    if not size.isdigit() or int(size) > MAX_UAP or not SHA.match(digest):
        die("fill: the signed file is %s bytes (at most %d) / %s" % (size, MAX_UAP, digest))
    raw = open(table_path, encoding="utf-8").read()
    raw = raw.replace(PLACEHOLDER_SIZE, size).replace(PLACEHOLDER_SHA, digest)
    with open(table_path, "w", encoding="utf-8") as f:
        f.write(raw)


def files(catalogue):
    doc = tomllib.loads(open(catalogue, encoding="utf-8").read())
    validate_text(open(catalogue, encoding="utf-8").read())
    names = []
    for app in doc.get("app", []):
        if not ID.match(str(app.get("package", ""))):
            die("files: %s has no package file" % app.get("id"))
        names.append(app["package"])
    for c in doc.get("component", []):
        names.extend(files_of(c))
    print("\n".join(names))


def main(a):
    if len(a) in (4, 5) and a[0] == "check":
        check(*a[1:])
    elif len(a) == 4 and a[0] == "fill":
        fill(*a[1:])
    elif len(a) == 4 and a[0] == "put":
        put(*a[1:])
    elif len(a) >= 3 and a[0] == "carry":
        carry(*a[1:])
    elif len(a) >= 3 and a[0] == "carry-apps":
        carry_apps(*a[1:])
    elif len(a) == 2 and a[0] == "files":
        files(a[1])
    elif len(a) == 2 and a[0] == "validate":
        validate_text(open(a[1], encoding="utf-8").read())
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
