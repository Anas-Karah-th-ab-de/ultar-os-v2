#!/usr/bin/env python3
"""For every job of tools/ci/betroffen.py: the commit of the newest CI run on main in which that job passed.

The job `changes` compares a push to main per job against this commit (docs/archiv/integration/ci.md "Base per job"):
a job that passed at commit X need not run again when nothing of its area changed since X – even if another
job of that run failed. Reads the GitHub API with GH_TOKEN (actions:read), GITHUB_REPOSITORY and GITHUB_API_URL;
looks at the newest 40 finished runs of main (push, nightly, "Run workflow"; cancelled ones too – a job that passed
in them passed). A job that main did not start because the merged train had passed it for the same tree
(tools/ci/zug_bestanden.py) counts as passed at that commit. Writes {"<job>": "<sha>", ...} to stdout; a job without a pass is left out (the caller's base
applies). Any error: exit 1 and nothing on stdout (the caller then compares the whole run as before).
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python3 -I leaves the script's folder out
from zug_bestanden import NAMES, alle, bestanden, frage  # noqa: E402

EVENTS = ("push", "schedule", "workflow_dispatch")


def passes(runs, repo, get):
    """{job: sha of the newest run in which it passed}; runs newest first."""
    found = {}
    for run in runs:
        if run["event"] not in EVENTS or run["head_branch"] != "main":
            continue
        jobs = get(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
        skipped = [job for job, name in NAMES.items() if job not in found
                   and any(j["name"].startswith(name) and j["conclusion"] == "skipped" for j in jobs)]
        for job, name in NAMES.items():
            if job not in found and bestanden(jobs, name):
                found[job] = run["head_sha"]
        if skipped and run["event"] == "push":
            zug = alle(run["head_sha"], None, repo, get)
            found.update({job: run["head_sha"] for job in skipped if job in zug})
        if len(found) == len(NAMES):
            break
    return found


def selbsttest():
    def lauf(nr, sha, ereignis="push", zweig="main"):
        return {"id": nr, "head_sha": sha, "event": ereignis, "head_branch": zweig}

    fuzz, test = "Fuzzing (cargo-fuzz)", "Clippy, tests, i18n"
    antwort = {
        "actions/runs/3/jobs?per_page=100": {"jobs": [{"name": fuzz, "conclusion": "skipped"}, {"name": test, "conclusion": "failure"}]},
        "actions/runs/2/jobs?per_page=100": {"jobs": [{"name": fuzz, "conclusion": "success"}, {"name": test, "conclusion": "success"}]},
        "git/commits/C": {"tree": {"sha": "T"}, "parents": [{"sha": "B"}, {"sha": "K"}]},
        "git/commits/K": {"tree": {"sha": "T"}},
        "actions/workflows/ci.yml/runs?head_sha=K&event=pull_request&per_page=20": {"workflow_runs": [
            {"id": 7, "head_sha": "K", "head_branch": "offen/zug-1", "head_repository": {"full_name": "a/b"}, "html_url": "U"}]},
        "actions/runs/7/jobs?per_page=100": {"jobs": [{"name": fuzz, "conclusion": "success"}, {"name": test, "conclusion": "success"}]}}
    runs = [lauf(9, "X", "pull_request", "x"), lauf(3, "C"), lauf(2, "B")]
    # the skipped job counts at C through the train; the one that failed at C does not, whatever the train said
    assert passes(runs, "a/b", antwort.__getitem__) == {"fuzz": "C", "test": "B"}
    antwort["git/commits/K"]["tree"]["sha"] = "ANDERS"
    assert passes(runs, "a/b", antwort.__getitem__) == {"fuzz": "B", "test": "B"}
    print("LETZTER-ERFOLG-SELBSTTEST: ALLES OK (2 Faelle)")


def main():
    runs = frage("actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=40")["workflow_runs"]
    found = passes(runs, os.environ["GITHUB_REPOSITORY"], frage)
    json.dump(found, sys.stdout)
    print()
    for job in NAMES:
        print(f"letzter_erfolg: {job}: {found.get(job, '– (base of the run)')[:12]}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--selbsttest"]:
        selbsttest()
        sys.exit(0)
    try:
        sys.exit(main())
    except Exception as e:  # fail open: the caller compares the whole run as before
        print(f"letzter_erfolg.py: {type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(1)
