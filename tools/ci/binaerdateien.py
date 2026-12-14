#!/usr/bin/env python3
"""Programme ohne Quelle im Repository und die Form der Workflows (SA-3 N-07, V-10; SECURITY-CI-REQUIREMENTS CI-S16/CI-S17).

1. Jede Datei im Repository, die ein ausfuehrbares Programm ist (ELF, PE, Mach-O), muss mit Pfad und SHA-256 in
   tools/ci/binaerdateien.sha256 stehen. Eine neue oder geaenderte Datei faellt damit im Pull Request auf; ein
   Eintrag, zu dem es keine Datei mehr gibt, ist ebenfalls ein Befund.
2. Jeder Workflow unter .github/workflows hat `permissions:` auf oberster Ebene, jedes `uses:` nennt einen Commit
   (40 Hex-Ziffern), und kein Schritt holt fremden Quelltext mit `git clone`, ohne dass derselbe Schritt einen Commit
   nennt.

Aufruf: python3 tools/ci/binaerdateien.py [--schreiben]   (--schreiben legt die Liste aus dem Bestand neu an)
Urteilszeile: BINAERDATEIEN: ALLES OK
"""
import hashlib
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
LISTE = ROOT / "tools/ci/binaerdateien.sha256"
MAGIC = (b"\x7fELF", b"MZ", b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf", b"\xca\xfe\xba\xbe")


def programme():
    files = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True).stdout.split(b"\0")
    found = {}
    for raw in files:
        path = ROOT / raw.decode()
        if not raw or not path.is_file() or path.is_symlink():
            continue
        with open(path, "rb") as fh:
            head = fh.read(4)
        if head.startswith(MAGIC[0]) or head[:2] == MAGIC[1] and pe(path) or head in MAGIC[2:]:
            found[raw.decode()] = hashlib.sha256(path.read_bytes()).hexdigest()
    return found


def pe(path):
    data = path.read_bytes()[:4096]
    if len(data) < 0x40:
        return False
    at = int.from_bytes(data[0x3C:0x40], "little")
    return data[at:at + 4] == b"PE\0\0"


def liste():
    known = {}
    if LISTE.exists():
        for line in LISTE.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                digest, path = line.split(None, 2)[:2]
                known[path] = digest
    return known


def workflows():
    bad = []
    for wf in sorted((ROOT / ".github/workflows").glob("*.y*ml")):
        text = wf.read_text(encoding="utf-8")
        name = wf.relative_to(ROOT)
        if not re.search(r"^permissions:", text, re.M):
            bad.append(f"{name}: kein `permissions:` auf oberster Ebene")
        for n, line in enumerate(text.splitlines(), 1):
            m = re.match(r"\s*(?:-\s*)?uses:\s*(\S+)", line)
            if m and not m.group(1).startswith("./") and not re.search(r"@[0-9a-f]{40}$", m.group(1)):
                bad.append(f"{name}:{n}: `uses: {m.group(1)}` nennt keinen Commit")
            if re.search(r"\bgit clone\b", line) and not line.lstrip().startswith("#") and not re.search(r"\b[0-9a-f]{40}\b", line):
                bad.append(f"{name}:{n}: `git clone` ohne Commit in derselben Zeile")
    return bad


def main():
    found = programme()
    if "--schreiben" in sys.argv:
        old = LISTE.read_text(encoding="utf-8").splitlines() if LISTE.exists() else []
        head = [line for line in old if line.startswith("#")]
        LISTE.write_text("\n".join(head + [f"{d}  {p}" for p, d in sorted(found.items())]) + "\n", encoding="utf-8")
        print(f"{len(found)} Eintraege geschrieben")
        return 0
    known = liste()
    bad = []
    for path, digest in sorted(found.items()):
        if path not in known:
            bad.append(f"{path}: Programm ohne Eintrag in {LISTE.relative_to(ROOT)}")
        elif known[path] != digest:
            bad.append(f"{path}: Inhalt weicht vom Eintrag ab")
    bad += [f"{path}: Eintrag ohne Datei" for path in sorted(set(known) - set(found))]
    bad += workflows()
    for b in bad:
        print(f"FAIL  {b}")
    print(f"Programme: {len(found)} geprueft; Workflows: {len(list((ROOT / '.github/workflows').glob('*.y*ml')))}")
    print("BINAERDATEIEN: ALLES OK" if not bad else f"BINAERDATEIEN: {len(bad)} BEFUND(E)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
