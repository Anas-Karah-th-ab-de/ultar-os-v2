#!/usr/bin/env python3
"""Names every licence duty that is still open for ONE delivery, before it is signed (OFFEN-PLAN 7.34 f; docs/archiv/integration/release.md
"Licence duties of a delivery"). Reads what the build job hands over; nothing is loaded, nothing is changed.

  lizenzpflichten.py <delivery-in> [--streng] [--md <file>]
        <delivery-in>   ultar-build.json, ultar-sbom.cdx.json, paket--<stem>.cdx.json (store packages), ultar-quellen.tar
        --streng        exit 1 as long as one duty is open (default: exit 0, the list is the result)
        --md            the list as a table, for the run's summary
  lizenzpflichten.py --selbsttest

Judged from the files: is the source of every copyleft part in the source package; do the licence texts travel in every store
package; does an area carry the copyright file of each of its packages; is a licence unknown. What no file shows (the
portal, relinking, decisions of the owner) stands in lizenzpflichten.toml until somebody enters `erledigt` there.
Lines: "OFFEN <duty> [<licence>]: <what is missing> - <who>" and "ok <duty>: …"; last line "LIZENZPFLICHTEN: … OFFEN" or
"LIZENZPFLICHTEN: KEINE OFFEN" (exit 0), "LIZENZPFLICHTEN: FEHLER …" (exit 2: the delivery cannot be judged).
"""
import json
import re
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path

HIER = Path(__file__).resolve().parent
sys.path.insert(0, str(HIER.parents[1] / "tools/ci"))
import laufzeit_sbom  # noqa: E402

VON_HAND = HIER / "lizenzpflichten.toml"
# packages of the build computer that only build: nothing of them is in what is delivered
NUR_BAU = ("Uebersetzer der C-Teile", "Binder")


class Fehler(Exception):
    pass


def lizenz(c):
    """The licence of a component as one text."""
    return " AND ".join(l.get("expression") or l["license"].get("name", "") for l in c.get("licenses", [])) or "keine Angabe"


def copyleft(text):
    """Whether something copyleft stays when every choice (OR) is made in favour of the other side."""
    teile = re.split(r"\s+AND\s+|,", text)
    return any(all(laufzeit_sbom.COPYLEFT.search(w) for w in re.split(r"\s+OR\s+|/", t.strip("() "))) for t in teile if t.strip())


def eigenschaft(c, name):
    return next((p["value"] for p in c.get("properties", []) if p["name"] == name), None)


def stuecklisten(ordner):
    """[(file, document)] of all SBOMs of the delivery."""
    namen = sorted(p for p in ordner.iterdir() if p.name == "ultar-sbom.cdx.json" or p.name.startswith("paket--"))
    if not any(p.name == "ultar-sbom.cdx.json" for p in namen):
        raise Fehler("ultar-sbom.cdx.json fehlt")
    return [(p.name, json.loads(p.read_text(encoding="utf-8"))) for p in namen]


def quellen(ordner):
    """(names in the source package, what it says is missing)."""
    with tarfile.open(ordner / "ultar-quellen.tar") as tar:
        namen = tar.getnames()
        text = tar.extractfile("UEBERSICHT.txt").read().decode()
    return namen, re.findall(r"^- (.+)$", text.partition("Nicht in diesem Paket:")[2], re.M)


def quelltext(c, namen):
    """Whether the source package holds the source of the copyleft component <c>."""
    ref, name, version = c["bom-ref"], c["name"], c.get("version", "")
    if ref.startswith("pkg:cargo/"):
        return f"kisten/{name}-{version}.crate" in namen
    if ref.startswith("pkg:deb/"):
        paket, _, stand = (eigenschaft(c, "ultar:quellpaket") or "").partition(" ")
        return any(n.startswith(f"ubuntu/{paket}_{stand.replace(':', '%3a')}/") for n in namen)
    ort = {"ibisOffice": "office/ibis-office.tar.xz", "glibc": "office/glibc/"}.get(name) or f"android/{name}.tar.xz"
    if name.startswith("Hunspell"):
        ort = "woerterbuecher/"
    if name.startswith("eSpeak NG"):
        ort = "espeak-ng/"
    if name.startswith("BusyBox"):
        ort = "ubuntu/busybox_"
    if name.startswith("GNU C Library"):
        ort = "ubuntu/glibc_"
    return any(n.startswith(ort) for n in namen)


def geliefert(c, art):
    """Whether the component of the catalogue is in this kind of delivery at all."""
    ort = eigenschaft(c, "ultar:ort")
    if ort is None:
        return eigenschaft(c, "ultar:zweck") not in NUR_BAU
    if c["name"].startswith(("BusyBox", "Hunspell", "eSpeak NG")):
        return art in ("os", "update")
    return ort == "abbild" and (c["name"] != "ibisOffice" or art != "components")


def aus_den_dateien(ordner, art):
    """(open duties, fulfilled ones) that the files show: [(duty, licence, what, who)], [(duty, what)]."""
    offen, gut = [], []
    listen = stuecklisten(ordner)
    namen, fehlend = quellen(ordner)
    pakete = [(n, d) for n, d in listen if n.startswith("paket--")]
    if art in ("apps", "components") and not pakete:
        raise Fehler("keine Stückliste je Paket (paket--*.cdx.json)")
    # a store package alone says what it holds; the image is described by the SBOM of the delivery
    teile = {}
    for _, d in pakete if art in ("apps", "components") else listen:
        for c in d["components"]:
            if geliefert(c, art):
                teile.setdefault(c["bom-ref"].partition("#")[0], c)
    ohne, bereiche = {}, {}
    for c in teile.values():
        if c["bom-ref"].startswith("pkg:deb/") and eigenschaft(c, "ultar:bereich") not in ("baurechner", None):
            if copyleft(lizenz(c)) or lizenz(c).startswith("siehe "):
                bereiche.setdefault(eigenschaft(c, "ultar:bereich"), []).append(c)
        elif copyleft(lizenz(c)) and not quelltext(c, namen):
            ohne[f"{c['name']} {c.get('version', '')}".strip()] = lizenz(c)
    offen += [("Quelltext", lz, f"{n}: nicht im Quelltextpaket", "Bau (tools/release/quellen.py)") for n, lz in sorted(ohne.items())]
    for name, liste in sorted(bereiche.items()):
        unklar = sum(lizenz(c).startswith("siehe ") for c in liste)
        offen.append(("Quelltext", "GPL, LGPL u. a.", f"Bereich {name}: {len(liste) - unklar} Copyleft-Pakete und {unklar} mit frei formuliertem "
                      "Lizenztext; das Quelltextpaket nennt nur ihre Adressen bei Ubuntu", "Inhaber (selbst bereithalten oder schriftliches Angebot)"))
    offen += [("Quelltext", "-", p, "Inhaber") for p in fehlend if not p.startswith("Bereich ") and "ibisOffice" not in p]
    if not ohne:
        gut.append(("Quelltext", f"{sum(copyleft(lizenz(c)) for c in teile.values() if not c['bom-ref'].startswith('pkg:deb/ubuntu') )} "
                    f"Copyleft-Teile außerhalb der Bereiche, jeder im Quelltextpaket ({len(namen)} Dateien)"))
    unbekannt = sorted(f"{c['name']} {c.get('version', '')}" for c in teile.values() if lizenz(c) in ("NOASSERTION", "keine Angabe", "unbekannt")
                       and not (c["bom-ref"].startswith("pkg:cargo/") and c["type"] == "application"))
    offen += [("Unbekannte Lizenz", "-", n, "Bau (tools/ci/fremdbestandteile.toml)") for n in unbekannt]
    if art == "apps":
        for n, d in pakete:
            drin = {f["name"] for f in d["metadata"]["component"].get("components", [])}
            fehlt = {"lizenzen/rust-kisten.txt", "lizenzen/UEBERSICHT.txt", "lizenzen/glibc-LGPL-2.1.txt"} - drin
            if fehlt:
                offen.append(("Lizenztexte", "MIT, BSD, Apache-2.0, OFL …", f"{n[7:-9]}: {', '.join(sorted(fehlt))} fehlt im Paket", "Bau (build-apps.sh)"))
        gut += [("Lizenztexte", f"{len(pakete)} Pakete geprüft")]
    return offen, gut


def von_hand(art, listen, datei=VON_HAND):
    """The duties of the file that concern this delivery."""
    da = {(c["name"], eigenschaft(c, "ultar:ort")) for _, d in listen for c in d["components"]}
    offen, gut = [], []
    for p in tomllib.loads(datei.read_text(encoding="utf-8"))["pflicht"]:
        treffer = False
        for t in p.get("teil", "").split("|"):
            name, _, ort = t.partition("@")
            # what lies in the browser bundle only counts when a delivery carries that bundle: none does yet
            treffer = treffer or not name or (not ort and any(n == name for n, _ in da))
        if art not in p["gilt"] or not treffer:
            continue
        if p.get("erledigt"):
            gut.append((p["name"], f"erledigt {p['erledigt']}"))
        else:
            fehlt = p["fehlt"] + (f" [entschieden {p['entschieden']}]" if p.get("entschieden") else "")
            offen.append((p["name"], p["lizenz"], fehlt, p["wer"]))
    return offen, gut


def pruefen(ordner, datei=VON_HAND):
    ordner = Path(ordner)
    art = json.loads((ordner / "ultar-build.json").read_text(encoding="utf-8"))["kind"]
    if art == "models":
        return art, [], [("Modelle", "nur signierte Prüfsummen; die Lizenz jedes Modells prüft modell-holen.py")]
    offen, gut = aus_den_dateien(ordner, art)
    mehr, auch = von_hand(art, stuecklisten(ordner), datei)
    return art, offen + mehr, gut + auch


def ausgeben(art, offen, gut, md):
    for name, was in gut:
        print(f"ok    {name}: {was}")
    for name, lz, was, wer in offen:
        print(f"OFFEN {name} [{lz}]: {was} - {wer}")
    if md:
        zeilen = [f"### Lizenzpflichten ({art})", "", "| Pflicht | Lizenz | offen | wer |", "|---|---|---|---|"]
        zeilen += ["| " + " | ".join(x.replace("|", "/") for x in o) + " |" for o in offen] or ["| keine offen | | | |"]
        Path(md).write_text("\n".join(zeilen) + "\n", encoding="utf-8")
    print(f"LIZENZPFLICHTEN: {f'{len(offen)} OFFEN' if offen else 'KEINE OFFEN'} ({art}, {len(gut)} erfüllt)")


def selbsttest():
    """Deliveries made by hand: one complete, then each duty broken once."""
    import io
    faelle = []

    def teil(ref, name, version, lz, **p):
        return {"type": "library", "bom-ref": ref, "name": name, "version": version, "licenses": [{"expression": lz}],
                "properties": [{"name": f"ultar:{k}", "value": v} for k, v in p.items()]}
    kiste = teil("pkg:cargo/symphonia@0.5", "symphonia", "0.5", "MPL-2.0", bau="system")
    wahl = teil("pkg:cargo/r@1", "r", "1", "MIT OR GPL-3.0-only")
    glibc = teil("pkg:deb/ubuntu/libc6-dev@2.39#baurechner", "libc6-dev", "2.39", "LGPL-2.1", bereich="baurechner", quellpaket="glibc 2.39", zweck="statisch")
    gcc = teil("pkg:deb/ubuntu/gcc@13#baurechner", "gcc", "13", "GPL-3.0", bereich="baurechner", quellpaket="gcc 13", zweck=NUR_BAU[0])
    texte = ["lizenzen/rust-kisten.txt", "lizenzen/UEBERSICHT.txt", "lizenzen/glibc-LGPL-2.1.txt"]

    def lieferung(art, teile, dateien=texte, archiv=("kisten/symphonia-0.5.crate", "ubuntu/glibc_2.39/glibc.dsc"), fehlt=()):
        t = Path(tempfile.mkdtemp(dir=wurzel))
        (t / "ultar-build.json").write_text(json.dumps({"kind": art}))
        haupt = {"metadata": {"component": {"components": [{"name": n} for n in dateien]}}, "components": teile}
        (t / "ultar-sbom.cdx.json").write_text(json.dumps(haupt))
        if art in ("apps", "components"):
            (t / "paket--x-1.cdx.json").write_text(json.dumps(haupt))
        with tarfile.open(t / "ultar-quellen.tar", "w") as tar:
            for n, inhalt in [("UEBERSICHT.txt", "Quelltexte\n" + ("\nNicht in diesem Paket:\n" + "".join(f"- {f}\n" for f in fehlt) if fehlt else ""))] \
                    + [(n, "x") for n in archiv]:
                info = tarfile.TarInfo(n)
                info.size = len(inhalt.encode())
                tar.addfile(info, io.BytesIO(inhalt.encode()))
        return t

    def namen(t, datei):
        return sorted(o[0] for o in pruefen(t, datei)[1])
    with tempfile.TemporaryDirectory() as wurzel:
        leer = Path(wurzel) / "leer.toml"
        leer.write_text("pflicht = []\n")
        hand = Path(wurzel) / "hand.toml"
        hand.write_text('[[pflicht]]\nname = "A"\nlizenz = "l"\ngilt = ["apps"]\nfehlt = "f"\nwer = "w"\n'
                        '[[pflicht]]\nname = "B"\nlizenz = "l"\ngilt = ["apps"]\nteil = "libc6-dev"\nfehlt = "f"\nwer = "w"\nentschieden = "ja"\n'
                        '[[pflicht]]\nname = "C"\nlizenz = "l"\ngilt = ["apps"]\nfehlt = "f"\nwer = "w"\nerledigt = "heute"\n'
                        '[[pflicht]]\nname = "D"\nlizenz = "l"\ngilt = ["os"]\nfehlt = "f"\nwer = "w"\n')
        alles = [kiste, wahl, glibc, gcc]
        faelle += [
            ("a complete delivery", namen(lieferung("apps", alles), leer), []),
            ("MPL crate without its source", namen(lieferung("apps", alles, archiv=("ubuntu/glibc_2.39/x",)), leer), ["Quelltext"]),
            ("C library without its source", namen(lieferung("apps", alles, archiv=("kisten/symphonia-0.5.crate",)), leer), ["Quelltext"]),
            ("a package without licence texts", namen(lieferung("apps", alles, dateien=texte[1:]), leer), ["Lizenztexte"]),
            ("an area: only addresses", namen(lieferung("components", [teil("pkg:deb/ubuntu/bash@5#b", "bash", "5", "GPL-3.0", bereich="b")]), leer), ["Quelltext"]),
            ("a part without a licence", namen(lieferung("apps", alles + [teil("ultar:x", "x", "1", "NOASSERTION", ort="abbild")]), leer), ["Unbekannte Lizenz"]),
            ("what the source package names itself", namen(lieferung("os", alles, fehlt=["etwas"]), leer), ["Quelltext"]),
            ("duties by hand: only the open ones of this delivery", namen(lieferung("apps", alles), hand), ["A", "B"]),
            ("by hand: only with the part in it", namen(lieferung("apps", [kiste]), hand), ["A"]),
            ("models", pruefen(lieferung("models", []), leer)[1], []),
            ("OR leaves the choice", [copyleft(x) for x in ("MIT OR GPL-3.0-only", "GPL-2.0-only OR LGPL-2.1", "MIT AND MPL-2.0", "LGPL-2.1+", "Apache-2.0")],
             [False, True, True, True, False]),
        ]
        t = lieferung("apps", alles)
        (t / "paket--x-1.cdx.json").unlink()
        try:
            pruefen(t, leer)
            faelle.append(("store packages without their SBOM", "angenommen", "abgelehnt"))
        except Fehler:
            pass
    echte = tomllib.loads(VON_HAND.read_text(encoding="utf-8"))["pflicht"]
    faelle.append(("the real list: every field", [p.get("name") for p in echte if not {"name", "lizenz", "gilt", "fehlt", "wer"} <= set(p)], []))
    falsch = [f"FAIL  {n}: {got!r} statt {want!r}" for n, got, want in faelle if got != want]
    print("\n".join(falsch + [f"LIZENZPFLICHTEN-SELBSTTEST: {'FEHLER' if falsch else 'ALLES OK'} ({len(faelle) + 1} Faelle)"]))
    return 1 if falsch else 0


def main(a):
    if a == ["--selbsttest"]:
        return selbsttest()
    md = a.pop(a.index("--md") + 1) if "--md" in a[:-1] else None
    rest = [x for x in a if x not in ("--streng", "--md")]
    if len(rest) != 1 or rest[0].startswith("-"):
        sys.exit(__doc__)
    try:
        art, offen, gut = pruefen(rest[0])
    except (Fehler, OSError, ValueError, KeyError, tarfile.TarError) as e:
        print(f"LIZENZPFLICHTEN: FEHLER ({e if isinstance(e, Fehler) else type(e).__name__ + ': ' + str(e)})")
        return 2
    ausgeben(art, offen, gut, md)
    return 1 if offen and "--streng" in a else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
