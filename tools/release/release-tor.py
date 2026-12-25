#!/usr/bin/env python3
"""Release gate and change log of `release.yml` and `deliver.yml` (PRE-PRODUCTION-READY P4.10, P7.11; OFFEN-PLAN
7.28, 7.29).

  release-tor.py lieferung <sha> <kind> <channel>
      Whether a commit may be signed and handed out: asks GitHub (GH_TOKEN, GITHUB_REPOSITORY, GITHUB_API_URL; on a person's
      computer without them the login of `gh`, repository from the clone's origin) for the runs of `ci.yml` on `main` and exits 1 with the reason unless
        * the newest run on `main` of exactly this commit is finished and green (a run of a pull request with the
          same commit does not count: it skips the QEMU jobs);
        * for the kinds `os` and `update` the kernel chain really ran in it (a change of documents alone gives a
          green run whose QEMU jobs were all skipped);
        * for `os` and `update` on the channels `stable` and `lts` the last SERIE runs on `main` up to this commit
          were green with the kernel chain. Cancelled runs (replaced by a newer push) and runs without the kernel
          chain count neither way; a red one ends the series.
      One green run is no proof (gates that pass only sometimes, OFFEN-PLAN 7.28).
  release-tor.py stufe <sha> vorab|stable|produktion
      The three stages of a release; each asks for everything the one before asks for. Exit 1 with every open point.
        vorab       the gate above for beta: this commit's main run is green, with the kernel chain
        stable      the gate above for stable: SERIE main runs in a row
        produktion  PROD_SERIE main runs in a row, green at the first attempt and with the kernel chain; PROD_NAECHTE
                    nights in a row of stabilitaet.yml, each with every one of its runs green, the last one not older
                    than PROD_ALTER hours; the root of the start chain is offline (freigabe.sh wurzel)
      Neither way in the series: a run that was cancelled (unless a job in it had failed: that is a red run) or whose
      kernel chain was skipped. A night that is missing, cancelled, skipped or repeated ends the nights.
  release-tor.py stand [<sha>]
      the counters today (default: the newest commit of main) and what is missing for each stage; exit 0
  release-tor.py changelog <tag> [<repo dir>]
      Markdown change log from the previous version tag (`v*`, not `archive/*`) to the tag (or HEAD
      when the tag does not exist yet): one line per commit subject, newest first, merge commits left
      out; with no earlier tag, the history up to the tag. Written to stdout (release notes, asset
      `CHANGELOG-<tag>.md`).
  release-tor.py --selbsttest
      the gate refuses red, missing, running, foreign-commit and outdated-green runs, a green run without the
      kernel chain and a series that is too short, and passes a green one; the change log stops at the previous tag and skips merges (temporary git repository).
"""
import datetime
import json
import os
import pathlib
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
# "Produktion" (OFFEN-PLAN 7.26-7.30): the owner's measure of 19.12.2026
PROD_SERIE, PROD_NAECHTE, PROD_ALTER = 20, 14, 36
NIGHT_JOB, NIGHT_RUNS = "Kernel chain, run ", 5
STAGES = ("vorab", "stable", "produktion")
ROOT = pathlib.Path(__file__).resolve().parents[2]
VERSION_TAG = re.compile(r"^v\d+\.\d+\.\d+(-rc\d+)?$")


def repository() -> str:
    """owner/name: from the workflow, else from the clone's origin."""
    if os.environ.get("GITHUB_REPOSITORY"):
        return os.environ["GITHUB_REPOSITORY"]
    url = subprocess.run(["git", "remote", "get-url", "origin"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    found = re.search(r"github\.com[:/]([\w.-]+/[\w.-]+?)(?:\.git)?/?$", url)
    if not found:
        sys.exit("release-tor: GITHUB_REPOSITORY=<owner>/<name> is not set and origin is not on GitHub")
    return found[1]


def github(path: str) -> dict:
    if not os.environ.get("GH_TOKEN"):   # the token stays with `gh`
        try:
            r = subprocess.run(["gh", "api", f"repos/{repository()}/{path}"], capture_output=True, text=True)
        except FileNotFoundError:
            sys.exit("release-tor: neither GH_TOKEN nor the program gh")
        if r.returncode:
            sys.exit(f"release-tor: gh api: {(r.stderr or r.stdout).strip()[:300]}")
        return json.loads(r.stdout)
    api = os.environ.get("GITHUB_API_URL", "https://api.github.com")
    req = urllib.request.Request(f"{api}/repos/{repository()}/{path}", headers={
        "Authorization": f"Bearer {os.environ['GH_TOKEN']}", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


def kernel_ran(run: dict, get) -> bool:
    """The kernel chain ran in this green run (a skipped job has the conclusion `skipped`)."""
    jobs = get(f"actions/runs/{run['id']}/jobs?per_page=100").get("jobs", [])
    return any(j.get("name", "").startswith(KERNEL_JOB) and j.get("conclusion") == "success" for j in jobs)


def main_runs(get, pages: int = 1) -> list:
    """The runs of ci.yml on main, newest first."""
    runs = []
    for page in range(1, pages + 1):
        more = f"&page={page}" if page > 1 else ""
        part = get(f"actions/workflows/ci.yml/runs?branch=main&per_page=100{more}").get("workflow_runs", [])
        runs += part
        if len(part) < 100:
            break
    runs = [r for r in runs if r.get("head_branch") == "main" and r.get("event") != "pull_request"]
    return sorted(runs, key=lambda r: (r.get("created_at") or "", r.get("id") or 0), reverse=True)


def jobs_of(run: dict, get) -> list:
    return get(f"actions/runs/{run['id']}/jobs?per_page=100").get("jobs", [])


def series(sha: str, get) -> tuple[int, str]:
    """(green main runs in a row up to <sha>, why it ends there), counted as the stage `produktion` counts."""
    runs = main_runs(get, 5)
    first = next((i for i, r in enumerate(runs) if r.get("head_sha") == sha), None)
    if first is None:
        return 0, f"kein CI-Lauf auf main fuer {sha}"
    have = 0
    for i, r in enumerate(runs[first:]):
        if have == PROD_SERIE:
            return have, "erreicht"
        end = r.get("conclusion")
        if i == 0 and (r.get("status") != "completed" or end != "success"):
            return 0, f"Lauf {r['id']} dieses Commits: {end or r.get('status')}"
        if r.get("status") != "completed":
            continue
        if end == "cancelled":
            if any(j.get("conclusion") == "failure" for j in jobs_of(r, get)):
                return have, f"davor rot: Lauf {r['id']} (abgebrochen, ein Job war rot)"
            continue
        if end != "success":
            return have, f"davor rot: Lauf {r['id']} ({end})"
        if (r.get("run_attempt") or 1) > 1:
            return have, f"davor nicht im ersten Versuch gruen: Lauf {r['id']} ({r['run_attempt']}. Versuch)"
        have += kernel_ran(r, get)
    return have, "erreicht" if have >= PROD_SERIE else "aeltere Laeufe gibt es nicht"


def nights(get, now: datetime.datetime) -> tuple[int, str]:
    """(green nights of stabilitaet.yml in a row, why it ends there): one a day, the last not older than PROD_ALTER."""
    by_day = {}
    for r in get("actions/workflows/stabilitaet.yml/runs?branch=main&event=schedule&per_page=100").get("workflow_runs", []):
        if r.get("event") == "schedule" and r.get("head_branch") == "main":
            by_day.setdefault(r["created_at"][:10], []).append(r)
    done = [d for d, rs in by_day.items() if all(r.get("status") == "completed" for r in rs)]
    if not done:
        return 0, "keine Nacht gelaufen"
    day = datetime.date.fromisoformat(max(done))
    newest = max(datetime.datetime.fromisoformat(r["created_at"].replace("Z", "+00:00")) for r in by_day[day.isoformat()])
    if now - newest > datetime.timedelta(hours=PROD_ALTER):
        return 0, f"die letzte Nacht ist vom {day} (aelter als {PROD_ALTER} h)"
    have = 0
    while have < PROD_NAECHTE:
        for r in by_day.get(day.isoformat(), [None]):
            if r is None:
                return have, f"{day}: keine Nacht"
            if r.get("conclusion") != "success":
                return have, f"{day}: {r.get('conclusion') or r.get('status')} (Lauf {r['id']})"
            if (r.get("run_attempt") or 1) > 1:
                return have, f"{day}: erst im {r['run_attempt']}. Versuch gruen (Lauf {r['id']})"
            green = sum(j.get("name", "").startswith(NIGHT_JOB) and j.get("conclusion") == "success" for j in jobs_of(r, get))
            if green < NIGHT_RUNS:
                return have, f"{day}: nur {green} von {NIGHT_RUNS} Laeufen gruen (Lauf {r['id']})"
        have += 1
        day -= datetime.timedelta(days=1)
    return have, "erreicht"


def root_offline() -> str | None:
    """None when no root of the start chain is an online key, else the reason (freigabe.sh wurzel)."""
    r = subprocess.run(["bash", str(ROOT / "tools/release/freigabe.sh"), "wurzel"], capture_output=True, text=True)
    return None if r.returncode == 0 else (r.stderr.strip().splitlines() or ["freigabe.sh wurzel: abgelehnt"])[-1]


def counters(sha: str, get, now: datetime.datetime, root=root_offline) -> list:
    """[(name, have, need, why)] of the stage `produktion`; the root counts 0 or 1."""
    reason = root()
    return [("gruene main-Laeufe in Folge", *_with(series(sha, get), PROD_SERIE)),
            ("gruene Naechte in Folge", *_with(nights(get, now), PROD_NAECHTE)),
            ("Wurzel der Startkette offline", int(reason is None), 1, reason or "erreicht")]


def _with(counted: tuple[int, str], need: int) -> tuple[int, int, str]:
    return counted[0], need, counted[1]


def stage_gate(sha: str, stage: str, get, now: datetime.datetime, root=root_offline) -> list:
    """The open points of <stage>; empty: reached. Every stage keeps the gate of the one before."""
    if stage not in STAGES:
        return [f"unbekannte Stufe: {stage}"]
    reason = delivery_gate(sha, "os", "beta" if stage == "vorab" else "stable", get)
    points = [reason] if reason else []
    if stage == "produktion":
        points += [f"{name}: {have} von {need} ({why})" for name, have, need, why in counters(sha, get, now, root) if have < need]
    return points


def delivery_gate(sha: str, kind: str, channel: str, get) -> str | None:
    """None when the commit may be handed out, else the reason. `get` answers a path of the GitHub API."""
    if kind not in KINDS or channel not in CHANNELS:
        return f"unbekannte Lieferung: {kind} {channel}"
    runs = main_runs(get)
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
    # the stage `produktion`
    now = datetime.datetime(2026, 12, 21, 12, tzinfo=datetime.timezone.utc)
    fine = {"end": "success", "jobs": 5}

    def prod(runs, week, wurzel=None):
        """Open points for <sha>: `runs` as in world(), `week` {days back: night, None when missing}."""
        base, listed, jobs = world(*runs), [], {}
        for back in range(20):
            n = week.get(back, fine)
            if n is None:
                continue
            day = now.date() - datetime.timedelta(days=back)
            listed.append({"id": 5000 + back, "event": "schedule", "head_branch": "main", "conclusion": n["end"], "status": "completed",
                           "created_at": f"{day}T03:41:00Z", "run_attempt": n.get("versuch", 1)})
            jobs[f"actions/runs/{5000 + back}/jobs?per_page=100"] = {"jobs": [
                {"name": f"{NIGHT_JOB}{i + 1}", "conclusion": "success" if i < n["jobs"] else "skipped"} for i in range(5)]}

        def get(path):
            if path in jobs:
                return jobs[path]
            return {"workflow_runs": listed} if "stabilitaet.yml" in path else base(path)
        return stage_gate(sha, "produktion", get, now, lambda: wurzel)

    twenty = [green] + [old] * 19
    assert prod(twenty, {}) == []
    assert prod([green, stopped, papers] + [old] * 19, {}) == []                        # neither way
    open_points = {
        "19 runs": (prod(twenty[:-1], {}), "19 von 20"),
        "a cancelled run instead of a green one": (prod(twenty[:-1] + [stopped], {}), "19 von 20"),
        "a skipped kernel chain instead of a green one": (prod(twenty[:-1] + [papers], {}), "19 von 20"),
        "a red run": (prod(twenty[:10] + [red] + [old] * 19, {}), "10 von 20"),
        "a red job in a cancelled run": (prod(twenty[:10] + [("d" * 40, "cancelled", "failure", {})] + [old] * 19, {}), "10 von 20"),
        "green at the second attempt": (prod(twenty[:4] + [("b" * 40, "success", "success", {"run_attempt": 2})] + [old] * 19, {}), "4 von 20"),
        "13 nights": (prod(twenty, {13: None}), "13 von 14"),
        "a night missing in between": (prod(twenty, {5: None}), "5 von 14"),
        "a cancelled night": (prod(twenty, {3: {"end": "cancelled", "jobs": 5}}), "3 von 14"),
        "a skipped night": (prod(twenty, {3: {"end": "skipped", "jobs": 0}}), "3 von 14"),
        "a night with four of five runs": (prod(twenty, {2: {"end": "success", "jobs": 4}}), "2 von 14"),
        "a repeated night": (prod(twenty, {2: {"end": "success", "jobs": 5, "versuch": 2}}), "2 von 14"),
        "nights that are too old": (prod(twenty, {0: None, 1: None}), "aelter als"),
        "no night at all": (prod(twenty, {i: None for i in range(20)}), "keine Nacht"),
        "the root is online": (prod(twenty, {}, "Wurzel = Online-Schluessel"), "0 von 1"),
    }
    for name, (points, text) in open_points.items():
        assert len(points) == 1 and text in points[0], (name, points)
    # a stage never asks for less than the one before
    short = world(green, old, red)
    assert stage_gate(sha, "vorab", short, now) == [] and stage_gate(sha, "stable", short, now) != []
    assert any("Kanal stable" in p for p in stage_gate(sha, "produktion", short, now, lambda: None))
    assert stage_gate(sha, "vorab", world((sha, "success", "skipped", {})), now) != []
    assert stage_gate(sha, "fertig", short, now) != []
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
    now = datetime.datetime.now(datetime.timezone.utc)
    if argv[:1] == ["stufe"] and len(argv) == 3:
        points = stage_gate(argv[1], argv[2], github, now)
        for p in points:
            print(f"OFFEN {p}")
        print(f"RELEASE-STUFE {argv[2]}: {'ERREICHT' if not points else 'NICHT ERREICHT'} ({argv[1]})")
        return 1 if points else 0
    if argv[:1] == ["stand"] and len(argv) <= 2:
        sha = argv[1] if len(argv) == 2 else github("commits/main")["sha"]
        print(f"Commit {sha}, {now:%d.%m.%Y %H:%M} UTC")
        for name, have, need, why in counters(sha, github, now):
            print(f"{name}: {have} von {need} ({why})")
        for stage in STAGES:
            points = stage_gate(sha, stage, github, now)
            print(f"Stufe {stage}: {'erreicht' if not points else 'offen - ' + '; '.join(points)}")
        return 0
    if argv[:1] == ["changelog"] and len(argv) in (2, 3):
        sys.stdout.write(changelog(argv[1], argv[2] if len(argv) == 3 else "."))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
