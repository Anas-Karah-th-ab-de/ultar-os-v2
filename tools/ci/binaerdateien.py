#!/usr/bin/env python3
"""Programme ohne Quelle im Repository und die Form der Workflows (SA-3 N-07, V-10; SECURITY-CI-REQUIREMENTS CI-S16/CI-S17).

1. Jede Datei im Repository, die ein ausfuehrbares Programm ist (ELF, PE, Mach-O), muss mit Pfad und SHA-256 in
   tools/ci/binaerdateien.sha256 stehen. Eine neue oder geaenderte Datei faellt damit im Pull Request auf; ein
   Eintrag, zu dem es keine Datei mehr gibt, ist ebenfalls ein Befund.
2. Jeder Workflow unter .github/workflows hat `permissions:` auf oberster Ebene, jedes `uses:` nennt einen Commit
   (40 Hex-Ziffern), und kein Schritt holt fremden Quelltext mit `git clone`, ohne dass derselbe Schritt einen Commit
   nennt.
3. Auf dem kleinen Platz (docs/archiv/integration/ci.md "Kleiner Platz", OFFEN-PLAN 1.11) laufen nur die kurzen Jobs aus KURZ:
   ein langer Bau dort haelt die Auswahl der Jobs und das Ergebnis jedes anderen Laufs auf.

Aufruf: python3 tools/ci/binaerdateien.py [--schreiben | --selbsttest]   (--schreiben legt die Liste neu an)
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


# Workflow -> seine kurzen Jobs (gemessen 23./24.12.2026: im Median 9 bis 56 s, statisch und Lizenzen hoechstens 2 min)
KURZ = {
    "ci.yml": {"gate", "changes", "supply-chain", "static-aarch64", "reproducible-image-compare", "kernel", "result"},
    "ui-budgets.yml": {"budgets"},
    "stabilitaet.yml": {"auswertung"},
}
KLEIN = "vars.ULTAR_KLEIN_RUNNER || vars.ULTAR_BAU_RUNNER"
LANG = "vars.ULTAR_KLEIN_RUNNER && vars.ULTAR_BAU_RUNNER || vars.ULTAR_NETZ_RUNNER || vars.ULTAR_BAU_RUNNER"


def plaetze(name, text, kurz):
    """Befunde zu den Plaetzen der Jobs eines Workflows."""
    bad, job, da = [], None, set()
    jobs = text[text.find("\njobs:"):]
    for block in re.split(r"\n(?=  [A-Za-z][\w-]*:\s*(?:#.*)?\n)", jobs)[1:]:
        job = block.split(":")[0].strip()
        m = re.search(r"^    runs-on:(.*(?:\n      .*)*)", block, re.M)
        ort = m.group(1) if m else ""
        if "ULTAR_BAU_RUNNER" not in ort and "ULTAR_KLEIN_RUNNER" not in ort:
            continue
        klein = KLEIN in ort.replace(LANG, "")
        if klein and LANG not in ort:
            da.add(job)
            if job not in kurz:
                bad.append(f"{name}: der Job {job} liegt auf dem kleinen Platz und steht nicht in KURZ (tools/ci/binaerdateien.py)")
        elif LANG not in ort:
            bad.append(f"{name}: runs-on des Jobs {job} nennt ULTAR_BAU_RUNNER ohne die Regel der Plaetze (ci.yml, Kopf)")
    bad += [f"{name}: {j} steht in KURZ und liegt nicht auf dem kleinen Platz" for j in sorted(kurz - da)]
    return bad


def selbsttest():
    def wf(**jobs):
        return "on: push\njobs:\n" + "".join(f"  {j}:\n    name: x\n    runs-on: {o}\n    steps: []\n" for j, o in jobs.items())
    klein, lang = "${{ fromJSON(" + KLEIN + " || 'x') }}", "${{ fromJSON(" + LANG + " || 'x') }}"
    faelle = (("richtig verteilt", wf(kurz=klein, bau=lang, frei="ubuntu-24.04"), 0), ("ein langer Bau auf dem kleinen Platz", wf(kurz=klein, bau=klein), 1),
              ("ein kurzer Job hinter den langen", wf(kurz=lang), 1), ("der alte Ausdruck", wf(kurz=klein, bau="${{ fromJSON(vars.ULTAR_BAU_RUNNER) }}"), 1),
              ("ueber mehrere Zeilen", wf(kurz=klein, bau=">-\n      ${{ fromJSON(a && (" + LANG + ")\n      || (" + KLEIN + ")) }}"), 0))
    schlecht = [f"{was}: {plaetze('t.yml', text, {'kurz'})}" for was, text, n in faelle if len(plaetze("t.yml", text, {"kurz"})) != n]
    for z in schlecht:
        print(f"FAIL  {z}")
    print("BINAERDATEIEN-SELBSTTEST: " + ("FEHLER" if schlecht else "ALLES OK"))
    return 1 if schlecht else 0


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
        bad += plaetze(name, text, KURZ.get(wf.name, set()))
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
    if "--selbsttest" in sys.argv:
        return selbsttest()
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
