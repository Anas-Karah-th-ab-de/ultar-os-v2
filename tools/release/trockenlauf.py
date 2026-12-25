#!/usr/bin/env python3
"""The way of a release up to just before the tag, run without a tag, a real key or a publication (OFFEN-PLAN 7.29;
docs/archiv/integration/release.md "Dry run"). The steps come from the workflows themselves: what runs here is the text that
GitHub runs, in a clean clone of the commit. Evidence: out/trockenlauf/<stage>.txt, ergebnis.json.

  trockenlauf.py [STAGE…] [--app CRATE]     all stages, or these; --app: the one the stage `lieferung` packs
  trockenlauf.py --liste                    the stages; runs nothing
  trockenlauf.py --selbsttest               the rules here, and every step of the workflows is one this tool can judge

  nummer        one version number everywhere; the next free candidate tag
  tor           the release gate as both workflows ask it (GH_TOKEN and GITHUB_REPOSITORY, or the login of `gh`; reads only)
  release       every step of release.yml as the tag would run it, in the pinned Ubuntu 24.04 tree (tools/ci/bau-wurzel.sh)
                with the packages the workflow installs; it publishes into a stand-in `gh`: candidate, version, version again
  signierkette  every step of the CI job "Signing chain": update and media, store, approvals, the root's ceremony, the
                signing service, all with throw-away keys; and the publication lock
  lieferung     the job `build` of deliver.yml for one real app, signed with throw-away keys, checked with the
                recipient's tool as a delivery and as a package alone
  pflichten     the step of deliver.yml that names the open licence duties, for an image with Ultar Office
  abnahme       installation, updates, refused rollback, recovery in QEMU with Secure Boot and TPM (lebenszyklus.sh)
  tag           runs nothing: prints the owner's one command

A stage is `ok`, `FEHLER`, or `OFFEN`: something it needs is not on this computer. The last line and the code: "TROCKENLAUF: ALLES OK"
(0), "TROCKENLAUF: OFFEN …" (2), "TROCKENLAUF: FEHLER …" (1). Needs root or `sudo -n` for the tree, network, about 40 GB.
"""
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORT = ROOT / "out/trockenlauf"
KLON, WURZEL = ORT / "klon", ORT / "wurzel"
IM_BAUM = "/arbeit/ultar-os"   # where bau-wurzel.sh shows the clone
# what a hosted runner has besides the packages of the pinned tree and the steps here call
VOM_RUNNER = ("procps", "jq", "rsync", "wget", "openssh-client")
WORKFLOWS = {"release": ("release.yml", "release"), "signierkette": ("ci.yml", "sign-chain-staging"), "lieferung": ("deliver.yml", "build")}


class Fehler(Exception):
    pass


class Offen(Exception):
    pass


# ---- the steps of a workflow ----

def wert(text):
    """A scalar of the workflow files: quotes and the comment behind it go."""
    text = text.strip()
    if text and text[0] in "'\"" and text.find(text[0], 1) > 0:
        return text[1:text.find(text[0], 1)]
    return re.sub(r"\s+#.*$", "", text)


def schritte(text, job):
    """[{name, if, uses, run, env}] of one job, read in the form this repository writes them."""
    zeilen = text.split("\n")
    anfang = zeilen.index(f"  {job}:")
    ende = next((i for i in range(anfang + 1, len(zeilen)) if re.match(r"  [A-Za-z]", zeilen[i])), len(zeilen))
    steps = next(i for i in range(anfang, ende) if zeilen[i] == "    steps:")
    out, block, env = [], None, None
    for z in zeilen[steps + 1:ende]:
        if block is not None and (not z.strip() or z.startswith(" " * 10)):
            block.append(z[10:])
            continue
        block = None
        m = re.match(r"(?:      - |        )([a-z-]+):(?: (.*))?$", z)
        if not m:
            e = re.match(r"          (\w+): (.*)$", z)
            if e and env is not None:
                env[e[1]] = wert(e[2])
            continue
        if z.startswith("      - "):
            out.append({"env": {}})
        env = out[-1]["env"] if m[1] == "env" else None
        if m[1] == "run" and (m[2] or "").strip() == "|":
            block = out[-1]["run"] = []
        elif m[1] != "env":
            out[-1][m[1]] = wert(m[2] or "")
    for s in out:
        if isinstance(s.get("run"), list):
            s["run"] = "\n".join(s["run"]).rstrip() + "\n"
        s.setdefault("name", s.get("uses", "?").split("@")[0])
    return out


def pakete(text):
    """The packages of an `apt-get install` or of bau-rechner.sh in a step."""
    m = re.search(r"(?:apt-get install|bau-rechner\.sh)((?:[^\n\\]|\\\n)*)", text)
    return [w for w in (m[1] if m else "").replace("\\\n", " ").split() if re.match(r"[a-z0-9]", w)]


# steps that prepare GitHub's computer or belong to GitHub: (pattern in `uses` or `run`, what stands for them here)
ERSATZ = [
    (r"^actions/checkout@", "sauberer Klon des Commits"),
    (r"^actions/cache", "Zwischenspeicher von GitHub, hier ohne"),
    (r"^actions/(upload|download)-artifact@", "Übergabe zwischen Jobs, hier derselbe Ordner"),
    (r"^actions/attest-build-provenance@", "nur für ein öffentliches Repository"),
    (r"apt-get install|bau-rechner\.sh", "Pakete"),
    (r"rustup toolchain install|umgebung\.sh werkzeugkette", "Rust"),
    (r"release-tor\.py lieferung", "Stufe `tor`"),
    (r"/proc/self/mounts", "Reste früherer Jobs auf einem Runner"),
]
# conditions of the steps that are decided the same way on every dry run
BEDINGUNGEN = {
    "github.event.repository.visibility == 'public'": False, "runner.environment == 'self-hosted'": False,
    "runner.environment == 'github-hosted'": False, "needs.office.result == 'success'": False, "failure()": False,
}


def ersatz(s):
    """What stands for this step here, None when it runs as it is."""
    text = s.get("uses") or s.get("run", "")
    grund = next((g for muster, g in ERSATZ if re.search(muster, text)), None)
    if grund is None and "uses" in s:
        raise Fehler(f"Schritt „{s['name']}“: die Action {s['uses']} kennt der Trockenlauf nicht")
    return grund


def einsetzen(text, ausdruecke):
    """The value of `${{ … }}`; an expression nobody entered here is a finding, not an empty string."""
    def eins(m):
        if m[1].strip() not in ausdruecke:
            raise Fehler(f"${{{{ {m[1].strip()} }}}} kennt der Trockenlauf nicht")
        return ausdruecke[m[1].strip()]
    return re.sub(r"\$\{\{(.*?)\}\}", eins, text)


# ---- running them ----

class Protokoll:
    """The evidence of one stage: everything into its file, the short lines on the screen too."""

    def __init__(self, stufe):
        ORT.mkdir(parents=True, exist_ok=True)
        self.pfad, self.zeilen = ORT / f"{stufe}.txt", []
        self.pfad.write_text("", encoding="utf-8")

    def sagen(self, zeile):
        self.zeilen.append(zeile)
        print(f"  {zeile}", flush=True)
        with open(self.pfad, "a", encoding="utf-8") as f:
            f.write(zeile + "\n")

    def lauf(self, args, was, env=None, cwd=None, urteil=None):
        """Runs a command, its output into the file; its last line (or the one that matches `urteil`) is the evidence."""
        t = time.time()
        with open(self.pfad, "a", encoding="utf-8") as f:
            f.write(f"\n===== {was}\n")
            f.flush()
            ab = f.tell()
            rc = subprocess.run(args, stdin=subprocess.DEVNULL, stdout=f, stderr=subprocess.STDOUT, env=env, cwd=cwd).returncode
        with open(self.pfad, encoding="utf-8", errors="replace") as f:
            f.seek(ab)
            text = f.read()
        zeile = next((z.strip() for z in reversed(text.splitlines()) if z.strip() and (not urteil or re.search(urteil, z))), "")
        if rc or urteil and not zeile:
            print("\n".join("      " + z for z in text.splitlines()[-25:]), flush=True)
            raise Fehler(f"{was}: {f'Code {rc}' if rc else 'ohne Urteil'}")
        self.sagen(f"ok    {was} [{time.time() - t:.0f} s]" + (f": {zeile[:200]}" if urteil else ""))
        return text


class Ablauf:
    """The steps of a job one after another as GitHub runs them: `bash -e`, GITHUB_ENV from one to the next."""

    def __init__(self, protokoll, umgebung, ausdruecke, im_baum=False):
        self.p, self.im_baum, self.ausdruecke = protokoll, im_baum, ausdruecke
        self.sicht = IM_BAUM if im_baum else str(KLON)
        self.innen = KLON / "out/.trockenlauf"
        shutil.rmtree(self.innen, ignore_errors=True)
        for d in ("tmp", "bin"):
            (self.innen / d).mkdir(parents=True)
        o = f"{self.sicht}/out/.trockenlauf"
        self.umgebung = {**github(), "RUNNER_TEMP": f"{o}/tmp", "GITHUB_ENV": f"{o}/env", "GITHUB_OUTPUT": f"{o}/output",
                         "GITHUB_STEP_SUMMARY": f"{o}/summary.md", "GITHUB_WORKSPACE": self.sicht, **umgebung}

    def schritt(self, s, mehr=()):
        o = self.innen
        (o / "env").write_text("")
        env = {k: einsetzen(v, self.ausdruecke) for k, v in s["env"].items()}
        (o / "run.sh").write_text(einsetzen(s["run"], self.ausdruecke), encoding="utf-8")
        zeilen = [f"export {k}={shlex.quote(v)}" for k, v in {**self.umgebung, **env, **dict(mehr)}.items()]
        zeilen += [f"export PATH={self.sicht}/out/.trockenlauf/bin:$PATH", f"cd {self.sicht}", f"exec bash -e {self.sicht}/out/.trockenlauf/run.sh"]
        (o / "schritt.sh").write_text("\n".join(zeilen) + "\n", encoding="utf-8")
        args = ["bash", f"{self.sicht}/out/.trockenlauf/schritt.sh"]
        if self.im_baum:
            args = ["bash", str(KLON / "tools/ci/bau-wurzel.sh"), "starten", str(WURZEL), *args]
        text = self.p.lauf(args, f"„{s['name']}“", cwd=KLON)
        for z in (o / "env").read_text(encoding="utf-8").splitlines():
            k, gleich, v = z.partition("=")
            if not gleich or "<<" in k:
                raise Fehler(f"„{s['name']}“: GITHUB_ENV-Zeile {z[:60]!r}")
            self.umgebung[k] = v
        return text

    def alle(self, liste, rust="1.97.0"):
        for s in liste:
            bedingung = re.sub(r"^\$\{\{(.*)\}\}$", r"\1", s.get("if", "")).strip()
            grund = ersatz(s)
            if bedingung and BEDINGUNGEN.get(bedingung, bedingung) is not True:
                if bedingung not in BEDINGUNGEN:
                    raise Fehler(f"„{s['name']}“: die Bedingung {bedingung} kennt der Trockenlauf nicht")
                self.p.sagen(f"-     „{s['name']}“ läuft nur mit {bedingung}")
            elif grund == "Rust":
                da = self.schritt({"name": s["name"], "env": {}, "run": "cargo --version\n"})
                if f"cargo {rust} " not in da:
                    # only what is built in the tree is delivered: there exactly the workflow's version
                    if self.im_baum or f"cargo {rust.rsplit('.', 1)[0]}." not in da:
                        raise Fehler(f"Rust {rust} erwartet, da ist {da.strip()[:60]}")
                    self.p.sagen(f"      dieser Rechner hat {da.strip().split(' (')[0]} statt {rust}")
            elif grund:
                self.p.sagen(f"-     „{s['name']}“ steht hier für: {grund}")
            else:
                self.schritt(s)


def github():
    """The variables GitHub gives every step."""
    sha = git("rev-parse", "HEAD")
    return {"GITHUB_SHA": sha, "GITHUB_REPOSITORY": os.environ.get("GITHUB_REPOSITORY", "trocken/lauf"), "GITHUB_SERVER_URL": "https://github.com",
            "GITHUB_RUN_ID": "1", "GITHUB_RUN_ATTEMPT": "1", "GITHUB_REF": "refs/heads/main", "GITHUB_REF_NAME": "main", "GITHUB_REF_TYPE": "branch",
            "GITHUB_API_URL": "http://127.0.0.1:9", "RUNNER_ENVIRONMENT": "self-hosted", "CI": "true"}   # nothing here asks GitHub


def git(*a):
    return subprocess.run(["git", *a], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()


def klon(p):
    """A clone of exactly this commit with all tags; what is not committed is not in a release either."""
    sha = git("rev-parse", "HEAD")
    if KLON.is_dir() and subprocess.run(["git", "rev-parse", "HEAD"], cwd=KLON, capture_output=True, text=True).stdout.strip() == sha:
        return
    if KLON.exists():
        shutil.rmtree(KLON)
    subprocess.run(["git", "clone", "-q", "--no-checkout", f"file://{ROOT}", str(KLON)], check=True)
    subprocess.run(["git", "checkout", "-q", "--detach", sha], cwd=KLON, check=True)
    p.sagen(f"ok    Klon von {sha[:12]}" + (" (nicht eingecheckte Änderungen bleiben draußen)" if git("status", "--porcelain", "--untracked-files=no") else ""))


def workflow(stufe):
    datei, job = WORKFLOWS[stufe]
    return schritte((ROOT / ".github/workflows" / datei).read_text(encoding="utf-8"), job)


def nummer_und_tag():
    v = (ROOT / "tools/release/VERSION").read_text().strip()
    vergeben = {int(t.rpartition("-rc")[2]) for t in git("tag", "-l", f"v{v}-rc*").split()}
    return v, f"v{v}-rc{max(vergeben, default=0) + 1}"


# ---- the stages ----

def nummer(p, _):
    p.lauf([sys.executable, "-I", "tools/release/versionen.py"], "eine Nummer überall (versionen.py)", cwd=ROOT, urteil=r"^versionen: alle Versionen ")
    v, tag = nummer_und_tag()
    if git("tag", "-l", f"v{v}"):
        raise Fehler(f"v{v} gibt es schon: erst tools/release/versionen.py --set")
    p.sagen(f"ok    nächster Kandidat {tag}, v{v} ist frei")


def tor(p, _):
    if not os.environ.get("GH_TOKEN") and (not shutil.which("gh") or subprocess.run(["gh", "auth", "status"], capture_output=True).returncode):
        raise Offen("kein GH_TOKEN und keine Anmeldung von gh (Leserecht genügt)")
    sha = git("rev-parse", "HEAD")
    r = subprocess.run([sys.executable, "-I", "tools/release/release-tor.py", "lieferung", sha, "os", "beta"], cwd=ROOT, capture_output=True, text=True)
    p.lauf([sys.executable, "-I", "tools/release/release-tor.py", "stand", sha], "Zähler (release-tor.py stand)", cwd=ROOT)
    if r.returncode:
        raise Offen("dieser Commit darf noch nicht hinaus: " + (r.stdout + r.stderr).strip().splitlines()[-1][:200])
    p.sagen("ok    Release-Tor für einen Kandidaten: " + r.stdout.strip().splitlines()[-1][:200])


GH = r"""#!/usr/bin/env bash
# stand-in `gh` of the dry run: checks what release.yml hands over, writes the call down, publishes nothing
set -euo pipefail
[ "$1" = release ] || { echo "gh (Trockenlauf): unbekannt: $*" >&2; exit 1; }
if [ "$2" = view ]; then [ "${GH_VORHANDEN:-}" = 1 ]; exit; fi
kurz=() n=0 gross=0
while [ $# -gt 0 ]; do
  case "$1" in
  dist/*) s=$(stat -c %s "$1"); [ "$s" -gt 0 ] && [ "$s" -lt 2147483648 ] || { echo "gh (Trockenlauf): $1 hat $s Byte" >&2; exit 1; }
    n=$((n + 1)); gross=$((gross + s)) ;;
  --notes-file) z=$(wc -m <"$2"); [ "$z" -le 125000 ] || { echo "gh (Trockenlauf): $z Zeichen Text, GitHub nimmt 125000" >&2; exit 1; }
    kurz+=("Text mit $z Zeichen"); shift ;;
  *) kurz+=("$1") ;;
  esac
  shift
done
[ "$n" -gt 0 ] || [ "${kurz[1]}" = edit ] || { echo "gh (Trockenlauf): keine Datei" >&2; exit 1; }
echo "VERÖFFENTLICHUNG: gh ${kurz[*]} ($n Dateien, $((gross >> 20)) MB)"
"""


def baum(liste, p):
    """The pinned tree with exactly the packages the workflow installs."""
    if shutil.which("mmdebstrap") is None or os.getuid() and subprocess.run(["sudo", "-n", "true"], capture_output=True).returncode:
        raise Offen("mmdebstrap und root oder `sudo -n` für den Ubuntu-24.04-Baum fehlen")
    mehr = [x for s in liste if ersatz(s) == "Pakete" for x in pakete(s["run"])]
    os.environ["ULTAR_BAU_ZUSATZ"] = " ".join([*mehr, *VOM_RUNNER])
    p.lauf(["bash", str(KLON / "tools/ci/bau-wurzel.sh"), "bauen", str(WURZEL)], f"Ubuntu-24.04-Baum mit {len(mehr)} Paketen des Ablaufs", urteil="^BAU-WURZEL: OK")


def release(p, _):
    klon(p)
    liste = workflow("release")
    baum(liste, p)
    v, tag = nummer_und_tag()
    a = Ablauf(p, {"GITHUB_REF_TYPE": "tag", "GITHUB_REF_NAME": tag, "GITHUB_REF": f"refs/tags/{tag}"},
               {"github.token": "trockenlauf", "steps.attest.outcome": "skipped"}, im_baum=True)
    (a.innen / "bin/gh").write_text(GH, encoding="utf-8")
    (a.innen / "bin/gh").chmod(0o755)
    a.alle(liste)
    p.lauf(["sha256sum", "-c", "--quiet", "SHA256SUMS"], f"{len(os.listdir(KLON / 'dist'))} Dateien in dist/, Prüfsummen", cwd=KLON / "dist")
    fehlt = [n for n in (f"UltarFlash-{v}.msi", f"UltarFlash-{v}.zip", "uapp-x86_64", "ultar-admin-x86_64", f"ultar-os-{tag}.cdx.json",
                         f"ultar-provenance-{tag}.json", f"CHANGELOG-{tag}.md") if not (KLON / "dist" / n).is_file()]
    if fehlt:
        raise Fehler("nicht in dist/: " + ", ".join(fehlt))
    # the ways of the last step a candidate does not take: a version for production, and a release that exists already
    letzter = liste[-1]
    if a.umgebung.get("PRODUKTION") != "nein":
        raise Fehler("ein Kandidat ohne signierte Herkunft gilt als Produktion")
    texte = [a.schritt({**letzter, "name": f"{letzter['name']} ({was})"}, mehr) for was, mehr in (
        ("Version für den Betrieb", {"PRODUKTION": "ja"}), ("Release gibt es schon", {"GH_VORHANDEN": "1"}))]
    if "--prerelease" in texte[0] or "edit" not in texte[1]:
        raise Fehler("Vorabversion und Version werden verwechselt")
    for z in re.findall(r"^VERÖFFENTLICHUNG: .*$", p.pfad.read_text(encoding="utf-8"), re.M):
        p.sagen(f"      {z}")


def signierkette(p, _):
    klon(p)
    a = Ablauf(p, {}, {})
    a.alle(workflow("signierkette"))
    p.lauf(["bash", "tools/release/test-release-guard.sh"], "Veröffentlichungssperre", cwd=KLON, urteil="^RELEASE-GUARD-TEST: ALLES OK")


SIGNIEREN = r"""set -euo pipefail
R=$PWD/tools/release; T=$1; rm -rf "$T"; mkdir -p "$T"
[ -x "$2/ultar-signd" ] || bash "$R/deliver.sh" tools "$2"
export ULTAR_TEST_SIGNER_DIR=$T/schluessel ULTAR_SIGNER=$R/test-signer.sh ULTAR_TOOLS=$2 ULTAR_BEILAGEN=$PWD/delivery-in
for n in store system os update boot-kernel boot-rescue boot-root; do sh "$ULTAR_SIGNER" keygen "$n" ed25519; done
sh "$ULTAR_SIGNER" keygen sb-db rsa
pub() { "$ULTAR_SIGNER" public "$1" | sed 's/^302a300506032b6570032100//'; }
export ULTAR_TRUST=$T/anker ULTAR_KEYS=$T/keys; mkdir -p "$ULTAR_TRUST/trusted-keys/system" "$ULTAR_TRUST/update-keys" "$ULTAR_KEYS"
pub store >"$ULTAR_TRUST/trusted-keys/km-code-craft.ed25519"; pub system >"$ULTAR_TRUST/trusted-keys/system/km-code-craft.ed25519"
pub update >"$ULTAR_TRUST/update-keys/km-code-craft.ed25519"
"$2/ultar-signd" ssh-signers ext: >"$ULTAR_KEYS/ultar-allowed-signers"
ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps delivery-in/*.zip "$T/out"
P=(python3 -I "$R/pruefe-lieferung.py") S=(--signierer "$ULTAR_KEYS/ultar-allowed-signers" --commit "$(git rev-parse HEAD)")
"${P[@]}" "$T/out" "${S[@]}"
for u in "$T"/out/*.uap; do
  n=$(basename "$u" .uap); mkdir -p "$T/allein"; cp "$u" "$T/out/nachweise--$n".* "$T/allein/"
  "${P[@]}" "$T/allein/$n.uap" "${S[@]}"
done
echo "SIGNIERT: $(cd "$T/out" && ls | wc -l) Dateien, $(cd "$T/out" && ls ./*.uap | wc -l) Paket(e) auch allein geprüft"
"""


def lieferung(p, app):
    klon(p)
    ein = {"kind": "apps", "apps": app, "remove": "", "model": "", "runtime": "linux", "edition": "desktop", "channel": "beta", "notes_ar": "-", "notes_en": "-",
           "notes_de": "-"}
    a = Ablauf(p, {"KIND": "apps", "APPS": app, "MODEL": "", "RUNTIME": "linux", "EDITION": "desktop", "CHANNEL": "beta", "ULTAR_STORE_REMOVE": "",
                   "NOTES_AR": "-", "NOTES_EN": "-", "NOTES_DE": "-"},
               {**{f"inputs.{k}": v for k, v in ein.items()}, "vars.ULTAR_QUELLEN_EIGENE": "", "needs.office.result": "skipped"})
    shutil.rmtree(KLON / "delivery-in", ignore_errors=True)
    a.alle(workflow("lieferung"))
    p.lauf(["bash", "-c", SIGNIEREN, "signieren", str(ORT / "signiert"), str(ORT / "werkzeuge")], "signiert mit Wegwerfschlüsseln, geprüft wie beim Empfänger",
           cwd=KLON, urteil="^SIGNIERT: ")


def pflichten(p, _):
    klon(p)
    s = next(s for s in workflow("lieferung") if "lizenzpflichten.py" in s.get("run", ""))
    a = Ablauf(p, {"KIND": "os", "RUNTIME": ""}, {"vars.ULTAR_QUELLEN_EIGENE": "", "needs.office.result": "success"})
    ein = KLON / "delivery-in"
    shutil.rmtree(ein, ignore_errors=True)
    ein.mkdir()
    (ein / "ultar-build.json").write_text(json.dumps({"kind": "os", "channel": "beta", "edition": "desktop", "commit": github()["GITHUB_SHA"], "run": "1"}))
    text = a.schritt(s)
    for z in re.findall(r"^(?:OFFEN|LIZENZPFLICHTEN:) .*$", text, re.M):
        p.sagen(f"      {z[:230]}")


def abnahme(p, _):
    klon(p)
    fehlt = [w for w in ("qemu-system-x86_64", "swtpm", "sbsign", "virt-fw-vars", "mkfs.vfat", "mke2fs") if not shutil.which(w)]
    if fehlt:
        raise Offen(f"{', '.join(fehlt)} fehlt")
    p.lauf(["bash", "tools/kern-test/lebenszyklus.sh"], "ganzer Lebenszyklus auf einer Platte", env={**os.environ, "TEIL": "alles"}, cwd=KLON,
           urteil="^LEBENSZYKLUS: ALLES OK")


def tag(p, _):
    name = nummer_und_tag()[1]
    p.sagen(f"      Inhaber, auf main und nach grünem Tor:  git tag -a {name} -m 'Ultar OS {name}' {git('rev-parse', 'HEAD')[:12]} && git push origin {name}")


STUFEN = [nummer, tor, release, signierkette, lieferung, pflichten, abnahme, tag]


def fahren(stufen, app):
    ergebnis = []
    for s in stufen:
        p, t = Protokoll(s.__name__), time.time()
        print(f"== {s.__name__}", flush=True)
        try:
            s(p, app)
            zustand, grund = "ok", ""
        except Offen as e:
            zustand, grund = "OFFEN", str(e)
        except (Fehler, OSError, subprocess.CalledProcessError) as e:
            zustand, grund = "FEHLER", str(e)
        ergebnis.append({"stufe": s.__name__, "zustand": zustand, "grund": grund, "sekunden": round(time.time() - t), "belege": p.zeilen})
        print(f"{zustand:6}{s.__name__} [{ergebnis[-1]['sekunden']} s] {grund}".rstrip(), flush=True)
        (ORT / "ergebnis.json").write_text(json.dumps({"commit": git("rev-parse", "HEAD"), "stufen": ergebnis}, indent=1, ensure_ascii=False) + "\n")
    rc, zeile = urteil(ergebnis)
    print(zeile)
    return rc


def urteil(ergebnis):
    rot = [e["stufe"] for e in ergebnis if e["zustand"] == "FEHLER"]
    offen = [e["stufe"] for e in ergebnis if e["zustand"] == "OFFEN"]
    text = f"FEHLER ({', '.join(rot)})" if rot else f"OFFEN ({', '.join(offen)})" if offen else f"ALLES OK ({len(ergebnis)} Stufen)"
    return (1 if rot else 2 if offen else 0), f"TROCKENLAUF: {text}"


# ---- self-test ----

PROBE = """jobs:
  eins:
    steps:
      - uses: actions/checkout@abc # v7
        with:
          fetch-depth: 0
      - name: Zwei   # Bemerkung
        # eine Bemerkung
        if: ${{ failure() }}
        env:
          A: ${{ github.token }}
          B: "x y"
        run: |
          echo "eins"

            eingerückt
      - name: Drei
        run: echo drei # Rest
  zwei:
    steps:
      - run: echo fremd
"""


def selbsttest():
    s = schritte(PROBE, "eins")
    faelle = [
        ("Schritte eines Jobs, nicht die des nächsten", [x["name"] for x in s], ["actions/checkout", "Zwei", "Drei"]),
        ("mehrzeiliger Befehl mit Einrückung", s[1]["run"], 'echo "eins"\n\n  eingerückt\n'),
        ("Umgebung, Bedingung, Bemerkung", (s[1]["env"], s[1]["if"], s[2]["run"]), ({"A": "${{ github.token }}", "B": "x y"}, "${{ failure() }}", "echo drei")),
        ("Ausdruck eingesetzt", einsetzen("a${{ x.y }}b", {"x.y": "1"}), "a1b"),
        ("Pakete eines Schritts", pakete("sudo apt-get update\n sudo apt-get install -y -q zip \\\n  mono-mcs\n echo x"), ["zip", "mono-mcs"]),
        ("Urteil", [urteil([{"stufe": "a", "zustand": z}, {"stufe": "b", "zustand": "ok"}])[0] for z in ("ok", "OFFEN", "FEHLER")], [0, 2, 1]),
    ]
    for was, f in (("fremder Ausdruck", lambda: einsetzen("${{ secrets.X }}", {})), ("fremde Action", lambda: ersatz({"name": "x", "uses": "wer/was@1"}))):
        try:
            faelle.append((was, f(), "Fehler"))
        except Fehler:
            faelle.append((was, "Fehler", "Fehler"))
    faelle += attrappe()
    # every step of the real workflows: known action, known condition, known expressions
    for stufe in WORKFLOWS:
        for x in workflow(stufe):
            bedingung = re.sub(r"^\$\{\{(.*)\}\}$", r"\1", x.get("if", "")).strip()
            unbekannt = [bedingung] * (bool(bedingung) and bedingung not in BEDINGUNGEN)
            faelle.append((f"{stufe}: „{x['name']}“", (ersatz(x) or "run" in x) and not unbekannt, True))
    falsch = [f"FAIL  {n}: {got!r} statt {want!r}" for n, got, want in faelle if got != want]
    print("\n".join(falsch + [f"TROCKENLAUF-SELBSTTEST: {'FEHLER' if falsch else 'ALLES OK'} ({len(faelle)} Fälle)"]))
    return 1 if falsch else 0


def attrappe():
    """The stand-in `gh` refuses what GitHub refuses."""
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        (t / "dist").mkdir()
        (t / "dist/a").write_text("a")
        (t / "dist/leer").write_text("")
        (t / "kurz").write_text("x")
        (t / "lang").write_text("ä" * 125001)
        (t / "gh").write_text(GH, encoding="utf-8")

        def gh(*a, **env):
            return subprocess.run(["bash", str(t / "gh"), "release", *a], cwd=t, env={**os.environ, "LC_ALL": "C.UTF-8", **env}, capture_output=True, text=True)
        return [
            ("gh: Release anlegen", gh("create", "v1", "dist/a", "--notes-file", "kurz").stdout, "VERÖFFENTLICHUNG: gh release create v1 Text mit 1 Zeichen (1 Dateien, 0 MB)\n"),
            ("gh: abgelehnt: zu langer Text, leere Datei, keine Datei", [gh("create", "v1", *a).returncode for a in (
                ("dist/a", "--notes-file", "lang"), ("dist/leer",), ("--notes-file", "kurz"))], [1, 1, 1]),
            ("gh: gibt es das Release?", [gh("view", "v1").returncode, gh("view", "v1", GH_VORHANDEN="1").returncode], [1, 0]),
        ]


def main(a):
    if a == ["--selbsttest"]:
        return selbsttest()
    if a == ["--liste"]:
        print("\n".join(s.__name__ for s in STUFEN))
        return 0
    app = a.pop(a.index("--app") + 1) if "--app" in a[:-1] else "ultar-terminal"
    namen = [x for x in a if x != "--app"]
    if not set(namen) <= {s.__name__ for s in STUFEN}:
        sys.exit(__doc__)
    return fahren([s for s in STUFEN if not namen or s.__name__ in namen], app)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
