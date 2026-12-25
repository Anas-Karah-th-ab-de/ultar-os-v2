#!/usr/bin/env python3
"""Which CI jobs a change needs (docs/archiv/integration/ci.md; OFFEN-PLAN CI-1).

Every changed file falls into the first area of AREAS whose pattern matches it; the area names the jobs that
can see a change there. A file in no area runs every job, so a new folder is tested in full until somebody
adds it here. The job `gate` (format, ultar-check, doku-check) runs for every change and is not listed.

  betroffen.py --basis <rev>          jobs for the change <rev>..HEAD (pull request: HEAD^1 of the merge commit)
  betroffen.py --basis <rev> --basen <json>   per job against its own base ({job: sha}, tools/ci/letzter_erfolg.py;
                                      a job missing there: <rev>) - push to main
  betroffen.py … --bestanden <json>   without the jobs named there ({job: address}, tools/ci/zug_bestanden.py --jobs):
                                      they passed for exactly this tree in the train this push merged
  betroffen.py --nur <job>[,<job>] <reason>   only these (nightly run on an unchanged main: advisories only)
  betroffen.py --basis <rev> --grob   coarse: only documentation changed -> no job, otherwise every job
  betroffen.py --alles <reason>       every job (nightly run, manual run)
  betroffen.py --dateien <path>...    jobs for these paths (trying out a rule)
  betroffen.py --selbsttest           the rules against changes of earlier pull requests

Writes `<job>=true|false` to $GITHUB_OUTPUT and a table to $GITHUB_STEP_SUMMARY when they are set. Fails open:
a base that git cannot read, or any error in here, runs every job.
"""

import fnmatch
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ".github/workflows/ci.yml"

# the output names; the workflow's jobs read needs.changes.outputs.<name>
JOBS = ("test", "design", "static", "sign_chain", "supply_chain", "reproducible", "repro_image",
        "kernel", "installer", "vmware", "apps_kern", "fuzz", "own")
EVERY = frozenset(JOBS)
# The system image built once on each of two computers and compared (jobs reproducible-image*; the hosted one builds for 45
# minutes): in a train only when what one computer cannot judge alone changes - the toolchain, its flags and the build root,
# the packages of others (their C code and build scripts), a crate's own build script; every night with everything, and a
# release needs green nights. What a change of the image's scripts or of code can break shows on one computer: the job
# `reproducible` builds the kernel, the loader and six programs twice and, in a train, the steps of the image twice too
# (OFFEN-PLAN 1.11; until 24.12.2026 every new dependency between two crates and every line of tools/vm started the two).
REPRO_IMAGE = frozenset({"repro_image"})
CONTENT = EVERY - REPRO_IMAGE
QEMU = frozenset({"kernel", "installer", "vmware", "apps_kern"})
# what a change inside a workspace crate can reach: its tests, the UI boards, the static core, the signing chain's
# programs, the reproducible program build, the image of every QEMU job, the crates outside the workspace that build it
RUST = frozenset({"test", "design", "static", "sign_chain", "reproducible", "own"}) | QEMU

# (area, patterns, jobs) - first match wins. A pattern ending in "/" is a folder, one with "*" a glob over the
# whole path ("*" also matches "/"), anything else one file. "@crates" stands for the folders of the workspace
# members in Cargo.toml. Who reads what was checked against the code on 2026-12-10 (docs/archiv/integration/ci.md).
AREAS = (
    # the selection itself; ci.yml: the jobs whose lines differ when the old one is readable (workflow_jobs)
    ("workflow", [WORKFLOW, "tools/ci/betroffen.py", "tools/ci/umgebung.sh"], EVERY),
    # the pieces of the jobs, each with its own test in `gate`; what they decide about main's jobs no job can show
    ("ci-tests", ["tools/ci/test-*.sh", "tools/ci/zug_bestanden.py", "tools/ci/letzter_erfolg.py", "tools/ci/stabilitaet.py",
                  "tools/ci/minuten.py", "tools/ci/binaerdateien.py", "tools/ci/binaerdateien.sha256", "tools/ci/unsafe*", "tools/ci/testdeckung.py",
                  "tools/kern-test/tore_test.py",
                  "tools/kern-test/test-vorbau.sh", "tools/kern-test/gegenprobe.py", "tools/kern-test/gegenproben.toml"], frozenset()),
    ("ci-qemu", ["tools/ci/bestanden.sh", "tools/ci/protokolle.sh", "tools/ci/kern-teile.sh", "tools/ci/nachweise.py",
                 "tools/ci/reste-beenden.sh"], QEMU),
    ("ci-build", ["tools/ci/bau-rechner.sh"], EVERY - QEMU),
    ("ci-test", ["tools/ci/testlauf.sh"], frozenset({"test"})),
    ("ci-clippy", ["tools/ci/kern-clippy.sh"], frozenset({"test", "fuzz"})),
    # Cargo.toml and Cargo.lock: narrowed by what differs in them (selection)
    ("cargo", ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/", ".gitattributes",
               "tools/release/VERSION", "scripts/baupfad.sh"], EVERY),
    # copied into the image and read by crates (include_str!) - also its README files
    ("rootfs", ["rootfs/"], CONTENT),
    # docs/referenz/CLICKS.md and ICONS.md: ultar-desktop tests (also through ui-regress.sh, in the job test), static_checks.py
    ("ui-docs", ["docs/referenz/CLICKS.md", "docs/referenz/ICONS.md"], frozenset({"test", "design"})),
    # the boards' manifests: design-conformance and the conformance tests of the crates
    ("design-boards", ["design/conformance/"], frozenset({"design", "test"})),
    # tokens, boards and their generated lists (Markdown too): the toolkit compiles them into every program
    ("design", ["design/"], RUST),
    # read by no job but gate; other workflows have their own triggers
    ("docs", ["docs/", "*.md", "tools/release/site/", "tools/release/site-src/", "tools/doku-check.py",
              ".gitignore", ".github/dependabot.yml", ".github/workflows/"], frozenset()),
    # ultar-check: gate, its own tests and the size budgets of the static job; no crate depends on it
    ("rules", ["tools/ultar-check/", "tools/check-baseline.toml", "tools/check-layers.toml", "tools/budgets.toml"],
     frozenset({"test", "static"})),
    ("supply-chain", ["deny.toml", "tools/ci/laufzeit_sbom.py", "tools/ci/paket_sbom.py"], frozenset({"supply_chain"})),
    # also writes the licence texts of the image (tools/vm/make-vmware.sh)
    ("licence texts", ["tools/ci/lieferkette.py", "tools/ci/fremdbestandteile.toml"],
     frozenset({"supply_chain", "vmware", "reproducible"})),
    ("reproducible", ["tools/ci/reproduzierbar.sh", "tools/ci/bau-wurzel.sh"], frozenset({"reproducible"}) | REPRO_IMAGE),
    ("design-tools", ["tools/design-conformance/"], frozenset({"design"})),
    ("signd", ["server/ultar-signd/"], frozenset({"sign_chain"})),
    # Cargo.toml of a crate also changes what cargo-deny and the licence list see
    ("crate", ["@crates"], RUST),
    # kernel and drivers: ultar-init reads kernel/ultar-kern/src, ultar-driverpkg drivers/manifests in tests
    ("kernel", ["kernel/", "drivers/", "scripts/build-kern.sh", "scripts/build-loader.sh"],
     QEMU | {"test", "reproducible"}),
    # the partition table of every image (make-vmware.sh, sign-chain-staging.sh)
    ("image-tools", ["tools/kern-test/gptimg.py"], QEMU | {"sign_chain", "reproducible"}),
    # the QEMU scripts
    ("kern-test", ["tools/kern-test/"], QEMU | {"sign_chain"}),
    # the fuzz targets, their harness and script (own workspace, built by no other job)
    ("fuzz", ["tools/fuzz/"], frozenset({"fuzz"})),
    # the comparison with Ubuntu and the attack-test prompt: read by no job here; own workflow vergleich.yml
    ("angriffstest", ["tools/angriffstest/"], frozenset()),
    # ultar-init and ultar-mobile tests read make-vmware.sh and system-apps.sh; sign-chain-staging.sh vmware-vm.py
    ("vm", ["tools/vm/"], QEMU | {"test", "sign_chain", "reproducible"}),
    # the spelling dictionaries: fetched by tools/vm/make-vmware.sh into the image (apps/ultar-office/src/spell.rs)
    ("spelling", ["tools/rechtschreibung/"], frozenset({"vmware", "reproducible"})),
    # the speech output: built by tools/vm/make-vmware.sh and by the gate APPS-FUNKTION (tools/kern-test/apps-funktion.sh)
    ("speech output", ["tools/sprachausgabe/"], QEMU | {"reproducible"}),
    # the delivery (24.12.2026: until then every file of it counted as unknown and started every job, OFFEN-PLAN 1.11). The
    # checks of a built kernel and loader run in every build; esp-park.py makes the disks of ab-test.sh and installer-e2e.sh;
    # apps.list and catalog/ are read by tests of ultar-desktop, ultar-store and ultar-installer-ui
    ("release-checks", ["tools/release/check-kern-*.sh", "tools/release/check-loader.sh"], QEMU | {"sign_chain", "reproducible"}),
    ("release-disk", ["tools/release/esp-park.py"], frozenset({"kernel", "installer", "sign_chain"})),
    ("release", ["tools/release/"], frozenset({"sign_chain", "test"})),
    ("secureboot", ["tools/secureboot/"], frozenset({"sign_chain", "kernel"})),
    # the Linux area of FOREIGN-APP-KERN (vorbau.sh fremdbereich); write-component.sh in component-e2e.sh; gate has their tests
    ("foreign", ["tools/foreign/"], frozenset({"kernel", "sign_chain"})),
    # recipes: the licence list; apps/ultar-web/tests/engine_choice.rs
    ("package recipes", ["tools/ultar-paketbau/"], frozenset({"supply_chain", "test", "own"})),
    ("browser engine", ["external/wpe-host/"], frozenset({"supply_chain", "own"})),
    # the server and its test with the device's client; the list of what the job `own` tests
    ("server", ["server/ultraos-server/", "server/cloud-e2e/", "tools/ci/eigene-kisten.sh", "tools/ci/nachts-server.sh"],
     frozenset({"own"})),
    # its crates host/ and pick/ are workspace members (area crate); tests read their manifest and texts
    ("office", ["external/ibis-office/"], frozenset({"test"})),
    ("werkstatt", ["tools/werkstatt/"], frozenset({"test"})),
    # vorbereiten.py makes the disks of the installer job's device spec (G1=1)
    ("device check", ["tools/geraet-lebenszyklus/"], frozenset({"installer"})),
    # what the image and the programs carry
    ("assets", ["assets/"], RUST | {"supply_chain"}),
    ("models", ["ocr/"], QEMU | {"supply_chain", "reproducible"}),
    ("image parts", ["scripts/font-packs.sh", "scripts/locale-packs.sh"], frozenset({"test", "vmware", "reproducible"})),
    ("busybox", ["scripts/static-busybox.sh"], QEMU | {"reproducible"}),
    ("linking", ["scripts/statisch-linken.sh", "scripts/statisch-linken-aarch64.sh"], EVERY),
    ("licence", ["LICENSE"], frozenset({"supply_chain", "vmware"})),
    # run by hand, at a device, in the delivery or in a workflow of their own: no job of this workflow starts or reads them
    # (looked up on 24.12.2026 with `git grep`; the sources of a shipped program never belong here)
    ("by hand", [".github/CODEOWNERS", "tools/ui-e2e/", "tools/ultar-flash/",
                 "tools/remote/", "tools/ultar-web-br/", "tools/android-fp/", "tools/android-gnss/", "tools/verbund-chaos/",
                 "tools/pc/", "tools/bios-fern/", "tools/audio/", "tools/entwickler/", "tools/helfer/", "tools/npu/", "tools/agent/",
                 "tools/windec/", "tools/doku-bilder/", "tools/face/", "tools/geraet-netz/", "tools/render/", "tools/testinit/",
                 "tools/treiber-werkstatt/", "tools/uctl/", "tools/ui-bench/", "tools/*.c", "tools/zellen-test.sh", "tools/llm-modelpack.sh",
                 "scripts/agent-stub.py", "scripts/brand-assets.py", "scripts/build-npu-dienste.sh", "scripts/build-ultar-llm-*.sh",
                 "scripts/build-ultar-web.sh", "scripts/make-compat.sh", "scripts/make-kern-usb.sh", "scripts/package-*.sh",
                 "scripts/release-stub.py", "scripts/wsl-x11.py"], frozenset()),
)

# A change in a crate the fuzz targets build also runs the job `fuzz`, whatever its area: the path dependencies of
# tools/fuzz (followed through their own), and the sources tools/fuzz/kern (kernel) and tools/fuzz/files (the archives of
# Files, without its window) compile by #[path] (kernel_includes).
FUZZ_DIR = "tools/fuzz"


# The QEMU jobs that build only a part of the workspace: the packages their script names (`-p <name>`), with the
# system apps of tools/vm/system-apps.sh (desktop edition) where the script installs them, and the folders it builds
# besides (kernel, loader). A change inside a workspace crate runs such a job only when the crate is in what it builds:
# those packages and folders and their path dependencies, followed. The jobs kernel (ci.sh tests the whole system) and
# vmware (the whole image) keep every crate. Read from the scripts on every run, so a package a script starts to build
# is followed at once; a name that is no workspace package, or any error, runs the job (fail open).
PARTIAL_QEMU = {
    "apps_kern": (("tools/kern-test/apps-e2e.sh", "tools/kern-test/apps-funktion.sh"), True, ("kernel/ultar-kern/",)),
    "installer": (("tools/kern-test/installer-e2e.sh",), False, ("kernel/ultar-kern/", "kernel/ultar-loader/")),
}
SYSTEM_APPS = "tools/vm/system-apps.sh"
# the crates of tools/ci/eigene-kisten.sh (job `own`): a manifest of their own or a package with other features
OWN_LIST = "tools/ci/eigene-kisten.sh"


def crate_dirs():
    members = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["members"]
    return sorted({m.rstrip("/") + "/" for m in members}, key=len, reverse=True)


def kernel_includes():
    """The sources tools/fuzz/kern and tools/fuzz/files compile by #[path], each with the folder of its submodules."""
    out = set()
    for source in sorted((ROOT / FUZZ_DIR).glob("*/src/*.rs")):
        text = source.read_text()
        for m in re.finditer(r'#\[path = "[./]*((?:kernel/ultar-kern|apps/ultar-files)/src[^"]*)"\]', text):
            if (ROOT / m[1]).is_dir():            # a folder: the modules named in the braces that follow
                block = text[text.index("{", m.end()):]
                out |= {f"{m[1]}/{name}.rs" for name in re.findall(r"\bmod (\w+);", block[:block.index("}")])}
            else:
                out.add(m[1])
    for file in map(Path, tuple(out)):
        folder = file.parent if file.name == "mod.rs" else file.with_suffix("")
        if (ROOT / folder).is_dir():
            out.add(folder.as_posix() + "/")
    return tuple(sorted(out))


def fuzzed_dirs():
    """Folders (ending in "/") of every crate the fuzz targets build, and kernel_includes."""
    seen, todo = set(), [ROOT / FUZZ_DIR]
    while todo:
        folder = todo.pop().resolve()
        rel = folder.relative_to(ROOT).as_posix() + "/"
        if rel in seen:
            continue
        seen.add(rel)
        manifest = tomllib.loads((folder / "Cargo.toml").read_text())
        for table in ("dependencies", "build-dependencies"):
            todo += [folder / d["path"] for d in manifest.get(table, {}).values() if isinstance(d, dict) and "path" in d]
        todo += [folder / m for m in manifest.get("workspace", {}).get("members", [])]
    return tuple(sorted(seen)) + kernel_includes()


def package_dirs(crates):
    """{package name: folder} of the workspace members."""
    out = {}
    for c in crates:
        name = tomllib.loads((ROOT / c / "Cargo.toml").read_text()).get("package", {}).get("name")
        if name:
            out[name] = c
    return out


def path_deps(folder, kinds=("dependencies", "build-dependencies")):
    """Folders of the path dependencies of the crate in <folder> (normal, build, every target; optional ones too)."""
    manifest = tomllib.loads((folder / "Cargo.toml").read_text())
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text()).get("workspace", {}).get("dependencies", {})
    tables = [manifest.get(t, {}) for t in kinds]
    for spec in manifest.get("target", {}).values():
        tables += [spec.get(t, {}) for t in kinds]
    out = []
    for table in tables:
        for name, dep in table.items():
            if not isinstance(dep, dict):
                continue
            if "path" in dep:
                out.append(folder / dep["path"])
            elif dep.get("workspace") and isinstance(workspace.get(name), dict) and "path" in workspace[name]:
                out.append(ROOT / workspace[name]["path"])
    return out


def closure(folders):
    """The folders (ending in "/") of the crates in <folders> and of every path dependency, followed."""
    seen, todo = set(), [ROOT / f for f in folders]
    while todo:
        folder = todo.pop().resolve()
        rel = folder.relative_to(ROOT).as_posix() + "/"
        if rel in seen:
            continue
        seen.add(rel)
        todo += path_deps(folder)
    return seen


def script_packages(script, with_apps):
    """The packages a QEMU script builds: its `-p <name>`, and the system apps where it installs them."""
    names = set(re.findall(r"(?<![\w-])-p ([a-z][\w-]*)", (ROOT / script).read_text()))
    if with_apps:
        line = next(l for l in (ROOT / SYSTEM_APPS).read_text().splitlines() if l.strip().startswith('SYSTEM_APPS="'))
        names |= {prog for _id, prog in re.findall(r'(?:"|\|)([\w-]+):([\w-]+):', line)}
    return names


def own_crates():
    """[(manifest or None, package or None)] of OWN_LIST: what the job `own` tests."""
    lines = re.findall(r"^[a-z][\w-]* +(?:--manifest-path (\S+)/Cargo\.toml|-p ([\w-]+))", (ROOT / OWN_LIST).read_text(), re.M)
    if not lines:
        raise LookupError(f"{OWN_LIST}: names nothing")
    return [(folder or None, name or None) for folder, name in lines]


def partial_closures(crates):
    """{job: folders it builds} for PARTIAL_QEMU and the job `own`; raises on a package that is no workspace member."""
    dirs = package_dirs(crates)
    out = {"own": tuple(sorted(closure([folder or dirs[name] for folder, name in own_crates()])))}
    for job, (scripts, with_apps, extra) in PARTIAL_QEMU.items():
        names = set()
        for script in scripts:
            of_it = script_packages(script, with_apps)
            unknown = sorted(n for n in of_it if n not in dirs)
            if not of_it or unknown:
                raise LookupError(f"{script}: no workspace package {unknown or 'named'}")
            names |= of_it
        out[job] = tuple(sorted(closure([dirs[n] for n in names] + list(extra))))
    return out


def old_text(base, path):
    return subprocess.run(["git", "-C", str(ROOT), "show", f"{base}:{path}"], capture_output=True, check=True).stdout.decode("utf-8")


# job of ci.yml -> the output that starts it. gate and result run always; `changes` decides over all the others
WORKFLOW_JOBS = {
    "gate": None, "result": None, "sign-chain-staging": "sign_chain", "test": "test", "supply-chain": "supply_chain",
    "reproducible": "reproducible", "reproducible-image": "repro_image", "reproducible-image-compare": "repro_image",
    "design-conformance": "design", "static-aarch64": "static", "kernel-teile": "kernel", "kernel": "kernel",
    "installer": "installer", "vmware-input": "vmware", "apps-kern": "apps_kern", "fuzz": "fuzz", "own-crates": "own",
}


def workflow_blocks(text):
    """{job: its lines}, comments and empty lines left out; under "" what stands before the first job."""
    out, name = {"": []}, ""
    for line in text.splitlines():
        m = re.match(r"  ([A-Za-z][\w-]*):\s*(#.*)?$", line)
        if m and "jobs:" in out[""]:
            name = m.group(1)
            out[name] = []
        elif line.strip() and not line.lstrip().startswith("#"):
            out[name].append(line.rstrip())
    return out


def workflow_jobs(old, new):
    """{output: job of ci.yml} for the jobs whose lines differ between two versions of it; None: every job (its head, the
    job `changes` or a job this table does not know differs)."""
    a, b = workflow_blocks(old), workflow_blocks(new)
    differ = {j for j in set(a) | set(b) if a.get(j) != b.get(j)}
    if differ - set(WORKFLOW_JOBS):
        return None
    return {WORKFLOW_JOBS[j]: j for j in sorted(differ) if WORKFLOW_JOBS[j]}


def foreign_packages(text):
    """The packages of others in a Cargo.lock: name, version and checksum."""
    return {(q["name"], q["version"], q.get("checksum", "")) for q in tomllib.loads(text).get("package", []) if q.get("source")}


def manifest_shapes_build(old, new):
    """The root Cargo.toml changed more than its lists of crates: profiles, patches, lints, the edition or the features of a
    package of others. (A new crate or a new path between two crates is judged by the crates it reaches.)"""
    def rest(text):
        t = tomllib.loads(text)
        w = dict(t.get("workspace", {}))
        w["dependencies"] = {k: v for k, v in w.get("dependencies", {}).items() if not (isinstance(v, dict) and "path" in v)}
        for lists in ("members", "exclude", "default-members"):
            w.pop(lists, None)
        return {**t, "workspace": w}
    return rest(old) != rest(new)


def lock_members(base, crates):
    """Folders of the workspace members a change of Cargo.lock reaches: the packages whose entry differs, and every
    package that depends on one of them, followed up to the members. Raises when the old lock is not readable or a
    reached package without source is no member (then every job runs)."""
    old = old_text(base, "Cargo.lock")

    def entries(text):
        return {(q["name"], q["version"], q.get("source", "")): q for q in tomllib.loads(text).get("package", [])}

    o, n = entries(old), entries((ROOT / "Cargo.lock").read_text())
    changed = {k[0] for k in set(o) ^ set(n)} | {k[0] for k in set(o) & set(n) if o[k] != n[k]}
    users = {}
    for (name, _v, _s), q in n.items():
        for dep in q.get("dependencies", []):
            users.setdefault(dep.split()[0], set()).add(name)
    reached, todo = set(), list(changed)
    while todo:
        x = todo.pop()
        if x not in reached:
            reached.add(x)
            todo += users.get(x, ())
    local = {name for (name, _v, src) in n if not src} | {name for (name, _v, src) in o if not src}
    dirs = package_dirs(crates)
    missing = sorted(m for m in reached & local if m not in dirs)
    if missing:
        raise LookupError(f"Cargo.lock reaches packages outside the workspace: {missing[:5]}")
    return sorted({dirs[m] for m in reached & local})


def matches(path, pattern, crates):
    if pattern == "@crates":
        return any(path.startswith(c) for c in crates)
    if pattern.endswith("/"):
        return path.startswith(pattern)
    if "*" in pattern:
        return fnmatch.fnmatchcase(path, pattern)
    return path == pattern


def area_of(path, crates, fuzzed=()):
    fuzz = frozenset({"fuzz"}) if any(path.startswith(f) for f in fuzzed) else frozenset()
    for name, patterns, jobs in AREAS:
        if any(matches(path, p, crates) for p in patterns):
            if name == "docs":
                return name, jobs
            if name == "crate" and path.endswith("/Cargo.toml"):
                return name, jobs | {"supply_chain"} | fuzz
            if name == "crate" and path.endswith("/build.rs"):
                return name, jobs | REPRO_IMAGE | fuzz
            return name, jobs | fuzz
    return "unknown", EVERY


# a path that leaves its folder, in a string of the source: include_str!, CARGO_MANIFEST_DIR joined with it, a tool called
OUTSIDE = re.compile(r'(include(?:_str|_bytes)?!\(\s*|path\s*=\s*)?"((?:/?\.\./)+[\w./-]*|/?(?:\.\./)*\.\.)"')


def reads_outside(crate):
    """The repository paths outside <crate> its sources name and that exist: relative to the file in include!/#[path],
    otherwise to the crate's folder (CARGO_MANIFEST_DIR, the folder a test runs in)."""
    out = set()
    for f in (ROOT / crate).rglob("*.rs"):
        if "target" in f.relative_to(ROOT).parts:
            continue
        for m in OUTSIDE.finditer(f.read_text(encoding="utf-8", errors="replace")):
            full = ((f.parent if m.group(1) else ROOT / crate) / m.group(2).lstrip("/")).resolve()
            if (full == ROOT or ROOT in full.parents) and full.exists():
                rel = full.relative_to(ROOT).as_posix()
                if not (rel + "/").startswith(crate):
                    out.add("" if rel == "." else rel)
    return out


def test_packages(paths, crates):
    """The workspace packages whose tests a change of <paths> can reach, or None for all of them: the crates changed,
    every crate that depends on one (also only for its tests), and every crate whose sources name a changed path or a
    folder above a crate (its tests may walk the tree). A path outside the crates that the job `test` runs for: all."""
    changed = set()
    for path in paths:
        name, jobs = area_of(path, crates)
        if name == "crate":
            changed.add(next(c for c in crates if path.startswith(c)))
        elif "test" in jobs:
            return None
    users = {}
    for c in crates:
        for dep in path_deps(ROOT / c, ("dependencies", "build-dependencies", "dev-dependencies")):
            users.setdefault(dep.resolve().relative_to(ROOT).as_posix() + "/", set()).add(c)
    reached, todo = set(), list(changed)
    while todo:
        c = todo.pop()
        if c not in reached:
            reached.add(c)
            todo += users.get(c, ())
    for c in set(crates) - reached:
        for r in reads_outside(c):
            above = r == "" or any(k.startswith(r + "/") and k != r + "/" for k in crates)
            if above or any(p == r or p.startswith(r + "/") for p in paths):
                reached.add(c)
                break
    names = {folder: name for name, folder in package_dirs(crates).items()}
    return sorted(names[c] for c in reached if c in names)


def report_tests(paths, crates):
    """The output `pakete` for the job `test` of a single pull request: `-p <name> …`, empty for the workspace."""
    try:
        names = test_packages(paths, crates)
    except Exception as e:                        # fail open: every test runs
        print(f"betroffen.py: tests not narrowed ({type(e).__name__}: {e})", file=sys.stderr)
        names = None
    print("tests of: " + ("the whole workspace" if names is None else f"{len(names)} of {len(crates)} packages: {' '.join(names)}"))
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write(f"pakete={'' if not names else ' '.join('-p ' + n for n in names)}\n")


def choose(paths, crates, fuzzed=(), partial=None):
    """{job: [why, ...]} for every job that has to run; why = 'area: path'. partial: {job: folders} of the QEMU jobs
    that build only a part (PARTIAL_QEMU); a crate outside a job's folders does not run it. None: every one runs."""
    why = {}
    for path in paths:
        name, jobs = area_of(path, crates, fuzzed)
        if name == "crate" and partial:
            jobs = jobs - {job for job, dirs in partial.items() if not any(path.startswith(d) for d in dirs)}
        for job in jobs:
            why.setdefault(job, []).append(f"{name}: {path}")
    return why


def changed_since(base):
    out = subprocess.run(["git", "-C", str(ROOT), "diff", "--name-only", "--no-renames", "-z", base, "HEAD"],
                         capture_output=True, check=True).stdout
    return [p for p in out.decode("utf-8", "replace").split("\0") if p]


def report(why, headline):
    lines = [f"### {headline}", "", "| Job | runs | because of |", "|---|---|---|"]
    for job in JOBS:
        reasons = why.get(job, [])
        shown = ", ".join(f"`{r}`" for r in reasons[:3]) + (f" and {len(reasons) - 3} more" if len(reasons) > 3 else "")
        lines.append(f"| {job} | {'yes' if reasons else 'no'} | {shown or '–'} |")
    text = "\n".join(lines) + "\n"
    print(text)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(text)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            for job in JOBS:
                f.write(f"{job}={'true' if job in why else 'false'}\n")


def everything(reason):
    return {job: [reason] for job in JOBS}


# Changes of earlier pull requests (file lists shortened) and the jobs they need
CASES = (
    ("#66 website and docs", ["docs/STAND.md", "docs/homepage/x.png", "tools/release/site/de/index.html",
                              "tools/release/site-src/pages.py"], set()),
    ("#71 VMware script", ["tools/vm/make-vmware.sh"], QEMU | {"test", "sign_chain", "reproducible"}),
    ("#56 kernel with baseline", ["docs/OFFEN-PLAN.md", "kernel/ultar-kern/src/main.rs", "tools/check-baseline.toml"],
     QEMU | {"test", "reproducible", "static"}),
    ("#49 Dependabot lock file", ["Cargo.lock"], EVERY),
    ("#68 test guide and QEMU script", ["docs/archiv/HARDWARE-TESTANLEITUNG.md", "tools/kern-test/apps-e2e.sh"],
     QEMU | {"sign_chain"}),
    ("app source", ["apps/ultar-sheet/src/lib.rs"], RUST),
    ("app manifest", ["apps/ultar-sheet/Cargo.toml"], RUST | {"supply_chain"}),
    ("build script of a crate", ["platform/ultar-ui/build.rs"], RUST | {"repro_image"}),
    ("README in a crate", ["apps/ultar-sheet/README.md"], set()),
    ("README in the image", ["rootfs/etc/ultar/trusted-keys/README.md"], CONTENT),
    ("UI click list", ["docs/referenz/CLICKS.md"], {"test", "design"}),
    ("design tool", ["tools/design-conformance/static_checks.py"], {"design"}),
    ("other workflow", [".github/workflows/ui-budgets.yml"], set()),
    ("faults of the weekly counter-check", ["tools/kern-test/gegenproben.toml"], set()),
    ("this workflow", [".github/workflows/ci.yml"], EVERY),
    ("this script", ["tools/ci/betroffen.py"], EVERY),
    ("supply-chain rules", ["deny.toml"], {"supply_chain"}),
    ("licence texts of the image", ["tools/ci/fremdbestandteile.toml"], {"supply_chain", "vmware", "reproducible"}),
    ("build root of the image", ["tools/ci/bau-wurzel.sh"], {"reproducible", "repro_image"}),
    ("reproducibility check", ["tools/ci/reproduzierbar.sh"], {"reproducible", "repro_image"}),
    ("partition table of the images", ["tools/kern-test/gptimg.py"], QEMU | {"sign_chain", "reproducible"}),
    ("signing service", ["server/ultar-signd/src/main.rs"], {"sign_chain"}),
    ("server and its test", ["server/ultraos-server/src/main.rs", "server/cloud-e2e/Cargo.lock"], {"own"}),
    ("host of the browser engine", ["external/wpe-host/src/host.rs"], {"supply_chain", "own"}),
    ("crate inside tools/kern-test", ["tools/kern-test/ab-agent/src/main.rs"], RUST),
    ("unknown folder", ["neu/x.txt"], EVERY),
    ("font of the image", ["assets/fonts/x.ttf"], RUST | {"supply_chain"}),
    ("store catalogue", ["tools/release/catalog/office-suite.toml"], {"sign_chain", "test"}),
    ("check of a built kernel", ["tools/release/check-kern-gpl.sh"], QEMU | {"sign_chain", "reproducible"}),
    ("device check and its measurements", ["tools/geraet-lebenszyklus/auftrag.sh", "tools/geraet-netz/netz-geraet.sh"], {"installer"}),
    ("a tool for devices", ["tools/uinject.c", "tools/entwickler/qemu-dev.sh"], set()),
    ("design tokens", ["design/tokens.toml"], RUST),
    ("Markdown under design", ["design/boards/CLICKS.md"], RUST),
    ("board manifest", ["design/conformance/states.tsv"], {"design", "test"}),
    ("nothing changed", [], set()),
    ("fuzz harness", ["tools/fuzz/src/ext4.rs", "tools/fuzz/run.sh"], {"fuzz"}),
    ("fuzzed kernel driver", ["drivers/kernel/exfat/src/lib.rs"], QEMU | {"test", "reproducible", "fuzz"}),
    ("fuzzed crate", ["system/core/ultar-verity/src/area.rs"], RUST | {"fuzz"}),
    ("kernel ext4 (compiled by the fuzzer)", ["kernel/ultar-kern/src/ext4/spool.rs"], QEMU | {"test", "reproducible", "fuzz"}),
    ("kernel rules tested on the host", ["kernel/ultar-kern/src/isolation/userns.rs"], QEMU | {"test", "reproducible", "fuzz"}),
    ("loader", ["kernel/ultar-loader/src/disk.rs"], QEMU | {"test", "reproducible", "fuzz"}),
    ("kernel driver not fuzzed", ["drivers/kernel/iommu/src/lib.rs"], QEMU | {"test", "reproducible"}),
    ("archives of Files (compiled by the fuzzer)", ["apps/ultar-files/src/fs/archive.rs"], RUST | {"fuzz"}),
    ("window of Files (not fuzzed)", ["apps/ultar-files/src/view/desk.rs"], RUST),
    ("README in a fuzzed crate", ["drivers/kernel/ntfs/testdata/README.md"], set()),
    ("test volume of a fuzz target", ["drivers/kernel/ntfs/testdata/testfs1"], QEMU | {"test", "reproducible", "fuzz"}),
    ("result cache of the QEMU jobs", ["tools/ci/bestanden.sh"], QEMU),
    ("base per job", ["tools/ci/letzter_erfolg.py"], set()),
    ("test of a CI script", ["tools/ci/test-umgebung.sh"], set()),
    ("test programs side by side", ["tools/ci/testlauf.sh"], {"test"}),
    ("Clippy of the kernel", ["tools/ci/kern-clippy.sh"], {"test", "fuzz"}),
    ("computer of the build jobs", ["tools/ci/bau-rechner.sh"], EVERY - QEMU),
    ("the fixed build path", ["scripts/baupfad.sh"], EVERY),
    ("spelling dictionaries", ["tools/rechtschreibung/hole-woerterbuecher.sh"], {"vmware", "reproducible"}),
    ("speech output", ["tools/sprachausgabe/baue-espeak.sh"], QEMU | {"reproducible"}),
)

# (change, old text, new text of ci.yml, the outputs it starts); None: every job
WF = "on: push\njobs:\n  gate:\n    a: 1\n  changes:\n    b: 1\n  test:\n    c: 1\n  kernel-teile:\n    d: 1\n"
WORKFLOW_CASES = (
    ("one job", WF, WF.replace("c: 1", "c: 2"), {"test"}),
    ("a comment", WF, WF.replace("    c: 1", "    # why\n    c: 1"), set()),
    ("two jobs", WF, WF.replace("c: 1", "c: 2").replace("d: 1", "d: 2"), {"test", "kernel"}),
    ("a job that always runs", WF, WF.replace("a: 1", "a: 2"), set()),
    ("the selection", WF, WF.replace("b: 1", "b: 2"), None),
    ("the head", WF, WF.replace("on: push", "on: [push]"), None),
    ("a job nobody knows", WF, WF + "  neu:\n    e: 1\n", None),
    ("a job that is gone", WF, WF.replace("  test:\n    c: 1\n", ""), {"test"}),
)
MANIFEST = '[workspace]\nmembers = ["a"]\n[workspace.dependencies]\nb = { path = "b" }\nserde = "1"\n[profile.release]\nlto = true\n'
MANIFEST_CASES = (
    ("a new crate", MANIFEST.replace('["a"]', '["a", "c"]').replace("serde", 'c = { path = "c" }\nserde'), False),
    ("a package of others", MANIFEST.replace('"1"', '{ version = "1", features = ["rc"] }'), True),
    ("the profile", MANIFEST.replace("true", '"thin"'), True),
)

# With the partial QEMU jobs (PARTIAL_QEMU): a crate only the phone or the office build runs neither the app job nor
# the installer; a system app runs the app job, not the installer; what every image starts runs both.
PARTIAL_CASES = (
    ("phone-only app (doc)", ["apps/ultar-doc/src/lib.rs"], RUST - {"apps_kern", "installer", "own"}),
    ("system app (editor)", ["apps/ultar-editor/src/lib.rs"], RUST - {"installer", "own"}),
    ("browser (its engine is outside)", ["apps/ultar-web/src/ipc/mod.rs"], RUST - {"installer"}),
    ("init (every image)", ["system/core/ultar-init/src/main.rs"], RUST - {"own"}),
    ("kernel stays whole", ["kernel/ultar-kern/src/main.rs"], QEMU | {"test", "reproducible"}),
    ("QEMU script stays whole", ["tools/kern-test/apps-e2e.sh"], QEMU | {"sign_chain"}),
)


# (change, paths, packages that must be tested, packages that must not); None: the whole workspace
TEST_CASES = (
    ("an app only", ["apps/ultar-tasks/src/main.rs"], {"ultar-tasks"}, {"ultar-audiod", "ultar-infer", "ultar-powerd"}),
    ("a crate many use", ["system/core/ultar-bus/src/lib.rs"], {"ultar-bus", "ultar-sshd", "ultar-launcher"}, set()),
    ("a file another crate's test reads", ["system/core/ultar-launcher/src/lib.rs"], {"ultar-launcher", "ultar-init"}, set()),
    ("a service file", ["rootfs/etc/ultar/services/mesh.toml"], None, None),
    ("documents beside a crate", ["docs/README.md", "apps/ultar-tasks/src/main.rs"], {"ultar-tasks"}, set()),
    ("the lock file", ["Cargo.lock"], None, None),
)


def selftest(crates, fuzzed):
    bad = 0
    try:
        partial = partial_closures(crates)
    except Exception as e:                        # a script names a package that is not in the workspace
        print(f"FAIL  partial QEMU jobs: {type(e).__name__}: {e}")
        return 1
    for job, dirs in partial.items():             # what the scripts build is there and is a real part
        script = " and ".join(PARTIAL_QEMU[job][0]) if job in PARTIAL_QEMU else OWN_LIST
        if not any(d.startswith(("apps/", "system/", "platform/")) for d in dirs):
            bad += 1
            print(f"FAIL  {job}: {script} builds no crate the table knows")
        else:
            print(f"ok    {job}: {len(dirs)} folders from {script}")
    for name, paths, want in PARTIAL_CASES:
        got = set(choose(paths, crates, fuzzed, partial))
        if got != set(want):
            bad += 1
            print(f"FAIL  {name}: missing {sorted(set(want) - got)}, extra {sorted(got - set(want))}")
        else:
            print(f"ok    {name}: {', '.join(j for j in JOBS if j in got) or 'gate only'}")
    for name, paths, want in CASES:
        got = set(choose(paths, crates, fuzzed))
        if got != set(want):
            bad += 1
            print(f"FAIL  {name}: missing {sorted(set(want) - got)}, extra {sorted(got - set(want))}")
        else:
            print(f"ok    {name}: {', '.join(j for j in JOBS if j in got) or 'gate only'}")
    for name, paths, has, hasnot in TEST_CASES:
        got = test_packages(paths, crates)
        wrong = got is not None if has is None else got is None or set(has) - set(got) or set(hasnot) & set(got)
        bad += bool(wrong)
        print(f"{'FAIL ' if wrong else 'ok   '} tests, {name}: {'the workspace' if got is None else f'{len(got)} packages'}")
    for name, old, new, want in WORKFLOW_CASES:
        got = workflow_jobs(old, new)
        wrong = got is not None if want is None else got is None or set(got) != want
        bad += bool(wrong)
        print(f"{'FAIL ' if wrong else 'ok   '} ci.yml, {name}: {'every job' if got is None else sorted(got)}")
    real = workflow_blocks((ROOT / WORKFLOW).read_text())
    unknown = set(real) - set(WORKFLOW_JOBS) - {"", "changes"}
    if unknown or set(WORKFLOW_JOBS) - set(real):
        bad += 1
        print(f"FAIL  WORKFLOW_JOBS and ci.yml: {sorted(unknown | (set(WORKFLOW_JOBS) - set(real)))}")
    for name, new, want in MANIFEST_CASES:
        got = manifest_shapes_build(MANIFEST, new)
        bad += got != want
        print(f"{'ok   ' if got == want else 'FAIL '} Cargo.toml, {name}: {'the build' if got else 'its lists'}")
    left = set(without_passed(everything("t"), {"fuzz": "U", "test": "U"}))
    if left != EVERY - {"fuzz", "test"}:
        bad += 1
        print(f"FAIL  jobs passed in the train: {sorted(left)}")
    try:
        without_passed({}, {"nonsense": "U"})
        bad += 1
        print("FAIL  an unknown job in --bestanden is taken")
    except ValueError:
        print("ok    jobs passed in the train are left out, unknown names refused")
    for c in crates:                              # every member folder exists and is not swallowed by an earlier area
        if not (ROOT / c / "Cargo.toml").is_file():
            bad += 1
            print(f"FAIL  workspace member {c} has no Cargo.toml")
        elif area_of(c + "src/lib.rs", crates)[0] not in ("crate", "rules"):
            bad += 1
            print(f"FAIL  {c}src/lib.rs falls into {area_of(c + 'src/lib.rs', crates)[0]}, not crate")
    for f in fuzzed:                              # what the fuzz targets compile is there
        if not (ROOT / f).exists():
            bad += 1
            print(f"FAIL  the fuzz targets build {f}, which does not exist")
    print(f"BETROFFEN-SELBSTTEST: {'ALLES OK' if bad == 0 else f'{bad} FEHLER'} ({len(CASES)} cases, {len(crates)} crates, "
          f"{len(fuzzed)} fuzzed folders)")
    return 1 if bad else 0


def without_passed(why, passed):
    """<why> without the jobs of <passed> ({job: address of the train's run}); a name nobody knows is an error."""
    if not set(passed) <= set(JOBS):
        raise ValueError(f"--bestanden: no such job {sorted(set(passed) - set(JOBS))}")
    for job in sorted(set(passed) & set(why)):
        print(f"betroffen.py: {job} passed for this tree in the train: {passed[job]}")
    return {job: reasons for job, reasons in why.items() if job not in passed}


def main(argv):
    crates, fuzzed = crate_dirs(), fuzzed_dirs()
    if "--selbsttest" in argv:
        return selftest(crates, fuzzed)
    if "--alles" in argv:
        reason = argv[argv.index("--alles") + 1] if len(argv) > argv.index("--alles") + 1 else "requested"
        report(everything(f"every job: {reason}"), f"Every job ({reason})")
        return 0
    if "--nur" in argv:
        rest = argv[argv.index("--nur") + 1:]
        jobs, reason = rest[0].split(","), " ".join(rest[1:]) or "requested"
        if not set(jobs) <= set(JOBS):
            raise ValueError(f"--nur {rest[0]}: no such job")
        report({job: [reason] for job in jobs}, f"Only {', '.join(jobs)} ({reason})")
        return 0
    if "--dateien" in argv:
        paths = argv[argv.index("--dateien") + 1:]
        report(choose(paths, crates, fuzzed), f"{len(paths)} path(s)")
        report_tests(paths, crates)
        return 0
    base = argv[argv.index("--basis") + 1]
    passed = json.loads(Path(argv[argv.index("--bestanden") + 1]).read_text()) if "--bestanden" in argv else {}
    try:
        partial = partial_closures(crates)
    except Exception as e:                        # fail open: the partial QEMU jobs run like the others
        print(f"betroffen.py: partial QEMU jobs not narrowed ({type(e).__name__}: {e})", file=sys.stderr)
        partial = None
    if "--basen" in argv:                         # push to main: every job against its own last pass
        bases = json.loads(Path(argv[argv.index("--basen") + 1]).read_text())
        why, seen = {}, {}
        for job in JOBS:
            b = bases.get(job) or base
            if b not in seen:
                try:
                    seen[b] = selection(b, crates, fuzzed, partial)[0]
                except (subprocess.CalledProcessError, OSError) as e:
                    seen[b] = everything(f"no diff against {b[:12]} ({type(e).__name__})")
            if job in seen[b]:
                why[job] = seen[b][job] + [f"since {b[:7]}" + (" (its last pass)" if bases.get(job) else "")]
        report(without_passed(why, passed), f"Per job since its last pass on main ({len(bases)} of {len(JOBS)} jobs known; else {base[:12]})")
        return 0
    try:
        why, headline = selection(base, crates, fuzzed, partial)
    except (subprocess.CalledProcessError, OSError) as e:
        report(everything(f"no diff against {base[:12]} ({type(e).__name__})"), "Every job (base not readable)")
        return 0
    if "--grob" in argv and why:
        why = everything(f"main: not only documentation")
    report(without_passed(why, passed), headline)
    report_tests(changed_paths(base, crates)[0], crates)
    return 0


def changed_paths(base, crates):
    """(changed files with Cargo.lock replaced by the manifests of the members it reaches, these members or None)."""
    paths = changed_since(base)
    if "Cargo.lock" not in paths:
        return paths, None
    try:
        members = lock_members(base, crates)
    except Exception as e:                        # old lock not readable, a package outside the workspace: area cargo
        print(f"betroffen.py: Cargo.lock as a whole ({type(e).__name__}: {e})", file=sys.stderr)
        return paths, None
    return [p for p in paths if p != "Cargo.lock"] + [m + "Cargo.toml" for m in members], members


def selection(base, crates, fuzzed, partial):
    """({job: [why]}, headline) for the change base..HEAD; raises when git cannot read the base."""
    paths, members = changed_paths(base, crates)
    headline = f"{len(changed_since(base))} changed file(s) since {base[:12]}"
    extra = {}
    if members is not None:
        extra["supply_chain"] = ["cargo: Cargo.lock"]
        headline += f"; Cargo.lock reaches {len(members)} crate(s)"
        new = foreign_packages((ROOT / "Cargo.lock").read_text()) ^ foreign_packages(old_text(base, "Cargo.lock"))
        if new:
            extra["repro_image"] = [f"packages of others: {', '.join(sorted({n for n, _v, _c in new})[:4])}"]
    if WORKFLOW in paths:
        jobs = workflow_jobs(old_text(base, WORKFLOW), (ROOT / WORKFLOW).read_text())
        if jobs is not None:
            paths = [p for p in paths if p != WORKFLOW]
            headline += f"; ci.yml differs in {', '.join(jobs.values()) or 'no job that has to run'}"
            for output, job in jobs.items():
                extra.setdefault(output, []).append(f"workflow: job {job}")
    if "Cargo.toml" in paths and not manifest_shapes_build(old_text(base, "Cargo.toml"), (ROOT / "Cargo.toml").read_text()):
        paths = [p for p in paths if p != "Cargo.toml"]
        for output in EVERY - REPRO_IMAGE - {"fuzz"}:
            extra.setdefault(output, []).append("cargo: Cargo.toml (its lists of crates)")
    why = choose(paths, crates, fuzzed, partial)
    for job, reasons in extra.items():
        why.setdefault(job, []).extend(reasons)
    return why, headline

if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except Exception as e:                        # fail open: a broken selection runs every job
        print(f"betroffen.py: {type(e).__name__}: {e} - every job runs", file=sys.stderr)
        report(everything(f"selection failed ({type(e).__name__})"), "Every job (selection failed)")
        sys.exit(0)
