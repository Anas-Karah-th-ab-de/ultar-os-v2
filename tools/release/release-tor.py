#!/usr/bin/env python3
"""Release gate and change log of `release.yml` and `deliver.yml` (PRE-PRODUCTION-READY P4.10, P7.11; OFFEN-PLAN
7.28, 7.29).

  release-tor.py lieferung <sha> <kind> <channel>
      Whether a commit may be signed and handed out: asks GitHub (GH_TOKEN, GITHUB_REPOSITORY, GITHUB_API_URL) for
      the runs of `ci.yml` on `main` and exits 1 with the reason unless
        * the newest run on `main` of exactly this commit is finished and green (a run of a pull request with the
          same commit does not count: it skips the QEMU jobs);
        * for the kinds `os` and `update` the kernel chain really ran in it (a change of documents alone gives a
          green run whose QEMU jobs were all skipped);
        * for `os` and `update` on the channels `stable` and `lts` the last SERIE runs on `main` up to this commit
          were green with the kernel chain. Cancelled runs (replaced by a newer push) and runs without the kernel
          chain count neither way; a red one ends the series.
      One green run is no proof (gates that pass only sometimes, OFFEN-PLAN 7.28); 20 in a row and 14 nights stay
      the measure for production.
  release-tor.py changelog <tag> [<repo dir>]
      Markdown change log from the previous version tag (`v*`, not `archive/*`) to the tag (or HEAD
      when the tag does not exist yet): one line per commit subject, newest first, merge commits left
      out; with no earlier tag, the history up to the tag. Written to stdout (release notes, asset
      `CHANGELOG-<tag>.md`).
  release-tor.py --selbsttest
      the gate refuses red, missing, running, foreign-commit and outdated-green runs, a green run without the
      kernel chain and a series that is too short, and passes a green one; the change log stops at the previous tag and skips merges (temporary git repository).
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request

KERNEL_JOB = "Ultar kernel in QEMU"
KINDS = ("apps", "components", "update", "os", "models")
CHANNELS = ("stable", "beta", "preview", "lts")
# green main runs in a row (with the kernel chain) before an image or an update goes to these channels
SERIE = {"stable": 3, "lts": 3}
VERSION_TAG = re.compile(r"^v\d+\.\d+\.\d+(-rc\d+)?$")


def github(path: str) -> dict:
    api = os.environ.get("GITHUB_API_URL", "https://api.github.com")
    req = urllib.request.Request(f"{api}/repos/{os.environ['GITHUB_REPOSITORY']}/{path}", headers={
        "Authorization": f"Bearer {os.environ['GH_TOKEN']}", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


def kernel_ran(run: dict, get) -> bool:
    """The kernel chain ran in this green run (a skipped job has the conclusion `skipped`)."""
    jobs = get(f"actions/runs/{run['id']}/jobs?per_page=100").get("jobs", [])
    return any(j.get("name", "").startswith(KERNEL_JOB) and j.get("conclusion") == "success" for j in jobs)


def delivery_gate(sha: str, kind: str, channel: str, get) -> str | None:
    """None when the commit may be handed out, else the reason. `get` answers a path of the GitHub API."""
    if kind not in KINDS or channel not in CHANNELS:
        return f"unbekannte Lieferung: {kind} {channel}"
    runs = get("actions/workflows/ci.yml/runs?branch=main&per_page=100").get("workflow_runs", [])
    runs = [r for r in runs if r.get("head_branch") == "main" and r.get("event") != "pull_request"]
    runs.sort(key=lambda r: (r.get("created_at") or "", r.get("id") or 0), reverse=True)
    first = next((i for i, r in enumerate(runs) if r.get("head_sha") == sha), None)
    if first is None:
        return f"kein CI-Lauf auf main fuer {sha}"
    own = runs[first]
    if own.get("status") != "completed":
        return f"CI-Lauf {own['id']} laeuft noch ({own.get('status')})"
    if own.get("conclusion") != "success":
        return f"CI-Lauf {own['id']} endete mit {own.get('conclusion')}"
    if kind not in ("os", "update"):
        return None
    if not kernel_ran(own, get):
        return f"CI-Lauf {own['id']} ist gruen, aber ohne Kern-Kette (QEMU uebersprungen): CI von Hand auf main starten"
    need, have = SERIE.get(channel, 1), 1
    for r in runs[first + 1:]:
        if have >= need:
            break
        if r.get("status") != "completed" or r.get("conclusion") == "cancelled":
            continue
        if r.get("conclusion") != "success":
            return f"{have} gruene main-Laeufe in Folge, Kanal {channel} verlangt {need} (davor rot: Lauf {r['id']})"
        have += kernel_ran(r, get)
    if have < need:
        return f"{have} gruene main-Laeufe in Folge, Kanal {channel} verlangt {need}"
    return None


def git(repo: str, *args: str) -> str:
    return subprocess.run(["git", "-C", repo, *args], check=True, capture_output=True, text=True).stdout


def changelog(tag: str, repo: str) -> str:
    tags = [t for t in git(repo, "tag", "--list", "v*").split() if VERSION_TAG.match(t)]
    exists = tag in tags
    head = tag if exists else "HEAD"
    # the previous version tag: the newest one that is an ancestor of the head and not the head's own
    earlier = []
    for t in tags:
        if t == tag:
            continue
        ok = subprocess.run(["git", "-C", repo, "merge-base", "--is-ancestor", t, head], capture_output=True).returncode == 0
        if ok:
            earlier.append((int(git(repo, "log", "-1", "--format=%ct", t).strip() or 0), t))
    prev = max(earlier)[1] if earlier else None
    span = f"{prev}..{head}" if prev else head
    lines = git(repo, "log", "--no-merges", "--format=%h %s", span).splitlines()
    out = [f"# Ultar OS {tag}", ""]
    out.append(f"Aenderungen seit {prev}:" if prev else "Aenderungen (erste Version mit Tag):")
    out.append("")
    out += [f"- {l}" for l in lines] or ["- (keine)"]
    return "\n".join(out) + "\n"


def selftest() -> None:
    sha = "a" * 40

    def world(*runs):
        """The API over `runs`, newest first: (sha, conclusion or None while running, kernel job, more fields)."""
        listed, jobs = [], {}
        for i, (head, end, kern, more) in enumerate(runs):
            rid = 1000 - i
            listed.append({"id": rid, "head_sha": head, "head_branch": "main", "event": "push", "conclusion": end,
                           "status": "completed" if end else "in_progress", "created_at": f"2026-12-21T{23 - i:02}:00:00Z", **more})
            jobs[f"actions/runs/{rid}/jobs?per_page=100"] = {"jobs": [
                {"name": KERNEL_JOB + " (drivers, ring 3, bus)", "conclusion": kern}, {"name": "CI result", "conclusion": end}]}
        return lambda path: jobs[path] if path in jobs else {"workflow_runs": listed}

    def gate(kind, channel, *runs):
        return delivery_gate(sha, kind, channel, world(*runs))

    green, old = (sha, "success", "success", {}), ("b" * 40, "success", "success", {})
    red, stopped = ("c" * 40, "failure", "failure", {}), ("d" * 40, "cancelled", "cancelled", {})
    papers = ("e" * 40, "success", "skipped", {})
    # the commit itself
    assert gate("apps", "stable", green, red) is None
    assert gate("os", "beta", green, red) is None
    for end in ("failure", "cancelled", "timed_out", None):
        assert gate("apps", "beta", (sha, end, end, {}), old) is not None, end
    assert gate("apps", "beta", old) is not None                                        # no run of the commit
    assert gate("apps", "beta", (sha, "success", "success", {"event": "pull_request"})) is not None
    assert gate("apps", "beta", (sha, "failure", "failure", {}), green) is not None     # red after green (night run)
    assert gate("apps", "beta", green, (sha, "failure", "failure", {})) is None         # green after red
    assert gate("apps", "beta", red, green) is None                                     # a later commit is red
    assert gate("os", "beta", (sha, "success", "skipped", {}), old) is not None         # documents only
    assert gate("apps", "beta", (sha, "success", "skipped", {}), old) is None
    # the series of the channel
    assert SERIE["stable"] == 3
    assert gate("os", "stable", green, old, old) is None
    assert gate("update", "lts", green, stopped, old, papers, old, red) is None
    assert gate("os", "stable", green, old) is not None
    assert gate("os", "stable", green, old, red, old) is not None
    assert gate("update", "stable", green, papers, papers, papers) is not None
    assert gate("os", "nightly", green, old, old) is not None
    assert gate("firmware", "stable", green, old, old) is not None
    with tempfile.TemporaryDirectory() as d:
        env = {**os.environ, "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        def g(*a, when=None):
            e = dict(env)
            if when:
                e["GIT_AUTHOR_DATE"] = e["GIT_COMMITTER_DATE"] = when
            subprocess.run(["git", "-C", d, *a], check=True, capture_output=True, env=e)
        g("init", "-q", "-b", "main")
        g("commit", "-q", "--allow-empty", "-m", "erste", when="2026-01-01T00:00:00")
        g("tag", "v0.1.0")
        g("tag", "archive/alt")
        g("commit", "-q", "--allow-empty", "-m", "zweite", when="2026-01-02T00:00:00")
        g("checkout", "-q", "-b", "seite")
        g("commit", "-q", "--allow-empty", "-m", "dritte", when="2026-01-03T00:00:00")
        g("checkout", "-q", "main")
        g("merge", "-q", "--no-ff", "-m", "Merge seite", "seite", when="2026-01-04T00:00:00")
        text = changelog("v0.2.0", d)
        assert "seit v0.1.0" in text, text
        assert "zweite" in text and "dritte" in text, text
        assert "erste" not in text and "Merge" not in text, text
        g("tag", "v0.2.0")
        g("commit", "-q", "--allow-empty", "-m", "vierte", when="2026-01-05T00:00:00")
        text = changelog("v0.2.0", d)
        assert "seit v0.1.0" in text and "vierte" not in text, text
        text = changelog("v0.3.0", d)
        assert "seit v0.2.0" in text and "vierte" in text and "zweite" not in text, text
        first = changelog("v0.1.0", d)
        assert "erste Version" in first and "erste" in first, first
    print("release-tor: Selbsttest ok")


def main(argv: list[str]) -> int:
    if argv[:1] == ["--selbsttest"]:
        selftest()
        return 0
    if argv[:1] == ["lieferung"] and len(argv) == 4:
        reason = delivery_gate(*argv[1:], github)
        if reason:
            print(f"::error::release-tor: {reason}")
            return 1
        print(f"release-tor: {argv[2]} {argv[3]} aus {argv[1]} erlaubt")
        return 0
    if argv[:1] == ["changelog"] and len(argv) in (2, 3):
        sys.stdout.write(changelog(argv[1], argv[2] if len(argv) == 3 else "."))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
