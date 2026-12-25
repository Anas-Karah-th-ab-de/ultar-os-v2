#!/usr/bin/env python3
"""GitHub side of the delivery (tools/release/deliver.sh, docs/archiv/integration/delivery.md). Standard library only.

  unpack <upload.zip> <dir>
        the builder's ZIP (tools/release/pack-upload.sh), flat, with the rules of the release server's agent:
        plain names, regular files, at most 400 entries and 6 GiB
  index store <set-dir> <out> --commit C --catalog-tool <component-catalog.py> [--previous <ultar-delivery.json>]
        a signed store set (publish-store.sh / publish-component.sh): its files into <out> (flat asset names) and
        ultar-delivery.json; every file the catalogue names that the set does not hold must be in the previous
        release's index and is referred to there (the release that holds it); so is the list of revoked keys
  index update <dir> <out> --commit C
        the bundle and <bundle>.json of publish-update.sh (ULTAR_UPDATE_OUT)
  index os <downloads-dir> <out> --version V --commit C
        the installation media of publish-release.sh (ULTAR_DOWNLOADS): files, SSHSIG, ultar-allowed-signers
  index models <dir> <out> --commit C [--parts <dir>]
        one signed model pack manifest (<id>.modelpack.toml and .sig, deliver.sh models); with --parts every part it
        names, from that directory (all of them, or it stops); without, the parts are not in the release – they
        reach devices on sticks (tools/release/model-stick.sh)
  current <dir>
        the newest published store release: its ultar-delivery.json and ultar-catalog.toml into <dir>; prints its
        tag (nothing when there is none)
  publish <out>
        a draft release in ULTAR_RELEASE_REPO named by ultar-delivery.json's tag, every file of <out> as an asset
        (ultar-delivery.json last), then published; on any error the draft is deleted again

ultar-delivery.json (format ultar-delivery-v1): kind (store, update, os, models), tag, created, commit, files: the path a
device asks for -> {asset, size, sha256} or {release, asset, size, sha256} (a file of an earlier release), and for
kind update an object `update`, for kind os an object `os`, for kind models an object `models` (id, version, tier, size, complete:
whether the parts are in the release). The portal (codecraft-platform) serves only paths named
there, from the release named there.

Environment of current and publish: ULTAR_RELEASE_REPO (owner/name; must be PRIVATE), ULTAR_RELEASE_TOKEN (fine-grained,
contents read/write on that repository only), GITHUB_API_URL (default https://api.github.com). publish to github.com
takes only signatures of the delivery's keys: ULTAR_SIGNER must be tools/release/dienst-signer.sh (the owner's signing
service on the runner `ultar-signer`, sign-dienst.py), secret-signer.sh (keys as secrets of the environment
ultar-release) or kms-signer.sh (AWS KMS).
"""
import datetime
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

FORMAT = "ultar-delivery-v1"
INDEX = "ultar-delivery.json"
NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,149}$")
SHA = re.compile(r"^[0-9a-f]{64}$")
# GitHub: every release asset must be smaller than 2 GiB
MAX_ASSET = (2 << 30) - 1
REVOKED = ("ultar-revoked.list", "ultar-revoked.list.sig")


def die(msg):
    sys.exit("GH-DELIVER: FEHLER (%s)" % msg)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def now():
    return datetime.datetime.now(datetime.timezone.utc)


# ---------------------------------------------------------------------------------------------- unpack


def unpack(src, dest):
    limit, left = 400, 6 << 30
    with zipfile.ZipFile(src) as z:
        infos = [i for i in z.infolist() if not i.filename.endswith("/")]
        if not infos or len(infos) > limit:
            die("zip: entry count")
        first = infos[0].filename.split("/")[0] + "/"
        # one top directory (a ZIP made of a folder) is dropped – only a plain name, never ".."
        prefix = first if NAME.match(first[:-1]) and all(i.filename.startswith(first) for i in infos) else ""
        seen = set()
        for i in infos:
            name = i.filename[len(prefix):]
            if not NAME.match(name) or ".." in name or name in seen:
                die("zip: name %r" % i.filename)
            if stat.S_ISLNK(i.external_attr >> 16):
                die("zip: link " + name)
            seen.add(name)
            with z.open(i) as r, open(os.path.join(dest, name), "xb") as w:
                while True:
                    chunk = r.read(1 << 20)
                    if not chunk:
                        break
                    left -= len(chunk)
                    if left < 0:
                        die("zip: more than 6 GiB")
                    w.write(chunk)


# ---------------------------------------------------------------------------------------------- index


def asset_name(path):
    name = path.replace("/", "--")
    if not NAME.match(name) or ".." in path:
        die("file name %r" % path)
    return name


def put_file(src, out, path, files):
    """Copies (hard-links) src into out under the asset name of path and records it."""
    name = asset_name(path)
    if any(e.get("asset") == name and "release" not in e for e in files.values()):
        die("asset name twice: " + name)
    dst = os.path.join(out, name)
    try:
        os.link(src, dst)
    except OSError:
        shutil.copyfile(src, dst)
    size = os.path.getsize(dst)
    if size > MAX_ASSET:
        die("%s: %d bytes (GitHub takes at most 2 GiB per file)" % (path, size))
    files[path] = {"asset": name, "size": size, "sha256": sha256_file(dst)}


def write_index(out, doc):
    doc["format"] = FORMAT
    doc["created"] = now().strftime("%Y-%m-%dT%H:%M:%SZ")
    tmp = os.path.join(out, INDEX + ".part")
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(doc, f, ensure_ascii=False, indent=1, sort_keys=True)
        f.write("\n")
    os.replace(tmp, os.path.join(out, INDEX))
    print("GH-DELIVER: %s %s (%d files)" % (INDEX, doc["tag"], len(doc["files"])))


def load_index(path):
    doc = json.load(open(path, encoding="utf-8"))
    if doc.get("format") != FORMAT or not isinstance(doc.get("files"), dict) or not doc.get("tag"):
        die("%s is not an %s index" % (path, FORMAT))
    return doc


def index_store(set_dir, out, commit, tool, previous):
    os.makedirs(out, exist_ok=True)
    files = {}
    for root, dirs, names in os.walk(set_dir):
        dirs.sort()
        for n in sorted(names):
            full = os.path.join(root, n)
            if os.path.islink(full) or not os.path.isfile(full):
                die("not a regular file: " + full)
            put_file(full, out, os.path.relpath(full, set_dir).replace(os.sep, "/"), files)
    if "ultar-catalog.toml" not in files or "ultar-catalog.toml.sig" not in files:
        die("the set has no signed catalogue")
    named = subprocess.run([sys.executable, "-I", tool, "files", os.path.join(set_dir, "ultar-catalog.toml")],
                           check=True, capture_output=True, text=True).stdout.split()
    prev = load_index(previous) if previous else None
    carry = [n for n in named if n not in files]
    carry += [n for n in REVOKED if n not in files and prev and n in prev["files"]]
    for n in carry:
        if not prev or n not in prev["files"]:
            die("the catalogue names %s, which neither this set nor the previous store release holds" % n)
        e = dict(prev["files"][n])
        e.setdefault("release", prev["tag"])
        files[n] = e
        print("GH-DELIVER: %s stays in %s" % (n, e["release"]))
        if n.endswith(".uap"):   # its SBOM and provenance stay with it (nachweis.py)
            for k, own in prev["files"].items():
                if k.startswith("nachweise/%s." % n[:-4]):
                    files[k] = {"release": prev["tag"], **own}
    tag = "store-" + now().strftime("%Y%m%d-%H%M%S")
    write_index(out, {"kind": "store", "tag": tag, "commit": commit, "files": files})


def index_update(src, out, commit):
    os.makedirs(out, exist_ok=True)
    metas = [n for n in os.listdir(src) if n.endswith(".uup.json")]
    if len(metas) != 1:
        die("expected one <bundle>.uup.json in %s, found %d" % (src, len(metas)))
    meta = json.load(open(os.path.join(src, metas[0]), encoding="utf-8"))
    for k in ("channel", "version", "arch", "edition", "roothash", "sig", "file", "size", "sha256"):
        if k not in meta:
            die("%s: %s missing" % (metas[0], k))
    bundle = os.path.join(src, meta["file"])
    if meta["file"] + ".json" != metas[0] or not os.path.isfile(bundle):
        die("the bundle of " + metas[0])
    files = {}
    if os.path.realpath(src) == os.path.realpath(out):
        size = os.path.getsize(bundle)
        files[meta["file"]] = {"asset": asset_name(meta["file"]), "size": size, "sha256": sha256_file(bundle)}
        if size > MAX_ASSET:
            die("%s: %d bytes (GitHub takes at most 2 GiB per file)" % (meta["file"], size))
        os.remove(os.path.join(src, metas[0]))
    else:
        put_file(bundle, out, meta["file"], files)
    e = files[meta["file"]]
    if (e["size"], e["sha256"]) != (meta["size"], meta["sha256"]):
        die("the bundle is not the one %s describes" % metas[0])
    upd = {k: meta[k] for k in ("channel", "version", "arch", "edition", "roothash", "sig", "file", "size", "sha256")}
    tag = "update-%s-%s-%s-%s" % (meta["version"], meta["edition"], meta["arch"], meta["channel"])
    write_index(out, {"kind": "update", "tag": tag, "commit": commit, "files": files, "update": upd})


def index_os(dl, out, version, commit):
    os.makedirs(out, exist_ok=True)
    rels = json.load(open(os.path.join(dl, "releases.json"), encoding="utf-8")).get("releases", [])
    rel = [r for r in rels if r.get("version") == version]
    if len(rel) != 1:
        die("releases.json holds no release %s" % version)
    rel = rel[0]
    files, listed = {}, []
    for f in rel["files"]:
        n = f["name"]
        src = os.path.join(dl, version, n)
        put_file(src, out, n, files)
        put_file(src + ".sig", out, n + ".sig", files)
        if (files[n]["size"], files[n]["sha256"]) != (f["size"], f["sha256"]):
            die("%s is not the file releases.json lists" % n)
        listed.append({"name": n, "size": f["size"], "sha256": f["sha256"], "sig": n + ".sig"})
    put_file(os.path.join(dl, "ultar-allowed-signers"), out, "ultar-allowed-signers", files)
    osd = {"version": version, "date": rel["date"], "channel": rel["channel"], "notes": rel["notes"], "files": listed}
    write_index(out, {"kind": "os", "tag": "os-v" + version, "commit": commit, "files": files, "os": osd})


def index_models(src, out, commit, parts=None):
    import tomllib
    os.makedirs(out, exist_ok=True)
    mans = [n for n in os.listdir(src) if n.endswith(".modelpack.toml")]
    if len(mans) != 1 or sorted(os.listdir(src)) != sorted([mans[0], mans[0] + ".sig"]):
        die("expected exactly <id>.modelpack.toml and its .sig in " + src)
    m = tomllib.load(open(os.path.join(src, mans[0]), "rb"))
    mid, ver, tier = m.get("id", ""), m.get("version", ""), m.get("tier", "")
    if mans[0] != mid + ".modelpack.toml" or not re.match(r"^[a-z0-9][a-z0-9._-]{0,63}$", mid) \
            or not re.match(r"^[0-9A-Za-z.+-]{1,32}$", ver):
        die("id/version of " + mans[0])
    files = {}
    for n in mans[0], mans[0] + ".sig":
        put_file(os.path.join(src, n), out, "ultar-models/" + n, files)
    named = [p for f in m.get("file", []) for p in f.get("parts", [])]
    if parts:
        # each part once (two files may share one), and only what the signed manifest names
        for p in dict.fromkeys(named):
            if not SHA.match(p) or not os.path.isfile(os.path.join(parts, p)):
                die("part %s of %s is missing in %s" % (p, mid, parts))
            put_file(os.path.join(parts, p), out, "ultar-models/" + p, files)
            if files["ultar-models/" + p]["sha256"] != p:
                die("part %s has other bytes" % p)
    # complete: a device can fetch the pack; otherwise its parts come on a stick
    md = {"id": mid, "version": ver, "tier": tier, "complete": bool(parts and named),
          "size": sum(f.get("size", 0) for f in m.get("file", []))}
    write_index(out, {"kind": "models", "tag": "models-%s-%s" % (mid, ver), "commit": commit, "files": files,
                      "models": md})


# ---------------------------------------------------------------------------------------------- GitHub


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class GitHub:
    def __init__(self):
        self.repo = os.environ.get("ULTAR_RELEASE_REPO", "")
        if not re.match(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$", self.repo):
            die("ULTAR_RELEASE_REPO: owner/name")
        self.token = os.environ.get("ULTAR_RELEASE_TOKEN", "")
        if not self.token:
            die("ULTAR_RELEASE_TOKEN missing")
        self.api = os.environ.get("GITHUB_API_URL", "https://api.github.com").rstrip("/")
        self.opener = urllib.request.build_opener(NoRedirect)

    def call(self, method, url, body=None, headers=None, raw=False):
        if not url.startswith("http"):
            url = self.api + url
        h = {"Authorization": "Bearer " + self.token, "Accept": "application/vnd.github+json",
             "X-GitHub-Api-Version": "2022-11-28", "User-Agent": "ultar-delivery"}
        h.update(headers or {})
        data = body
        if isinstance(body, (dict, list)):
            data = json.dumps(body).encode()
            h["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=data, method=method, headers=h)
        try:
            with self.opener.open(req, timeout=600) as r:
                payload = r.read()
                return r.status, (payload if raw else (json.loads(payload) if payload else None))
        except urllib.error.HTTPError as e:
            if e.code in (301, 302, 303, 307, 308) and raw:
                return e.code, e.headers.get("Location", "")
            return e.code, e.read()[:500]

    def must(self, method, url, body=None, headers=None, want=(200, 201)):
        code, out = self.call(method, url, body, headers)
        if code not in want:
            die("%s %s: HTTP %d %s" % (method, url.split("?")[0], code, out))
        return out

    def check_private(self):
        repo = self.must("GET", "/repos/" + self.repo)
        if repo.get("private") is not True or repo.get("visibility", "private") != "private":
            die("%s is not private; the delivery goes only to a private repository" % self.repo)

    def releases(self):
        out, page = [], 1
        while page <= 20:
            batch = self.must("GET", "/repos/%s/releases?per_page=100&page=%d" % (self.repo, page))
            out += batch
            if len(batch) < 100:
                break
            page += 1
        return out

    def download(self, asset_id, dst):
        code, out = self.call("GET", "/repos/%s/releases/assets/%d" % (self.repo, asset_id),
                              headers={"Accept": "application/octet-stream"}, raw=True)
        if code in (301, 302, 303, 307, 308):
            # the storage URL is signed itself: no token goes there
            req = urllib.request.Request(out, headers={"User-Agent": "ultar-delivery"})
            with urllib.request.urlopen(req, timeout=600) as r, open(dst, "wb") as w:
                shutil.copyfileobj(r, w, 1 << 20)
        elif code == 200:
            with open(dst, "wb") as w:
                w.write(out)
        else:
            die("asset %d: HTTP %d" % (asset_id, code))


def current(dest):
    gh = GitHub()
    gh.check_private()
    stores = [r for r in gh.releases()
              if r["tag_name"].startswith("store-") and not r["draft"] and not r["prerelease"]]
    if not stores:
        return
    rel = max(stores, key=lambda r: r["tag_name"])
    assets = {a["name"]: a for a in rel["assets"]}
    if INDEX not in assets:
        die("%s has no %s" % (rel["tag_name"], INDEX))
    os.makedirs(dest, exist_ok=True)
    gh.download(assets[INDEX]["id"], os.path.join(dest, INDEX))
    doc = load_index(os.path.join(dest, INDEX))
    cat = doc["files"].get("ultar-catalog.toml")
    if doc["tag"] != rel["tag_name"] or not cat or "release" in cat or cat["asset"] not in assets:
        die("%s: the index does not belong to the release" % rel["tag_name"])
    gh.download(assets[cat["asset"]]["id"], os.path.join(dest, "ultar-catalog.toml"))
    if sha256_file(os.path.join(dest, "ultar-catalog.toml")) != cat["sha256"]:
        die("%s: the catalogue is not the one the index names" % rel["tag_name"])
    print(rel["tag_name"])


def check_signer(api):
    signer = os.path.basename(os.environ.get("ULTAR_SIGNER", ""))
    if urllib.parse.urlparse(api).hostname == "api.github.com" and signer not in ("dienst-signer.sh", "secret-signer.sh", "kms-signer.sh"):
        die("a release on GitHub is signed only through tools/release/dienst-signer.sh, secret-signer.sh or kms-signer.sh (ULTAR_SIGNER=%s)" % signer)


def upload(gh, rel, path, name, size):
    base = rel["upload_url"].split("{")[0]
    url = base + "?name=" + urllib.parse.quote(name)
    for attempt in range(3):
        with open(path, "rb") as f:
            code, out = gh.call("POST", url, body=f, headers={
                "Content-Type": "application/octet-stream", "Content-Length": str(size)})
        if code == 201 and isinstance(out, dict) and out.get("size") == size:
            return
        # a failed upload can leave an asset of that name behind: remove it, then try again
        for a in gh.must("GET", "/repos/%s/releases/%d/assets?per_page=100" % (gh.repo, rel["id"])):
            if a["name"] == name:
                gh.call("DELETE", "/repos/%s/releases/assets/%d" % (gh.repo, a["id"]))
        time.sleep(2 * (attempt + 1))
    die("upload of %s failed: HTTP %d %s" % (name, code, out))


def publish(out):
    doc = load_index(os.path.join(out, INDEX))
    gh = GitHub()
    check_signer(gh.api)
    gh.check_private()
    own = sorted(e["asset"] for e in doc["files"].values() if "release" not in e)
    present = sorted(n for n in os.listdir(out) if n != INDEX)
    if own != present:
        die("the directory does not hold exactly the index's own files: %s / %s" % (own, present))
    for e in doc["files"].values():
        if "release" not in e and (os.path.getsize(os.path.join(out, e["asset"])) != e["size"]
                                   or sha256_file(os.path.join(out, e["asset"])) != e["sha256"]):
            die("%s changed after the index was written" % e["asset"])
    code, _ = gh.call("GET", "/repos/%s/releases/tags/%s" % (gh.repo, urllib.parse.quote(doc["tag"])))
    if code != 404:
        die("release %s exists already (HTTP %d); a release is never replaced" % (doc["tag"], code))
    body = "Ultar OS delivery (%s), commit %s.\n\nSigned in GitHub Actions with the keys of the key service; " \
           "devices check every signature themselves. Served only through the portal." % (doc["kind"], doc["commit"])
    rel = gh.must("POST", "/repos/%s/releases" % gh.repo,
                  {"tag_name": doc["tag"], "name": doc["tag"], "body": body, "draft": True, "prerelease": False})
    try:
        for name in own + [INDEX]:
            p = os.path.join(out, name)
            upload(gh, rel, p, name, os.path.getsize(p))
            print("GH-DELIVER: uploaded %s" % name)
        done = gh.must("PATCH", "/repos/%s/releases/%d" % (gh.repo, rel["id"]), {"draft": False})
    except SystemExit:
        gh.call("DELETE", "/repos/%s/releases/%d" % (gh.repo, rel["id"]))
        raise
    print("GH-DELIVER: OK %s (%d files) %s" % (doc["tag"], len(own) + 1, done.get("html_url", "")))


# ---------------------------------------------------------------------------------------------- main


def opt(args, name, default=None):
    if name in args:
        i = args.index(name)
        if i + 1 >= len(args):
            die(name + " needs a value")
        return args[i + 1]
    return default


def main(a):
    if len(a) == 3 and a[0] == "unpack":
        unpack(a[1], a[2])
    elif len(a) >= 4 and a[0] == "index":
        commit = opt(a, "--commit", "unknown")
        if a[1] == "store":
            index_store(a[2], a[3], commit, opt(a, "--catalog-tool") or die("--catalog-tool"), opt(a, "--previous"))
        elif a[1] == "update":
            index_update(a[2], a[3], commit)
        elif a[1] == "os":
            index_os(a[2], a[3], opt(a, "--version") or die("--version"), commit)
        elif a[1] == "models":
            index_models(a[2], a[3], commit, opt(a, "--parts"))
        else:
            sys.exit(__doc__)
    elif len(a) == 2 and a[0] == "current":
        current(a[1])
    elif len(a) == 2 and a[0] == "publish":
        publish(a[1])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
