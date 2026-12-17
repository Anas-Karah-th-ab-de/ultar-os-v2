#!/usr/bin/env python3
"""For every job of tools/ci/betroffen.py: the commit of the newest CI run on main in which that job passed.

The job `changes` compares a push to main per job against this commit (docs/integration/ci.md "Base per job"):
a job that passed at commit X need not run again when nothing of its area changed since X – even if another
job of that run failed. Reads the GitHub API with GH_TOKEN (actions:read), GITHUB_REPOSITORY and GITHUB_API_URL;
looks at the newest 40 finished runs of main (push, nightly, "Run workflow"; cancelled ones too – a job that passed
in them passed). Writes {"<job>": "<sha>", ...} to stdout; a job without a pass is left out (the caller's base
applies). Any error: exit 1 and nothing on stdout (the caller then compares the whole run as before).
"""

import json
import os
import sys
import urllib.request

# output name of betroffen.py -> start of the job's name in ci.yml
NAMES = {
    "test": "Clippy, tests, i18n",
    "design": "Design conformance",
    "static": "Static aarch64 build",
    "sign_chain": "Signing chain",
    "supply_chain": "Supply chain",
    "reproducible": "Reproducible builds",
    "repro_image": "Reproducible image (compare the builders)",
    "kernel": "Ultar kernel in QEMU",
    "installer": "Graphical installation",
    "vmware": "VMware disk",
    "apps_kern": "Every system app",
    "fuzz": "Fuzzing",
}
EVENTS = ("push", "schedule", "workflow_dispatch")


def api(path):
    req = urllib.request.Request(
        os.environ.get("GITHUB_API_URL", "https://api.github.com") + path,
        headers={"Authorization": "Bearer " + os.environ["GH_TOKEN"], "Accept": "application/vnd.github+json"},
    )
    with urllib.request.urlopen(req, timeout=20) as r:
        return json.load(r)


def main():
    repo = os.environ["GITHUB_REPOSITORY"]
    runs = api(f"/repos/{repo}/actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=40")
    found = {}
    for run in runs["workflow_runs"]:
        if run["event"] not in EVENTS or run["head_branch"] != "main":
            continue
        jobs = api(f"/repos/{repo}/actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
        for job, name in NAMES.items():
            if job not in found and any(j["name"].startswith(name) and j["conclusion"] == "success" for j in jobs):
                found[job] = run["head_sha"]
        if len(found) == len(NAMES):
            break
    json.dump(found, sys.stdout)
    print()
    for job in NAMES:
        print(f"letzter_erfolg: {job}: {found.get(job, '– (base of the run)')[:12]}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as e:  # fail open: the caller compares the whole run as before
        print(f"letzter_erfolg.py: {type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(1)
