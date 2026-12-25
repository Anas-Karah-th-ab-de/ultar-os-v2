#!/usr/bin/env python3
"""No test without a run: every `#[test]` of the repository belongs to a job (docs/archiv/integration/ci.md "Kein Test ohne Lauf";
OFFEN-PLAN 7.28). Until 25.12.2026 about 500 tests were in no job: three kernel drivers, 18 tests in the kernel's own sources
(two did not even compile), the server, the host of the browser engine, the package builder, the model service.

  a crate           is run as a member of the workspace (job `test`), under drivers/kernel (gate KISTEN takes every folder), by
                    tools/ci/eigene-kisten.sh (job `own-crates`), or by the line named in LAEUFT
  a member left     (`--exclude` in ci.yml) or with tests behind a feature that is not on by default: the same lists, by package
  the kernel        is built for the firmware and has no tests of its own: a `#[test]` in its sources runs when tools/fuzz/kern
                    takes the file in by #[path]

  testdeckung.py [--selbsttest]     Verdict line: "TESTDECKUNG: ALLES OK (…)"
"""
import re
import subprocess
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from betroffen import ROOT, WORKFLOW, kernel_includes, own_crates  # noqa: E402

KERNEL = "kernel/ultar-kern"
# crate or package -> the file and the words in it that run its tests
LAEUFT = {
    "kernel/ultar-loader": ("tools/kern-test/ci.sh", "kernel/ultar-loader/Cargo.toml --lib"),
    "server/ultar-signd": ("tools/release/ci-release.sh", "cd server/ultar-signd && cargo fmt --check"),
    "tools/fuzz": (WORKFLOW, "--manifest-path tools/fuzz/Cargo.toml --workspace --lib"),
    "tools/fuzz/kern": (WORKFLOW, "--manifest-path tools/fuzz/Cargo.toml --workspace --lib"),
    "ultar-shell": (WORKFLOW, "cargo test --locked -p ultar-shell"),
    "ultar-store/bus": (WORKFLOW, "cargo test --locked -p ultar-store --features bus,online"),
    "ultar-store/online": (WORKFLOW, "cargo test --locked -p ultar-store --features bus,online"),
    "ultar-appbuilder/bus": (WORKFLOW, "--features ultar-appbuilder/bus,ultar-appkit/gui"),
    "ultar-appkit/gui": (WORKFLOW, "--features ultar-appbuilder/bus,ultar-appkit/gui"),
    "ultar-codewerk/bus": (WORKFLOW, "cargo test --locked -p ultar-codewerk --features bus"),
}
KISTEN = ("tools/kern-test/ci.sh", "drivers/kernel/*/Cargo.toml")


def on_by_default(features):
    on, todo = set(), list(features.get("default", []))
    while todo:
        f = todo.pop()
        if f not in on:
            on.add(f)
            todo += [g for g in features.get(f, []) if "/" not in g and not g.startswith("dep:")]
    return on


def behind_features(folder, manifest, files):
    """Features without which a test file of the crate is empty or not built at all."""
    on, out = on_by_default(manifest.get("features", {})), set()
    for spec in manifest.get("test", []):
        out |= set(spec.get("required-features", []))
    for name, text in files.items():
        if name.startswith(folder + "/") and "#[test]" in text:
            out |= set(re.findall(r'^#!\[cfg\(feature = "([\w-]+)"\)\]', text, re.M))
    return sorted(out - on)


def findings(manifests, files, members, excluded, own, kernel, laeuft=LAEUFT, read=None):
    """manifests: {folder: Cargo.toml}, files: {path: text} of the Rust sources, own: betroffen.own_crates()."""
    read = read or (lambda p: (ROOT / p).read_text(encoding="utf-8"))
    bad, count = [], {}
    folders = sorted(manifests, key=len, reverse=True)
    for path, text in files.items():
        n = len(re.findall(r"^\s*#\[test\]", text, re.M))
        if n and "/vendor/" not in path:
            home = next((f for f in folders if path.startswith(f + "/")), None)
            count.setdefault(home, []).append((path, n))
    own_folders, own_packages = {f for f, _ in own if f}, {p for _, p in own if p}
    benutzt = set()

    def runs(key):
        if key in laeuft:
            benutzt.add(key)
            file, words = laeuft[key]
            return words in read(file)
        return False
    for home, tests in sorted(count.items(), key=str):
        n = sum(k for _, k in tests)
        if home is None:
            bad += [f"{p}: {k} test(s) in no crate" for p, k in tests]
        elif home == KERNEL:
            bad += [f"{p}: {k} test(s) that tools/fuzz/kern does not take in" for p, k in tests
                    if not any(p == i or i.endswith("/") and p.startswith(i) for i in kernel)]
        elif home in members:
            package = manifests[home]["package"]["name"]
            if package in excluded and package not in own_packages and not runs(package):
                bad.append(f"{home}: {n} test(s), left out of the workspace's run and run by nobody")
            bad += [f"{home}: tests behind the feature {f}, which no run turns on"
                    for f in behind_features(home, manifests[home], files) if package not in own_packages and not runs(f"{package}/{f}")]
        elif re.fullmatch(r"drivers/kernel/[\w-]+", home):
            if KISTEN[1] not in read(KISTEN[0]):
                bad.append(f"{home}: the gate KISTEN no longer takes every folder")
        elif home not in own_folders and not runs(home):
            bad.append(f"{home}: {n} test(s) that no job runs (tools/ci/eigene-kisten.sh, or a gate and LAEUFT)")
    bad += [f"LAEUFT: {k} has no such tests (any more)" for k in sorted(set(laeuft) - benutzt)]
    return bad, sum(k for t in count.values() for _, k in t)


def repository():
    names = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-co", "--exclude-standard", "*Cargo.toml", "*.rs"],
                           capture_output=True, text=True, check=True).stdout.split()
    names = [n for n in names if (ROOT / n).is_file()]
    manifests = {str(Path(n).parent): tomllib.loads((ROOT / n).read_text()) for n in names if n.endswith("Cargo.toml") and n != "Cargo.toml"}
    files = {n: (ROOT / n).read_text(encoding="utf-8", errors="replace") for n in names if n.endswith(".rs")}
    members = {m.rstrip("/") for m in tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["members"]}
    excluded = set(re.findall(r"--exclude ([\w-]+)", (ROOT / WORKFLOW).read_text()))
    return manifests, files, members, excluded, own_crates(), kernel_includes()


def selbsttest():
    crate = {"package": {"name": "a"}}
    t = "#[test]\nfn x() {}\n"
    base = {"manifests": {"apps/a": crate, "drivers/kernel/d": {}, "kernel/ultar-kern": {}, "server/s": {}},
            "files": {"apps/a/src/lib.rs": t, "drivers/kernel/d/src/lib.rs": t, "kernel/ultar-kern/src/pur.rs": t, "server/s/tests/x.rs": t},
            "members": {"apps/a"}, "excluded": set(), "own": [("server/s", None)], "kernel": ("kernel/ultar-kern/src/pur.rs",), "laeuft": {},
            "read": lambda p: "for k in drivers/kernel/*/Cargo.toml"}
    gated = {**base["files"], "apps/a/tests/bus.rs": '#![cfg(feature = "bus")]\n' + t}
    cases = [("all of it", {}, 0), ("a server nobody tests", {"own": []}, 1), ("a kernel file not taken in", {"kernel": ()}, 1),
             ("a folder of the kernel", {"kernel": ("kernel/ultar-kern/src/",)}, 0),
             ("a member left out", {"excluded": {"a"}}, 1), ("… and run elsewhere", {"excluded": {"a"}, "own": [("server/s", None), (None, "a")]}, 0),
             ("tests behind a feature", {"files": gated}, 1),
             ("… that a job turns on", {"files": gated, "laeuft": {"a/bus": ("x", "drivers/kernel")}}, 0),
             ("… whose line is gone", {"files": gated, "laeuft": {"a/bus": ("x", "--features bus")}}, 1),
             ("a feature that is on", {"files": gated, "manifests": {**base["manifests"], "apps/a": {**crate, "features": {"default": ["bus"]}}}}, 0),
             ("the gate names its folders again", {"read": lambda p: "KISTEN=d"}, 1), ("an entry without tests", {"laeuft": {"weg": ("x", "y")}}, 1),
             ("a test in no crate", {"files": {**base["files"], "scripts/x.rs": t}}, 1)]
    bad = 0
    for name, change, want in cases:
        got, _ = findings(**{**base, **change})
        if len(got) != want:
            bad += 1
            print(f"FAIL  {name}: {got}")
    print(f"TESTDECKUNG-SELBSTTEST: {'ALLES OK' if not bad else f'{bad} FEHLER'} ({len(cases)} cases)")
    return bad != 0


def main():
    if "--selbsttest" in sys.argv:
        return selbsttest()
    bad, n = findings(*repository())
    for b in bad:
        print("FAIL ", b)
    if bad:
        print(f"TESTDECKUNG: FEHLER ({len(bad)} finding(s), {n} tests)")
    else:
        print(f"TESTDECKUNG: ALLES OK ({n} tests, each in a job)")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
