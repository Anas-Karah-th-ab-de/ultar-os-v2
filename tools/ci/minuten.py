#!/usr/bin/env python3
"""GitHub's minutes this repository uses (docs/archiv/integration/ci.md "Minutenverbrauch").

  minuten.py [--tage N] [--grenze M]   the last N days (default 7) of every workflow: minutes on GitHub's runners and on
                                       the own ones per kind of run and job, extrapolated to 30 days; what the stored
                                       artefacts take. Exit 1 when the 30 days pass M (default 2000, GitHub Free)
  minuten.py --selbsttest              the counting on fixed jobs, without the network

Counted as GitHub bills: every job by itself, begun minutes up; Windows twice. A job that never got a runner (skipped, or
cancelled while it waited) costs nothing; every attempt of a run counts. Reads with `gh api` (GITHUB_REPOSITORY or the
checkout's origin); changes nothing.
"""
import collections
import concurrent.futures
import datetime
import json
import math
import os
import re
import subprocess
import sys

HOSTED = ("ubuntu-", "windows-", "macos-")


def when(text):
    return datetime.datetime.fromisoformat(text.replace("Z", "+00:00"))


def hosted(job):
    return any(l.startswith(HOSTED) for l in job.get("labels") or [])


def minutes(job):
    """Billed minutes of one job (own runners: the same measure, for comparison)."""
    if job.get("conclusion") == "skipped" or not job.get("runner_name") or not job.get("completed_at"):
        return 0
    seconds = (when(job["completed_at"]) - when(job["started_at"])).total_seconds()
    factor = 2 if any(l.startswith("windows-") for l in job.get("labels") or []) else 1
    return math.ceil(max(seconds, 1) / 60) * factor


def kind(run):
    name = run["path"].split("/")[-1].removesuffix(".yml")
    if name != "ci":
        return name
    if run["event"] == "pull_request":
        return "ci: Zug" if (run["head_branch"] or "").startswith("offen/zug-") else "ci: Pull Request"
    return {"push": "ci: main", "schedule": "ci: Nacht"}.get(run["event"], "ci: von Hand")


def count(runs):
    """{kind: {"laeufe": n, "github": {job: minutes}, "eigen": minutes}} of [(run, jobs)]."""
    out = {}
    for run, jobs in runs:
        k = out.setdefault(kind(run), {"laeufe": 0, "github": collections.Counter(), "eigen": 0})
        k["laeufe"] += 1
        for job in jobs:
            if hosted(job):
                k["github"][re.sub(r" \(.*", "", job["name"])] += minutes(job)
            else:
                k["eigen"] += minutes(job)
    return out


def report(kinds, days, limit):
    month = 30 / days
    lines = [f"| Lauf | Läufe | GitHub (min) | je 30 Tage | eigene Runner (min) | größte Jobs auf GitHub |", "|---|---|---|---|---|---|"]
    total = own = 0
    for name, k in sorted(kinds.items(), key=lambda t: -sum(t[1]["github"].values())):
        used = sum(k["github"].values())
        total, own = total + used, own + k["eigen"]
        top = ", ".join(f"{j} {m}" for j, m in k["github"].most_common(4) if m)
        lines.append(f"| {name} | {k['laeufe']} | {used} | {round(used * month)} | {k['eigen']} | {top or '–'} |")
    projected = round(total * month)
    lines.append(f"| **zusammen** | {sum(k['laeufe'] for k in kinds.values())} | {total} | **{projected}** | {own} | |")
    lines += ["", f"MINUTEN: {projected} von {limit} je 30 Tage ({days} Tage gemessen) - {'OK' if projected <= limit else 'ZU VIEL'}"]
    return "\n".join(lines), projected <= limit


def gh(path):
    for attempt in (1, 2, 3):
        r = subprocess.run(["gh", "api", path], capture_output=True, text=True)
        if r.returncode == 0:
            return json.loads(r.stdout)
    raise SystemExit(f"minuten.py: gh api {path}: {r.stderr.strip()[-200:]}")


def pages(path, key):
    out = []
    for page in range(1, 100):
        part = gh(f"{path}{'&' if '?' in path else '?'}per_page=100&page={page}")[key]
        out += part
        if len(part) < 100:
            break
    return out


def repository():
    if os.environ.get("GITHUB_REPOSITORY"):
        return os.environ["GITHUB_REPOSITORY"]
    url = subprocess.run(["git", "remote", "get-url", "origin"], capture_output=True, text=True, check=True).stdout.strip()
    return "/".join(re.split(r"[/:]", url.removesuffix(".git"))[-2:])


def selbsttest():
    def job(start, end, **more):
        return {"name": "Fuzzing (x)", "conclusion": "success", "runner_name": "r", "labels": ["ubuntu-24.04"],
                "started_at": f"2026-12-22T10:{start}Z", "completed_at": f"2026-12-22T10:{end}Z", **more}
    cases = [
        ("a second is a minute", minutes(job("00:00", "00:01")), 1),
        ("begun minutes count", minutes(job("00:00", "02:01")), 3),
        ("full minutes", minutes(job("00:00", "02:00")), 2),
        ("Windows twice", minutes(job("00:00", "02:00", labels=["windows-2025"])), 4),
        ("skipped", minutes(job("00:00", "00:00", conclusion="skipped")), 0),
        ("cancelled while waiting", minutes(job("00:00", "05:00", conclusion="cancelled", runner_name="")), 0),
        ("cancelled while running", minutes(job("00:00", "05:00", conclusion="cancelled")), 5),
        ("own runner", hosted(job("00:00", "01:00", labels=["self-hosted", "qemu-8"])), False),
    ]
    run = {"path": ".github/workflows/ci.yml", "event": "pull_request", "head_branch": "offen/zug-1"}
    got = count([(run, [job("00:00", "03:00"), job("00:00", "09:00", labels=["self-hosted"])]), (run | {"head_branch": "x"}, [])])
    cases += [("kinds", (dict(got["ci: Zug"]["github"]), got["ci: Zug"]["eigen"], got["ci: Pull Request"]["laeufe"]), ({"Fuzzing": 3}, 9, 1)),
              ("30 days", report(got, 1, 2000)[1], True), ("above the limit", report(got, 1, 89)[1], False)]
    wrong = [f"FAIL  {n}: {g!r} statt {w!r}" for n, g, w in cases if g != w]
    print("\n".join(wrong + [f"MINUTEN-SELBSTTEST: {'FEHLER' if wrong else 'ALLES OK'} ({len(cases)} Faelle)"]))
    return 1 if wrong else 0


def main(argv):
    if "--selbsttest" in argv:
        return selbsttest()
    days = float(argv[argv.index("--tage") + 1]) if "--tage" in argv else 7
    limit = int(argv[argv.index("--grenze") + 1]) if "--grenze" in argv else 2000
    repo = f"repos/{repository()}"
    since = (datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=days)).strftime("%Y-%m-%dT%H:%M:%SZ")
    runs = []
    for wf in pages(f"{repo}/actions/workflows", "workflows"):   # per workflow: a listing ends at 1000 runs
        if wf["path"].startswith(".github/"):
            runs += pages(f"{repo}/actions/workflows/{wf['id']}/runs?created=>={since}", "workflow_runs")

    def jobs(run):
        out = []
        for attempt in range(1, run["run_attempt"] + 1):
            out += pages(f"{repo}/actions/runs/{run['id']}/attempts/{attempt}/jobs", "jobs")
        return out
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        text, ok = report(count(zip(runs, pool.map(jobs, runs))), days, limit)
    print(text)
    sizes = collections.Counter()
    for a in pages(f"{repo}/actions/artifacts", "artifacts"):
        if not a["expired"]:
            sizes[a["name"]] += a["size_in_bytes"]
    print(f"Artefakte: {sum(sizes.values()) / 1e6:.0f} MB gespeichert (GitHub Free: 500 MB) - größte: "
          + ", ".join(f"{n} {s / 1e6:.0f}" for n, s in sizes.most_common(5)))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
