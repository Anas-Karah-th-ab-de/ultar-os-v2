#!/usr/bin/env python3
"""Release gate and change log of `release.yml` (PRE-PRODUCTION-READY P4.10, P7.11; OFFEN-PLAN 7.29).

  release-tor.py ci <sha> <check-runs.json>
      The tagged commit may only be released when the CI ran on exactly this commit and its job
      `CI result` (`ci.yml`, the sum of every job that had to run) ended with `success`. Input: the
      answer of `gh api repos/<owner>/<repo>/commits/<sha>/check-runs?check_name=CI+result`. Several
      runs of the job (re-runs): the newest decides. Exit 1 with the reason otherwise – a release
      never goes out on a commit whose security gates are red, missing or still running.
  release-tor.py changelog <tag> [<repo dir>]
      Markdown change log from the previous version tag (`v*`, not `archive/*`) to the tag (or HEAD
      when the tag does not exist yet): one line per commit subject, newest first, merge commits left
      out; with no earlier tag, the history up to the tag. Written to stdout (release notes, asset
      `CHANGELOG-<tag>.md`).
  release-tor.py --selbsttest
      the gate refuses red, missing, running, foreign-commit and outdated-green runs and passes a
      green one; the change log stops at the previous tag and skips merges (temporary git repository).
"""
import json
import os
import re
import subprocess
import sys
import tempfile

JOB = "CI result"
VERSION_TAG = re.compile(r"^v\d+\.\d+\.\d+(-rc\d+)?$")


def ci_gate(sha: str, answer: dict) -> str | None:
    """None when the release may go out, else the reason."""
    runs = [r for r in answer.get("check_runs", []) if r.get("name") == JOB]
    if not runs:
        return f"kein Lauf von '{JOB}' fuer {sha}"
    foreign = [r for r in runs if r.get("head_sha") != sha]
    if foreign:
        return f"'{JOB}' gehoert zu einem anderen Commit ({foreign[0].get('head_sha')})"
    # the newest run decides (a re-run after a red one, or a red re-run after a green one)
    newest = max(runs, key=lambda r: (r.get("started_at") or "", r.get("id") or 0))
    if newest.get("status") != "completed":
        return f"'{JOB}' laeuft noch ({newest.get('status')})"
    if newest.get("conclusion") != "success":
        return f"'{JOB}' endete mit {newest.get('conclusion')}"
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
    def run(status="completed", conclusion="success", head=sha, started="2026-12-21T10:00:00Z", rid=1):
        return {"name": JOB, "head_sha": head, "status": status, "conclusion": conclusion, "started_at": started, "id": rid}
    assert ci_gate(sha, {"check_runs": [run()]}) is None
    assert ci_gate(sha, {"check_runs": []}) is not None
    assert ci_gate(sha, {"check_runs": [{**run(), "name": "kernel"}]}) is not None
    assert ci_gate(sha, {"check_runs": [run(conclusion="failure")]}) is not None
    assert ci_gate(sha, {"check_runs": [run(conclusion="cancelled")]}) is not None
    assert ci_gate(sha, {"check_runs": [run(status="in_progress", conclusion=None)]}) is not None
    assert ci_gate(sha, {"check_runs": [run(head="b" * 40)]}) is not None
    # green, then a red re-run: refused; red, then a green re-run: passes
    older, newer = "2026-12-21T09:00:00Z", "2026-12-21T11:00:00Z"
    assert ci_gate(sha, {"check_runs": [run(started=older, rid=1), run(conclusion="failure", started=newer, rid=2)]}) is not None
    assert ci_gate(sha, {"check_runs": [run(conclusion="failure", started=older, rid=1), run(started=newer, rid=2)]}) is None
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
    if argv[:1] == ["ci"] and len(argv) == 3:
        with open(argv[2], encoding="utf-8") as f:
            reason = ci_gate(argv[1], json.load(f))
        if reason:
            print(f"FAIL  release-tor: {reason}")
            return 1
        print(f"release-tor: '{JOB}' gruen fuer {argv[1]}")
        return 0
    if argv[:1] == ["changelog"] and len(argv) in (2, 3):
        sys.stdout.write(changelog(argv[1], argv[2] if len(argv) == 3 else "."))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
