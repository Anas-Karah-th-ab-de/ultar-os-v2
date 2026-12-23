#!/usr/bin/env python3
"""Did this job already pass for this tree in the merge train that this push merged? (tools/ci/bestanden.sh)

Yes only when all of it holds: the pushed commit is a merge, the merged head (second parent) has exactly the tree of
the checkout (TREE), and a CI run of a pull request from this repository's branch `offen/zug-*` (full depth) on that
head has the job JOB_NAME with the conclusion `success`. Prints the run's address, exit 0; anything else, any error
included: exit 1 – the job then runs. `--selbsttest` checks the decision without the network.
"""
import json
import os
import sys
import urllib.request


def frage(pfad):
    req = urllib.request.Request(
        os.environ.get("GITHUB_API_URL", "https://api.github.com") + "/repos/" + os.environ["GITHUB_REPOSITORY"] + "/" + pfad,
        headers={"Authorization": "Bearer " + os.environ["GH_TOKEN"], "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=20) as r:
        return json.load(r)


def finde(sha, tree, name, repo, get):
    commit = get(f"git/commits/{sha}")
    eltern = [p["sha"] for p in commit["parents"]]
    if commit["tree"]["sha"] != tree or len(eltern) != 2:
        return None
    kopf = eltern[1]
    if get(f"git/commits/{kopf}")["tree"]["sha"] != tree:
        return None
    for lauf in get(f"actions/workflows/ci.yml/runs?head_sha={kopf}&event=pull_request&per_page=20")["workflow_runs"]:
        if lauf["head_sha"] != kopf or not (lauf.get("head_branch") or "").startswith("offen/zug-"):
            continue
        if (lauf.get("head_repository") or {}).get("full_name") != repo:
            continue
        jobs = get(f"actions/runs/{lauf['id']}/jobs?per_page=100")["jobs"]
        if any(j["name"] == name and j["conclusion"] == "success" for j in jobs):
            return lauf["html_url"]
    return None


def selbsttest():
    repo, name = "a/b", "Kernel gates in QEMU (part 1 of 5)"

    def welt(**anders):
        w = {"eltern": 2, "kopfbaum": "T", "zweig": "offen/zug-1", "repo": repo, "ende": "success", "job": name, **anders}
        antwort = {
            "git/commits/M": {"tree": {"sha": "T"}, "parents": [{"sha": "A"}, {"sha": "K"}][: w["eltern"]]},
            "git/commits/K": {"tree": {"sha": w["kopfbaum"]}},
            "actions/workflows/ci.yml/runs?head_sha=K&event=pull_request&per_page=20": {"workflow_runs": [
                {"id": 7, "head_sha": "K", "head_branch": w["zweig"], "head_repository": {"full_name": w["repo"]}, "html_url": "U"}]},
            "actions/runs/7/jobs?per_page=100": {"jobs": [{"name": w["job"], "conclusion": w["ende"]}]}}
        return lambda pfad: antwort[pfad]

    def fall(**anders):
        return finde("M", "T", name, repo, welt(**anders))

    assert fall() == "U"
    for anders in ({"eltern": 1}, {"kopfbaum": "X"}, {"zweig": "offen/x"}, {"repo": "fremd/b"}, {"ende": "failure"},
                   {"ende": "skipped"}, {"job": name.replace("1 of", "2 of")}):
        assert fall(**anders) is None, anders
    assert finde("M", "ANDERS", name, repo, welt()) is None
    print("ZUG-BESTANDEN-SELBSTTEST: ALLES OK (9 Faelle)")


if __name__ == "__main__":
    if sys.argv[1:] == ["--selbsttest"]:
        selbsttest()
        sys.exit(0)
    try:
        treffer = finde(os.environ["GITHUB_SHA"], os.environ["TREE"], os.environ["JOB_NAME"], os.environ["GITHUB_REPOSITORY"], frage)
    except Exception as e:  # the job runs then
        print(f"zug_bestanden.py: {type(e).__name__}: {e}", file=sys.stderr)
        treffer = None
    if not treffer:
        sys.exit(1)
    print(treffer)
