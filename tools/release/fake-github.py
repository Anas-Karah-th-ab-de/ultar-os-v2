#!/usr/bin/env python3
"""Stand-in for the part of GitHub's REST API the delivery uses, for the tests only (tools/release/test-deliver.sh,
tools/release/sign-chain-staging.sh CHAIN=delivery). Releases and assets live in memory and in <dir>.

  fake-github.py <dir> <port-file> [--public]

Writes the port it listens on (127.0.0.1) into <port-file>. Every API and upload call needs
`Authorization: Bearer test-token`; a download of an asset answers 302 to a storage URL that refuses any
Authorization header (as GitHub's storage does), and serves Range requests. --public: the repository says it is
public. Paths: /repos/<o>/<r>, …/releases (GET list, POST), …/releases/<id> (PATCH, DELETE), …/releases/tags/<t>,
…/releases/<id>/assets, …/releases/assets/<id> (GET, DELETE), /uploads/repos/<o>/<r>/releases/<id>/assets?name=,
/storage/<id>.
"""
import json
import os
import re
import sys
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TOKEN = "test-token"
LOCK = threading.Lock()
STATE = {"releases": [], "next": 1000}


def nid():
    STATE["next"] += 1
    return STATE["next"]


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        pass

    def send(self, code, body=b"", ctype="application/json", headers=None):
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def authed(self):
        if self.headers.get("Authorization") != "Bearer " + TOKEN:
            self.send(401, {"message": "Bad credentials"})
            return False
        return True

    def body(self):
        n = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(n) if n else b""

    def rel_view(self, r):
        host = "http://%s" % self.headers.get("Host")
        return {"id": r["id"], "tag_name": r["tag_name"], "name": r["name"], "draft": r["draft"],
                "prerelease": r["prerelease"], "body": r["body"], "created_at": r["created_at"],
                "upload_url": "%s/uploads%s/releases/%d/assets{?name,label}" % (host, REPO_PATH, r["id"]),
                "html_url": "%s/%s/releases/tag/%s" % (host, REPO_PATH, r["tag_name"]),
                "assets": [{"id": a["id"], "name": a["name"], "size": a["size"], "state": "uploaded"}
                           for a in r["assets"]]}

    def find(self, rid):
        return next((r for r in STATE["releases"] if r["id"] == rid), None)

    def asset(self, aid):
        for r in STATE["releases"]:
            for a in r["assets"]:
                if a["id"] == aid:
                    return r, a
        return None, None

    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        m = re.match(r"^/storage/(\d+)$", u.path)
        if m:
            if self.headers.get("Authorization"):
                return self.send(400, b"<Error>Only one auth mechanism allowed</Error>", "application/xml")
            _, a = self.asset(int(m.group(1)))
            if not a:
                return self.send(404, b"")
            data = open(a["path"], "rb").read()
            rng = self.headers.get("Range")
            mr = re.match(r"^bytes=(\d+)-(\d*)$", rng or "")
            if mr:
                start = int(mr.group(1))
                end = int(mr.group(2)) if mr.group(2) else len(data) - 1
                if start >= len(data):
                    return self.send(416, b"", "application/octet-stream")
                end = min(end, len(data) - 1)
                return self.send(206, data[start:end + 1], "application/octet-stream",
                                 {"Content-Range": "bytes %d-%d/%d" % (start, end, len(data)),
                                  "Accept-Ranges": "bytes"})
            return self.send(200, data, "application/octet-stream", {"Accept-Ranges": "bytes"})
        if not self.authed():
            return
        p = u.path
        with LOCK:
            if p == REPO_PATH:
                return self.send(200, {"full_name": REPO, "private": not PUBLIC,
                                       "visibility": "public" if PUBLIC else "private"})
            if p == REPO_PATH + "/releases":
                q = urllib.parse.parse_qs(u.query)
                per, page = int(q.get("per_page", ["30"])[0]), int(q.get("page", ["1"])[0])
                rels = sorted(STATE["releases"], key=lambda r: r["id"], reverse=True)
                return self.send(200, [self.rel_view(r) for r in rels[(page - 1) * per:page * per]])
            m = re.match(r"^%s/releases/tags/(.+)$" % re.escape(REPO_PATH), p)
            if m:
                tag = urllib.parse.unquote(m.group(1))
                r = next((r for r in STATE["releases"] if r["tag_name"] == tag and not r["draft"]), None)
                return self.send(200, self.rel_view(r)) if r else self.send(404, {"message": "Not Found"})
            m = re.match(r"^%s/releases/(\d+)/assets$" % re.escape(REPO_PATH), p)
            if m:
                r = self.find(int(m.group(1)))
                return self.send(200, self.rel_view(r)["assets"]) if r else self.send(404, {})
            m = re.match(r"^%s/releases/assets/(\d+)$" % re.escape(REPO_PATH), p)
            if m:
                _, a = self.asset(int(m.group(1)))
                if not a:
                    return self.send(404, {"message": "Not Found"})
                if self.headers.get("Accept") == "application/octet-stream":
                    host = "http://%s" % self.headers.get("Host")
                    return self.send(302, b"", headers={"Location": "%s/storage/%d" % (host, a["id"])})
                return self.send(200, {"id": a["id"], "name": a["name"], "size": a["size"]})
        self.send(404, {"message": "Not Found"})

    def do_POST(self):
        if not self.authed():
            return
        u = urllib.parse.urlparse(self.path)
        data = self.body()
        with LOCK:
            if u.path == REPO_PATH + "/releases":
                req = json.loads(data)
                if any(r["tag_name"] == req["tag_name"] for r in STATE["releases"]):
                    return self.send(422, {"message": "already_exists"})
                r = {"id": nid(), "tag_name": req["tag_name"], "name": req.get("name", ""), "body": req.get("body", ""),
                     "draft": bool(req.get("draft")), "prerelease": bool(req.get("prerelease")),
                     "created_at": "2026-12-12T00:00:00Z", "assets": []}
                STATE["releases"].append(r)
                return self.send(201, self.rel_view(r))
            m = re.match(r"^/uploads%s/releases/(\d+)/assets$" % re.escape(REPO_PATH), u.path)
            if m:
                r = self.find(int(m.group(1)))
                name = urllib.parse.parse_qs(u.query).get("name", [""])[0]
                if not r or not name or any(a["name"] == name for a in r["assets"]):
                    return self.send(422, {"message": "bad upload"})
                a = {"id": nid(), "name": name, "size": len(data)}
                a["path"] = os.path.join(DIR, str(a["id"]))
                open(a["path"], "wb").write(data)
                r["assets"].append(a)
                return self.send(201, {"id": a["id"], "name": name, "size": len(data), "state": "uploaded"})
        self.send(404, {"message": "Not Found"})

    def do_PATCH(self):
        if not self.authed():
            return
        m = re.match(r"^%s/releases/(\d+)$" % re.escape(REPO_PATH), self.path)
        req = json.loads(self.body() or b"{}")
        with LOCK:
            r = self.find(int(m.group(1))) if m else None
            if not r:
                return self.send(404, {"message": "Not Found"})
            for k in ("draft", "prerelease", "name", "body"):
                if k in req:
                    r[k] = req[k]
            return self.send(200, self.rel_view(r))

    def do_DELETE(self):
        if not self.authed():
            return
        with LOCK:
            m = re.match(r"^%s/releases/(\d+)$" % re.escape(REPO_PATH), self.path)
            if m and self.find(int(m.group(1))):
                STATE["releases"] = [r for r in STATE["releases"] if r["id"] != int(m.group(1))]
                return self.send(204, b"")
            m = re.match(r"^%s/releases/assets/(\d+)$" % re.escape(REPO_PATH), self.path)
            if m:
                r, a = self.asset(int(m.group(1)))
                if a:
                    r["assets"].remove(a)
                    return self.send(204, b"")
        self.send(404, {"message": "Not Found"})


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    DIR, PORT_FILE = sys.argv[1], sys.argv[2]
    PUBLIC = "--public" in sys.argv[3:]
    REPO = os.environ.get("ULTAR_RELEASE_REPO", "owner/ultar-lieferung")
    REPO_PATH = "/repos/" + REPO
    os.makedirs(DIR, exist_ok=True)
    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    with open(PORT_FILE + ".part", "w") as f:
        f.write(str(srv.server_address[1]))
    os.replace(PORT_FILE + ".part", PORT_FILE)
    srv.serve_forever()
