#!/usr/bin/env python3
"""Which jobs already passed for this tree in the merge train that this push merged? (docs/archiv/integration/ci.md "Merge-Zug")

A job counts only when all of it holds: the pushed commit is a merge, the merged head (second parent) has exactly the
tree of the checkout (TREE), and a CI run of a pull request from this repository's branch `offen/zug-*` (full depth) on
that head has the job with the conclusion `success`.

  zug_bestanden.py            one job (JOB_NAME, the QEMU jobs' tools/ci/bestanden.sh): prints the run's address, exit 0;
                              anything else, any error included: exit 1 - the job then runs
  zug_bestanden.py --jobs     every job of ZUG_JOBS: prints {"<job>": "<address of the run>"} (possibly empty), exit 0;
                              any error: exit 1 (the job `changes` then starts them all). betroffen.py --bestanden
                              takes the file
  zug_bestanden.py --selbsttest   the decision without the network
"""
import json
import os
import sys
import urllib.request

# output name of betroffen.py -> start of the job's name in ci.yml (also read by letzter_erfolg.py)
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
    "own": "Crates outside the workspace",
}
# Jobs that main does not start again after a train. Not the QEMU jobs: they do start on main and take the train's
# result in their own first step (bestanden.sh) - release-tor.py wants to see the job `Ultar kernel in QEMU` succeed in
# the main run itself. Not supply_chain: its answer (advisories) also changes without a change of the tree.
ZUG_JOBS = ("test", "design", "static", "sign_chain", "reproducible", "repro_image", "fuzz", "own")


def frage(pfad):
    req = urllib.request.Request(
        os.environ.get("GITHUB_API_URL", "https://api.github.com") + "/repos/" + os.environ["GITHUB_REPOSITORY"] + "/" + pfad,
        headers={"Authorization": "Bearer " + os.environ["GH_TOKEN"], "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=20) as r:
        return json.load(r)


def zuglaeufe(sha, tree, repo, get):
    """[(address, jobs)] of the full-depth runs of the train that the merge <sha> brought in, when both have <tree>
    (None: the tree of <sha> itself)."""
    commit = get(f"git/commits/{sha}")
    eltern = [p["sha"] for p in commit["parents"]]
    tree = tree or commit["tree"]["sha"]
    if commit["tree"]["sha"] != tree or len(eltern) != 2:
        return []
    kopf = eltern[1]
    if get(f"git/commits/{kopf}")["tree"]["sha"] != tree:
        return []
    out = []
    for lauf in get(f"actions/workflows/ci.yml/runs?head_sha={kopf}&event=pull_request&per_page=20")["workflow_runs"]:
        if lauf["head_sha"] != kopf or not (lauf.get("head_branch") or "").startswith("offen/zug-"):
            continue
        if (lauf.get("head_repository") or {}).get("full_name") != repo:
            continue
        out.append((lauf["html_url"], get(f"actions/runs/{lauf['id']}/jobs?per_page=100")["jobs"]))
    return out


def finde(sha, tree, name, repo, get):
    for url, jobs in zuglaeufe(sha, tree, repo, get):
        if any(j["name"] == name and j["conclusion"] == "success" for j in jobs):
            return url
    return None


def bestanden(jobs, name):
    """The job passed: there is one, and every one of that name (a matrix has several) ended with success."""
    enden = [j["conclusion"] for j in jobs if j["name"].startswith(name)]
    return bool(enden) and all(e == "success" for e in enden)


def alle(sha, tree, repo, get):
    out = {}
    for url, jobs in zuglaeufe(sha, tree, repo, get):
        for job in ZUG_JOBS:
            if job not in out and bestanden(jobs, NAMES[job]):
                out[job] = url
    # the compared images hold kernel, loader and every program: the train left the job `reproducible` out for them
    if "repro_image" in out:
        out.setdefault("reproducible", out["repro_image"])
    return out


def selbsttest():
    repo, name = "a/b", "Kernel gates in QEMU (part 1 of 5)"

    def welt(jobs=None, **anders):
        w = {"eltern": 2, "kopfbaum": "T", "zweig": "offen/zug-1", "repo": repo, "ende": "success", "job": name, **anders}
        antwort = {
            "git/commits/M": {"tree": {"sha": "T"}, "parents": [{"sha": "A"}, {"sha": "K"}][: w["eltern"]]},
            "git/commits/K": {"tree": {"sha": w["kopfbaum"]}},
            "actions/workflows/ci.yml/runs?head_sha=K&event=pull_request&per_page=20": {"workflow_runs": [
                {"id": 7, "head_sha": "K", "head_branch": w["zweig"], "head_repository": {"full_name": w["repo"]}, "html_url": "U"}]},
            "actions/runs/7/jobs?per_page=100": {"jobs": [
                {"name": n, "conclusion": e} for n, e in (jobs or [(w["job"], w["ende"])])]}}
        return lambda pfad: antwort[pfad]

    def fall(**anders):
        return finde("M", "T", name, repo, welt(**anders))

    assert fall() == "U"
    for anders in ({"eltern": 1}, {"kopfbaum": "X"}, {"zweig": "offen/x"}, {"repo": "fremd/b"}, {"ende": "failure"},
                   {"ende": "skipped"}, {"job": name.replace("1 of", "2 of")}):
        assert fall(**anders) is None, anders
    assert finde("M", "ANDERS", name, repo, welt()) is None
    # --jobs: only what passed; skipped, failed, cancelled and the QEMU and advisory jobs are left out
    zug = [("Clippy, tests, i18n", "success"), ("Design conformance (artboards vs. implementation)", "failure"),
           ("Static aarch64 build", "skipped"), ("Fuzzing (cargo-fuzz, coverage-guided)", "success"),
           ("Reproducible image (builder a, own)", "success"), ("Reproducible image (compare the builders)", "cancelled"),
           ("Ultar kernel in QEMU (drivers, ring 3, bus)", "success"), ("Supply chain (advisories, licences, SBOM)", "success")]
    assert alle("M", "T", repo, welt(zug)) == {"test": "U", "fuzz": "U"}
    assert alle("M", None, repo, welt(zug)) == {"test": "U", "fuzz": "U"}
    assert alle("M", "ANDERS", repo, welt(zug)) == {}
    abbild = [("Reproducible image (compare the builders)", "success"), ("Reproducible builds (kernel, loader, programs)", "skipped")]
    assert alle("M", "T", repo, welt(abbild)) == {"repro_image": "U", "reproducible": "U"}
    for anders in ({"eltern": 1}, {"kopfbaum": "X"}, {"zweig": "offen/x"}, {"repo": "fremd/b"}):
        assert alle("M", "T", repo, welt(zug, **anders)) == {}, anders
    assert set(ZUG_JOBS) <= set(NAMES)
    print("ZUG-BESTANDEN-SELBSTTEST: ALLES OK (17 Faelle)")


if __name__ == "__main__":
    if sys.argv[1:] == ["--selbsttest"]:
        selbsttest()
        sys.exit(0)
    try:
        sha, repo = os.environ["GITHUB_SHA"], os.environ["GITHUB_REPOSITORY"]
        if sys.argv[1:] == ["--jobs"]:
            print(json.dumps(alle(sha, os.environ.get("TREE") or None, repo, frage)))
            sys.exit(0)
        treffer = finde(sha, os.environ["TREE"], os.environ["JOB_NAME"], repo, frage)
    except Exception as e:  # the job runs then
        print(f"zug_bestanden.py: {type(e).__name__}: {e}", file=sys.stderr)
        treffer = None
    if not treffer:
        sys.exit(1)
    print(treffer)
