"""The rules of tore.py with stand-in gates (tore.py --selbsttest, job `gate` of the CI)."""
import contextlib
import io
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time

import tore

# what the stand-in gates do; each notes its start and end, so that the test sees what ran side by side
GATES = r'''
name=$1; ort=$ORT
echo "$(date +%s%N) an $name" >> "$ort/zeiten"
trap 'echo "$(date +%s%N) aus $name" >> "$ort/zeiten"' EXIT
w=$(mktemp -d); echo "konsole von $name" > "$w/konsole.log"
case "$name" in
  LOS?) l=$(mktemp); echo "lose von $name" > "$l"; b=$(mktemp); head -c 9000 /dev/zero > "$b"; [ "$name" = LOS1 ] || rm -f "$l" "$b"; exit 3 ;;
  GRUEN) echo "ok    GRUEN: ALLES OK (3 checks)" ;;
  "GRUEN (zweite)") echo "GRUEN: ALLES OK" ;;
  P?) sleep 0.7; echo "$name: ALLES OK" ;;
  MISST?) sleep 0.3; echo "$name: ALLES OK" ;;
  CODE) echo "FAIL  etwas"; rm -rf "$w"; exit 3 ;;
  STUMM) echo "alles gut" ;;
  FRIST) sleep 60; echo "FRIST: ALLES OK" ;;
  TEIL) echo "skip  ein Teil (Werkzeug fehlt)"; echo "TEIL: ALLES OK" ;;
  DARF) echo "skip  ein Teil (QEMU kann es nicht)"; echo "DARF: ALLES OK" ;;
  NETZ1) if [ -e "$ort/netz" ]; then echo "NETZ1: ALLES OK"; else touch "$ort/netz"; echo "UMGEBUNG: Spiegel antwortet nicht"; exit 75; fi ;;
  NETZ2) echo "E: Failed to fetch http://archive.ubuntu.com/x"; exit 100 ;;
  VOLL) echo "vm: No space left on device"; exit 1 ;;
  *) echo "$name: ALLES OK" ;;
esac
rm -rf "$w"
'''
BAU = 'echo "$(date +%s%N) an bau-$1" >> "$ORT/zeiten"; sleep 0.3; echo "$(date +%s%N) aus bau-$1" >> "$ORT/zeiten"; [ "$1" != kaputt ]'


# scripts of this folder that are no gate and that no other script calls: why. A script that stands nowhere is a test that
# nobody runs - apps-funktion.sh was one from 21.12. to 24.12.2026 (switched off in every job)
OHNE_TOR = {
    "dauerlast.sh": "hours of load, by hand",
    "foreign-gtk-kern.sh": "screenshot by hand; FOREIGN-APP-KERN is the gate",
    "geraet-abmelden.sh": "runs on a device, OFFEN-PLAN 3.20",
    "geraet-dateien.sh": "runs on a device, OFFEN-PLAN 9.1, 9.2, 9.3, 9.4, 9.8",
    "geraet-faeden.sh": "runs on a device, OFFEN-PLAN 3.8",
    "geraet-personen.sh": "runs on a device, OFFEN-PLAN 1.6, 9.15, 11.13, 11.23; PERSONEN and SICHERUNG are the gates",
    "geraet-schlaf.sh": "runs on a device, OFFEN-PLAN 3.2 f",
    "geraet-text.sh": "runs on a device, OFFEN-PLAN 5.2b, 5.7; ocr-e2e tests the same on Linux",
    "geraet-treiberprozess.sh": "runs on a device with a restart in between, OFFEN-PLAN 7.24; TREIBER-PROZESS is the gate",
    "geraet-treiber.sh": "runs on a device, OFFEN-PLAN 4.1a, 4.2b, 4.5a, 4.7b, 4.7d, 4.21",
    "geraet-ton-bild.sh": "runs on a device with a monitor that plays sound, OFFEN-PLAN 4.12; PCM-E2E is the gate of the stream",
    "geraet-usb4.sh": "runs on a device with a USB4 dock, OFFEN-PLAN 4.10; PCI-HOTPLUG is the gate of the yes",
    "gfx-capture.sh": "reads a real Intel display",
    "hw-inventur.sh": "reads a real computer",
    "medien-fuzz.sh": "random media, by hand",
    "npu-prozess.sh": "needs the real NPU",
    "s3dev.sh": "developer loop on a device",
    "target-diag.sh": "needs the target computer",
    "usb-net-qemu.sh": "by hand; USBNET is the gate",
    "usb4-passthrough.sh": "needs real USB4",
    "vfio-e610-irq.sh": "needs the real E610",
    "vfio-xhci.sh": "needs the real xHCI",
    "wayland-e2e.sh": "the bridge on Linux, by hand",
    "weckziel.sh": "measurement by hand; WECKZIEL runs in GRUNDLAUF",
    "zwei-netze-tap.sh": "needs taps and a bridge, by hand",
}


def tabelle(*zeilen):
    return [tore.Tor("\t".join((n, str(s), "\x1f".join(o)))) for n, s, *o in zeilen]


def lauf(ort, tafel, neben=2, vergessen=(), **umgebung):
    """Runs the stand-in gates but those in `vergessen`; ({name: state}, results, output, exit code)."""
    alt = dict(os.environ)
    os.environ.update({"ORT": ort, "TORE_PAUSE": "0", **umgebung})
    os.environ.pop("GITHUB_ACTIONS", None)
    for v in ("CI", "KERN_TIEFE", *(t.aus for t in tafel if t.aus)):
        if v not in umgebung:
            os.environ.pop(v, None)
    aus = io.StringIO()
    try:
        with contextlib.redirect_stdout(aus):
            l = tore.Laeufer(["bash", "-c", GATES, "tor"], ["bash", "-c", BAU, "bau"], os.path.join(ort, "tore"), neben,
                             tore.muster_lesen(), bool(os.environ.get("CI")))
            l.laufen([t for t in tore.auswahl(tafel, l, None) if t.name not in vergessen])
            rc = 1 if tore.schluss(l, tafel, "1", 5, neben) else 0
    finally:
        os.environ.clear()
        os.environ.update(alt)
    return {n: e["zustand"] for n, e in l.ergebnis.items()}, l.ergebnis, aus.getvalue(), rc


def zeiten(ort):
    """[(start, end, name)] and how many ran side by side at most."""
    offen, spannen, meist = {}, [], 0
    for z in sorted(open(os.path.join(ort, "zeiten")).read().splitlines(), key=lambda z: int(z.split()[0])):
        t, art, name = z.split(" ", 2)
        if art == "an":
            offen[name] = int(t)
        else:
            spannen.append((offen.pop(name), int(t), name))
        meist = max(meist, sum(not n.startswith("bau-") for n in offen))
    return spannen, meist


def pruefe_urteile(ort):
    tafel = tabelle(("GRUEN", 1), ("GRUEN (zweite)", 1), ("CODE", 1), ("STUMM", 1), ("FRIST", 1, "frist=1"), ("TEIL", 1), ("DARF", 1, "darf=QEMU"),
                    ("NETZ1", 1), ("NETZ2", 1), ("VOLL", 1), ("BAU", 1, "braucht=kaputt"), ("WERKZEUG", 1, "werkzeug=gibt-es-nicht"),
                    ("ABGESCHALTET", 1, "aus=SCHALTER"), ("LOS1", 1), ("LOS2", 1))
    z, e, text, rc = lauf(ort, tafel, 4, CI="1", KERN_TIEFE="voll", SCHALTER="0")
    assert z == {"GRUEN": "ok", "GRUEN (zweite)": "ok", "CODE": "rot", "STUMM": "rot", "FRIST": "rot", "TEIL": "rot", "DARF": "ok", "NETZ1": "ok",
                 "NETZ2": "umgebung", "VOLL": "rot", "BAU": "rot", "WERKZEUG": "fehlt", "ABGESCHALTET": "aus",
                 "LOS1": "rot", "LOS2": "rot"}, z
    assert rc == 1
    assert "ok    GRUEN: ALLES OK (3 checks) [" in text and "ok    GRUEN: ALLES OK (zweite) [" in text, text
    assert re.search(r"^FAIL  NETZ2: UMGEBUNG, nicht der Code: E: Failed to fetch", text, re.M), text
    assert re.search(r"^FAIL  WERKZEUG: es fehlt gibt-es-nicht", text, re.M) and re.search(r"^FAIL  ABGESCHALTET", text, re.M), text
    assert "\n    FAIL  etwas\n" in text, "the lines of a red gate are set in: other tools count FAIL lines"
    assert "TORE: 4 gelaufen und grün, 8 rot, 1 an der Umgebung gescheitert, 1 ohne Werkzeug ausgelassen, 1 abgeschaltet, 0 nicht gelaufen" in text, text
    # the protocol a script removed is there for a red gate, and gone for a green one
    def protokoll(tor):
        d = os.path.join(ort, "tore", tor, "protokolle")
        return [open(os.path.join(b, f)).read() for b, _, fs in os.walk(d) for f in fs]
    assert protokoll("CODE") == ["konsole von CODE\n"] and protokoll("GRUEN") == [], (protokoll("CODE"), protokoll("GRUEN"))
    assert protokoll("FRIST") == ["konsole von FRIST\n"], "a gate that was stopped keeps its protocols too"
    # a text from mktemp has no ending in its name (IPV6-E2E, run 51703965456: nothing left to read); images stay away
    for tor in ("LOS1", "LOS2"):
        assert sorted(protokoll(tor)) == [f"konsole von {tor}\n", f"lose von {tor}\n"], (tor, protokoll(tor))
    assert "zweiter Versuch" in open(os.path.join(ort, "tore/NETZ1/ausgabe.txt")).read()
    # away from the CI a missing tool and a switch are no failure
    z, _, text, rc = lauf(ort, [t for t in tafel if t.name in ("GRUEN", "TEIL", "WERKZEUG", "ABGESCHALTET")], SCHALTER="0")
    assert rc == 0 and z["WERKZEUG"] == "fehlt" and z["TEIL"] == "ok" and "skip  WERKZEUG" in text, (z, text)
    assert lauf(ort, [t for t in tafel if t.name in ("GRUEN", "NETZ2")])[3] == 1, "a broken computer is red as well"
    # in the fast lane a switch is allowed, a missing tool is not
    assert lauf(ort, [t for t in tafel if t.name in ("GRUEN", "ABGESCHALTET")], CI="1", KERN_TIEFE="schnell", SCHALTER="0")[3] == 0
    assert lauf(ort, [t for t in tafel if t.name in ("GRUEN", "WERKZEUG")], CI="1", KERN_TIEFE="schnell")[3] == 1
    _, _, text, rc = lauf(ort, [t for t in tafel if t.name in ("GRUEN", "DARF")], vergessen=("DARF",))
    assert rc == 1 and "FAIL  DARF: nicht gelaufen" in text, "a gate that never started is red"


def pruefe_fehlerstellen():
    bau = "warning: unused\n  --> a.rs:1\n\nerror[E0308]: mismatched types\n  --> b.rs:7\n   |\n7  | x\n\n" + "warning: linker\n\n" * 3000
    stelle = tore.fehlerstellen(bau + "error: could not compile `b`\n")
    assert stelle.splitlines()[:2] == ["error[E0308]: mismatched types", "  --> b.rs:7"], stelle
    assert "could not compile" in stelle and "warning" not in stelle, stelle


def pruefe_nebeneinander(ort):
    tafel = tabelle(*((f"P{i}", 9 - i, "braucht=teil") for i in range(1, 7)), ("MISST1", 9, "allein"), ("MISST2", 3, "allein", "braucht=teil"))
    z, _, _, rc = lauf(ort, tafel, 3)
    spannen, meist = zeiten(ort)
    assert rc == 0 and set(z.values()) == {"ok"} and meist == 3, (z, meist)
    bau = next(s for s in spannen if s[2] == "bau-teil")
    assert all(s[0] >= bau[1] for s in spannen if s[2] != "bau-teil"), "a gate before its piece"
    assert sum(s[2] == "bau-teil" for s in spannen) == 1, "the piece was built twice"
    for a in [s for s in spannen if s[2].startswith("MISST")]:
        assert all(b[1] <= a[0] or b[0] >= a[1] for b in spannen if b is not a), f"{a[2]} was not alone"


def pruefe_teile():
    tafel = tabelle(*((f"T{i}", 5 + (i * 37) % 200, "braucht=kern" + (",programme" if i % 3 else ""), *(["allein"] if i % 11 == 0 else [])) for i in range(60)))
    a = tore.verteilen(tafel, 5)
    assert sorted(t.name for x in a for t in x) == sorted(t.name for t in tafel), "a gate lost or doubled"
    assert [[t.name for t in x] for x in tore.verteilen(list(reversed(tafel)), 5)] == [[t.name for t in x] for x in a], "depends on the order"
    # a gate that is switched off does not shape the shares, and exactly one share reports it
    lang = tore.Tor("LANG\t9000\taus=LANG_AN")
    os.environ["LANG_AN"] = "0"
    try:
        b = [tore.teil_von([*tafel, lang], "kern", 5, i) for i in range(1, 6)]
        assert [[t.name for t in x if t is not lang] for x in b] == [[t.name for t in x] for x in a], "an idle gate moved others"
        assert sum(lang in x for x in b) == 1, "a gate that is off is reported once"
    finally:
        del os.environ["LANG_AN"]
    laengen = [tore.dauer(x, 3) for x in a]
    assert max(laengen) <= 1.15 * min(laengen), laengen
    for schlecht in ("X\t1\tgibtsnicht", "X\t1\tbraucht"):
        try:
            tore.Tor(schlecht + "=1" if "=" not in schlecht and "gibts" in schlecht else schlecht.replace("braucht", "unsinn=1"))
            raise AssertionError(f"{schlecht!r} was taken")
        except ValueError:
            pass


def pruefe_liste():
    """The real table: readable, every script and piece it names exists, no gate beside it, no test script forgotten."""
    def ruf(*b):
        return subprocess.run(["bash", *b], cwd=tore.WURZEL, capture_output=True, text=True, check=True).stdout
    ci = open(os.path.join(tore.HIER, "ci.sh"), encoding="utf-8").read()
    vorbau = open(os.path.join(tore.HIER, "vorbau.sh"), encoding="utf-8").read()
    with tempfile.NamedTemporaryFile("w", suffix=".tsv") as f:
        f.write(ruf("tools/kern-test/ci.sh", "--liste", "--roh"))
        f.flush()
        tafel = tore.lesen(f.name)
    stuecke = ruf("tools/kern-test/vorbau.sh", "--liste").split()
    fehler = [f"{t.name}: no piece {b} in vorbau.sh" for t in tafel for b in t.braucht if b not in stuecke]
    fehler += [f"{x} is missing" for x in sorted(set(re.findall(r"\btools/[\w./-]+\.(?:sh|py)\b", ci + vorbau)))
               if not os.path.exists(os.path.join(tore.WURZEL, x))]
    fehler += [f"ci.sh line {i}: write it as `tor NAME SECONDS [options] -- command` (top of ci.sh)" for i, z in enumerate(ci.splitlines(), 1)
               if re.search(r"\bgate_failed\b|\|\s*brief\b", z)]
    alles = {}
    for ordner in ("tools", "scripts", ".github"):
        for basis, _, namen in os.walk(os.path.join(tore.WURZEL, ordner)):
            for n in namen:
                if n.endswith((".sh", ".py", ".yml", ".toml", ".c", ".md")):
                    pfad = os.path.join(basis, n)
                    alles[os.path.relpath(pfad, tore.WURZEL)] = open(pfad, encoding="utf-8", errors="replace").read()
    for s in sorted(n for n in os.listdir(tore.HIER) if n.endswith(".sh")):
        name = re.compile(rf"(?<![\w-]){re.escape(s)}")  # platten.sh is not named by fremd-platten.sh
        benutzt = [d for d, text in alles.items() if name.search(text) and d not in (f"tools/kern-test/{s}", "tools/kern-test/tore_test.py")]
        if not benutzt and s not in OHNE_TOR:
            fehler.append(f"tools/kern-test/{s}: no gate in ci.sh runs it, no script calls it; add a gate, or the reason to OHNE_TOR in tore_test.py")
        if s in OHNE_TOR and f"tools/kern-test/{s}" in ci:
            fehler.append(f"{s} has a gate and stands in OHNE_TOR")
        # root of a new user namespace is nobody to the files of others: it could not enter the runner's workspace (TCP-VERLUST
        # and EAP-PARTNER, run 51703965456); on a computer where everything belongs to root it works
        text = alles[f"tools/kern-test/{s}"]
        if re.search(rf"als_root .*{re.escape(s)}", ci) and re.search(r"^[^#]*unshare\s+(-\w*U|--user)", text, re.M) and "id -u" not in text:
            fehler.append(f"{s} runs as root and makes a user namespace: `unshare -n` alone when `id -u` is 0")
    fehler += [f"{s} stands in OHNE_TOR and does not exist" for s in OHNE_TOR if not os.path.exists(os.path.join(tore.HIER, s))]
    assert not fehler, "\n".join(fehler)
    return len(tafel)


def pruefe_deckung(ort):
    tafel = tabelle(("A", 1), ("B", 1), ("C", 1, "lauf=apps"))
    def teil(nr, **z):
        p = os.path.join(ort, f"e{nr}.json")
        json.dump({"teil": nr, "rechner": "r", "dauer": 60, "tore": [{"name": n, "zustand": s, "sekunden": 1} for n, s in z.items()]}, open(p, "w"))
        return p
    def gut(*dateien, uebernommen=0):
        with contextlib.redirect_stdout(io.StringIO()):
            return tore.deckung(tafel, dateien, "kern", uebernommen) == 0
    assert gut(teil(1, A="ok"), teil(2, B="ok"))
    assert not gut(teil(1, A="ok")), "a gate that ran nowhere"
    assert not gut(teil(1, A="ok", B="ok"), teil(2, B="ok")), "a gate in two shares"
    assert not gut(teil(1, A="ok"), teil(2, B="rot"))
    assert gut(teil(1, A="ok"), uebernommen=1), "a share taken from another run of the same tree"
    assert not gut(teil(1, A="rot"), uebernommen=1), "what did run must be green"


def pruefe_zusammenfassung(ort):
    """tools/ci/kern-teile.sh over the protocols of the shares, with the real table."""
    os.makedirs(os.path.join(ort, "out"), exist_ok=True)
    liste = os.path.join(ort, "liste")
    with open(liste, "w") as f:
        subprocess.run(["bash", "tools/kern-test/ci.sh", "--liste", "--roh"], cwd=tore.WURZEL, stdout=f, check=True)
    namen = [t.name for t in tore.lesen(liste) if t.lauf == "kern"]
    def lauf(teile, **anders):
        """teile: per share the gates of its result, or a line of uebernommen.txt, or None: nothing was uploaded"""
        w = os.path.join(ort, "teile")
        subprocess.run(["rm", "-rf", w], check=True)
        for nr, t in enumerate(teile, 1):
            d = os.path.join(w, f"kernel-logs-{nr}")
            if isinstance(t, str):
                os.makedirs(d)
                open(os.path.join(d, "uebernommen.txt"), "w").write(t)
            elif t is not None:
                os.makedirs(os.path.join(d, "tore"))
                json.dump({"teil": str(nr), "rechner": "r", "dauer": 9, "tore": [{"name": n, "zustand": anders.get("zustand", "ok"), "sekunden": 1} for n in t]},
                          open(os.path.join(d, "tore/ergebnis.json"), "w"))
                open(os.path.join(d, "ci-kern.log"), "w").write("".join(f"ok    {n}: ALLES OK\n" for n in t) + ("" if anders.get("stumm") else f"CI-KERN-TEIL {nr}: ALLES OK\n"))
        p = subprocess.run(["bash", "tools/ci/kern-teile.sh", w, "5"], cwd=tore.WURZEL, capture_output=True, text=True, env={**os.environ, "NACHWEISE": "0"})
        return p.returncode, p.stdout + p.stderr
    fuenf = [namen[i::5] for i in range(5)]
    zug = "im Merge-Zug bestanden: https://example.invalid/runs/7\n"
    rc, text = lauf(fuenf)
    assert rc == 0 and "KERN-TEILE: ALLES OK" in text, text
    for was, teile, anders in (("a share without protocols", [*fuenf[:4], None], {}), ("a gate nowhere", [fuenf[0][1:], *fuenf[1:]], {}),
                               ("a share without its verdict", fuenf, {"stumm": 1}), ("a red gate", fuenf, {"zustand": "rot"}),
                               ("taken over without saying from where", [*fuenf[:4], "irgendwoher\n"], {})):
        rc, text = lauf(teile, **anders)
        assert rc == 1, f"{was}: {text}"
    assert lauf([*fuenf[:4], zug])[0] == 0 and lauf([zug] * 5)[0] == 0, "shares the train passed for this tree"


def pruefe_abbruch(ort):
    """SIGTERM ends the gates too: a cancelled job must not leave machines running, nor one that was just being started."""
    liste, kind = os.path.join(ort, "liste"), f"sleep 77.{os.getpid()}"
    open(liste, "w").write("LANG\t1\t\n")
    langsam = ("P = tore.subprocess.Popen\ndef Popen(*a, **k):\n    p = P(*a, **k)\n    time.sleep(3)\n    return p\ntore.subprocess.Popen = Popen\n")
    for vorher in ("", langsam):
        for f in ("pid", "auf"):
            if os.path.exists(os.path.join(ort, f)):
                os.remove(os.path.join(ort, f))
        code = ("import sys; sys.path.insert(0, sys.argv[1]); import tore, signal, os, time\n" + vorher +
                f"l = tore.Laeufer(['bash', '-c', 'trap \"echo auf > $ORT/auf\" EXIT; echo $$ > $ORT/pid; {kind} & wait', 'x'], [], os.environ['ORT'] + '/tore', 1, 'x', False)\n"
                "signal.signal(signal.SIGTERM, l.abbruch)\nt = tore.lesen(sys.argv[2])\nl.laufen(t)\nsys.exit(1 if tore.schluss(l, t, None, 1, 1) else 0)")
        p = subprocess.Popen([sys.executable, "-I", "-c", code, tore.HIER, liste], env={**os.environ, "ORT": ort}, stdout=subprocess.PIPE, text=True)
        for _ in range(600):   # a busy computer takes its time
            if os.path.exists(os.path.join(ort, "pid")):
                break
            time.sleep(0.1)
        p.send_signal(signal.SIGTERM)
        text, _ = p.communicate(timeout=60)
        assert p.returncode == 1 and "LANG: abgebrochen" in text, text
        assert os.path.exists(os.path.join(ort, "auf")), "its trap did not run"
        assert subprocess.run(["pgrep", "-f", kind], capture_output=True).returncode == 1, "a child is left"


def main():
    anzahl = pruefe_liste()
    pruefe_teile()
    pruefe_fehlerstellen()
    for f in (pruefe_urteile, pruefe_nebeneinander, pruefe_deckung, pruefe_zusammenfassung, pruefe_abbruch):
        with tempfile.TemporaryDirectory() as ort:
            f(ort)
    print(f"TORE-SELBSTTEST: ALLES OK ({anzahl} Tore in ci.sh; Teile, Urteile, nebeneinander, Deckung, Abbruch)")
    return 0
