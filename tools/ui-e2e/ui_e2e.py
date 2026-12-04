#!/usr/bin/env python3
"""ui-e2e – Stufe 4 der Prüfregelung: Szenarien am echten Gerät (README.md).

  ui_e2e.py liste                          welche Szenarien dieses Abbild ausführen kann
  ui_e2e.py pruefe                         alle Szenario-Dateien prüfen (ohne Gerät)
  ui_e2e.py lauf S07 S08 [--aus ORDNER]    Szenarien ausführen, Bericht + Bilder schreiben
  ui_e2e.py lauf --alle                    alle ausführbaren (Gefahren nur mit --erlaube)
"""

import argparse
import sys
from datetime import datetime
from pathlib import Path

HIER = Path(__file__).resolve().parent
sys.path.insert(0, str(HIER))

from uie2e.ablauf import Ablauf  # noqa: E402
from uie2e.bericht import bericht  # noqa: E402
from uie2e.geraet import Geraet  # noqa: E402
from uie2e.szenario import SzenarioFehler, alle  # noqa: E402


def argumente(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("was", choices=["liste", "pruefe", "lauf"])
    ap.add_argument("ids", nargs="*", help="Szenarien (S07 …)")
    ap.add_argument("--alle", action="store_true")
    ap.add_argument("--ziel", default="root@192.168.100.70")
    ap.add_argument("--port", type=int, default=2222)
    ap.add_argument("--schluessel", default="/root/s3ssh/vmkey")
    ap.add_argument("--sprung", help="Sprungrechner für ssh -J (z. B. root@192.168.100.8)")
    ap.add_argument("--szenarien", default=str(HIER / "szenarien"))
    ap.add_argument("--referenzen", default=str(HIER / "referenzen"))
    ap.add_argument("--referenzen-aufnehmen", action="store_true",
                    help="Bildausschnitte als neue Referenzen speichern (nur nach Freigabe)")
    ap.add_argument("--aus", help="Ausgabeordner (Standard: ./ausgabe/<Zeit>)")
    ap.add_argument("--erlaube", action="append", default=[],
                    help="Gefahr freigeben: wlan, neustart, sperre, sprache, abbild, konto, anzeige, ton")
    ap.add_argument("--wert", action="append", default=[], metavar="NAME=WERT",
                    help="Wert für ${NAME} in Szenarien (z. B. WLAN_NAME=Büro)")
    ap.add_argument("--pause", type=float, default=1.0, help="Pause nach jedem Befehl (s)")
    return ap.parse_args(argv)


def main(argv=None):
    a = argumente(argv)
    try:
        szenarien = alle(a.szenarien)
    except SzenarioFehler as e:
        print(f"Szenario fehlerhaft: {e}")
        return 2
    if a.was == "pruefe":
        print(f"{len(szenarien)} Szenarien in Ordnung")
        return 0
    if a.ids:
        szenarien = [s for s in szenarien if s["id"] in a.ids]
    elif not a.alle and a.was == "lauf":
        print("Szenarien angeben oder --alle")
        return 2
    g = Geraet(a.ziel, a.port, a.schluessel, a.sprung)
    aus = Path(a.aus or Path.cwd() / "ausgabe" / datetime.now().strftime("%Y%m%d-%H%M%S"))
    werte = dict(w.split("=", 1) for w in a.wert if "=" in w)
    ablauf = Ablauf(g, aus, a.referenzen, a.erlaube, a.referenzen_aufnehmen, a.pause, werte)
    if a.was == "liste":
        for s in szenarien:
            grund = ablauf.ausfuehrbar(s)
            print(f"{s['id']}  {'heute' if not grund else '–    '}  {s['titel']}  {grund}")
        return 0
    ergebnisse = []
    for s in szenarien:
        e = ablauf.lauf(s)
        print(f"{s['id']}: {e.status} {e.grund}".rstrip())
        ergebnisse.append(e)
    aus.mkdir(parents=True, exist_ok=True)
    (aus / "bericht.md").write_text(bericht(ergebnisse, a.ziel, g.faehigkeiten()), encoding="utf-8")
    print(f"Bericht: {aus / 'bericht.md'}")
    return 1 if any(e.status == "rot" for e in ergebnisse) else 0


if __name__ == "__main__":
    sys.exit(main())
