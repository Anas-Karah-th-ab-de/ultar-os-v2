"""Tests of ui-e2e without a device: `python3 -m unittest discover -s tools/ui-e2e/tests`."""

import io
import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image

HIER = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HIER))

from uie2e import szenario  # noqa: E402
from uie2e.ablauf import Ablauf, aktion_zeile  # noqa: E402
from uie2e.geraet import BASIS, NEU, GeraetFehler, wert_aus, zeilen_aus  # noqa: E402
from uie2e.pruefen import FEHLER, OK, UEBER, Pruefer, helligkeit, text_gefunden  # noqa: E402


def png(farbe, groesse=(192, 108)):
    b = io.BytesIO()
    Image.new("RGB", groesse, farbe).save(b, "PNG")
    return b.getvalue()


class FakeGeraet:
    """A device that keeps the theme and paints the screen dark or light."""

    def __init__(self, faehig):
        self.faehig = set(faehig)
        self.befehle = []
        self.theme = "dark"

    def faehigkeiten(self):
        return self.faehig

    def befehl(self, zeile):
        self.befehle.append(zeile)
        if zeile == "tippen 0.5 0.5":
            self.theme = "light" if self.theme == "dark" else "dark"
        if zeile.startswith("kaputt"):
            raise GeraetFehler("fehler: kaputt")
        return ""

    def foto(self):
        farbe = (20, 20, 20) if self.theme == "dark" else (240, 240, 240)
        return png(farbe), 192, 108

    def zustand(self, key):
        return self.theme if key == "appearance.theme" else ""

    def lesen(self):
        return [(10, 10, 100, 20, 90, "المظهر"), (100, 50, 40, 20, 80, "Ultar")]


SZ = {
    "id": "T01", "titel": "t", "gegeben": "g", "wenn": "w", "dann": "d",
    "schritt": [
        {"tippen": [0.5, 0.5], "warte": 0, "foto": "hell",
         "erwarte": [{"zustand": "appearance.theme", "ist": "light"},
                     {"hell": [0, 0, 1, 1], "min": 200}]},
    ],
    "aufraeumen": [{"taste": "zurueck", "warte": 0}],
    "sicherstellen": [{"zustand": "appearance.theme", "ist": "dark",
                       "sonst": [{"tippen": [0.5, 0.5], "warte": 0}]}],
}


class Szenarien(unittest.TestCase):
    def test_alle_dateien_sind_gueltig(self):
        alle = szenario.alle(HIER / "szenarien")
        ids = [s["id"] for s in alle]
        soll = [f"S{n:02d}" for n in list(range(1, 17)) + list(range(21, 26)) + list(range(31, 35))]
        self.assertEqual(ids, soll)

    def test_fehlerhafte_datei(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "S99.toml"
            p.write_text('id = "S99"\ntitel = "x"\ngegeben = "g"\nwenn = "w"\ndann = "d"\n'
                         '[[schritt]]\ntippen = [0.5]\n', encoding="utf-8")
            with self.assertRaises(szenario.SzenarioFehler):
                szenario.lade(p)

    def test_plan_nimmt_den_alten_weg(self):
        s = [{"oeffne": "appearance", "oder": [{"tippen": [0.1, 0.2]}]},
             {"taste": "super+hoch", "oder": []}]
        alt, fehlt = szenario.plan(s, BASIS | {"zustand_ersatz"})
        self.assertEqual(alt, [{"tippen": [0.1, 0.2]}])
        self.assertEqual(fehlt, set())
        neu, _ = szenario.plan(s, BASIS | NEU)
        self.assertEqual(neu, s)
        _, fehlt = szenario.plan([{"rollen": [0.5, 0.5, 3]}], BASIS)
        self.assertEqual(fehlt, {"rollen"})

    def test_bedarf(self):
        self.assertIn("text_unicode", szenario.braucht({"text": "مرحبا"}))
        self.assertIn("taste_kombi", szenario.braucht({"taste": "alt+links"}))
        self.assertIn("taste", szenario.braucht({"taste": "enter"}))

    def test_platzhalter(self):
        self.assertEqual(szenario.platzhalter({"a": ["${WLAN_NAME}", {"b": "x"}]}), {"WLAN_NAME"})
        self.assertEqual(szenario.einsetzen({"t": "${A}-${B}"}, {"A": "1"}), {"t": "1-${B}"})


class Ablaeufe(unittest.TestCase):
    def test_schritt_erwartung_und_zurueckstellen(self):
        g = FakeGeraet(BASIS | {"zustand_ersatz"})
        with tempfile.TemporaryDirectory() as d:
            e = Ablauf(g, d, d, pause=0).lauf(SZ)
            self.assertEqual(e.status, "grün", e.zeilen)
            self.assertTrue((Path(d) / "T01-01-hell_k.jpg").exists())
        self.assertEqual(g.befehle, ["tippen 0.5 0.5", "taste zurueck", "tippen 0.5 0.5"])
        self.assertEqual(g.theme, "dark", "always set back")

    def test_fehler_stoppt_aber_raeumt_auf(self):
        g = FakeGeraet(BASIS | {"zustand_ersatz"})
        sz = dict(SZ, schritt=[{"befehl": "kaputt", "warte": 0}, {"tippen": [0.5, 0.5]}])
        with tempfile.TemporaryDirectory() as d:
            e = Ablauf(g, d, d, pause=0).lauf(sz)
        self.assertEqual(e.status, "rot")
        self.assertEqual(g.befehle, ["kaputt", "taste zurueck"])

    def test_gefahr_und_fehlende_werte(self):
        g = FakeGeraet(BASIS | NEU)
        a = Ablauf(g, ".", ".", pause=0)
        self.assertIn("wlan", a.ausfuehrbar(dict(SZ, gefahr=["wlan"])))
        self.assertIn("WLAN_NAME", a.ausfuehrbar(dict(SZ, schritt=[{"text": "${WLAN_NAME}"}])))
        self.assertEqual(Ablauf(g, ".", ".", erlaubt=["wlan"]).ausfuehrbar(dict(SZ, gefahr=["wlan"])), "")

    def test_befehlszeilen(self):
        self.assertEqual(aktion_zeile({"tippen": [0.4856, 0.961]}), "tippen 0.4856 0.961")
        self.assertEqual(aktion_zeile({"rollen": [0.5, 0.5, -3]}), "rollen 0.5 0.5 -3")
        self.assertEqual(aktion_zeile({"text": "مرحبا"}), 'text "مرحبا"')
        self.assertIsNone(aktion_zeile({"warte": 1}))


class Zurueckstellen(unittest.TestCase):
    def test_umschalter_mit_drei_stellungen_braucht_mehr_runden(self):
        """dark → light → auto cycle: from auto one round of the tile gives light, not dark."""
        g = FakeGeraet(BASIS | {"zustand_ersatz"})
        reihe = {"auto": "light", "light": "dark", "dark": "light"}
        g.befehl = lambda z: (g.befehle.append(z), setattr(g, "theme", reihe[g.theme]))[0]
        g.theme = "auto"
        sz = dict(SZ, schritt=[], aufraeumen=[])
        with tempfile.TemporaryDirectory() as d:
            e = Ablauf(g, d, d, pause=0).lauf(sz)
        self.assertEqual(g.theme, "dark")
        self.assertEqual(len(g.befehle), 2, "two rounds")
        self.assertEqual(e.zeilen[-1][2], OK)


class Pruefungen(unittest.TestCase):
    def test_text_hell_gleich_und_referenz(self):
        g = FakeGeraet(BASIS | NEU)
        bild = Image.new("RGB", (100, 100), (250, 250, 250))
        bild.paste((10, 10, 10), (0, 0, 100, 10))
        with tempfile.TemporaryDirectory() as d:
            p = Pruefer(g, d)
            self.assertEqual(p.pruefe({"text": "المظهر", "bereich": [0, 0, 200, 40]}, bild)[0], OK)
            self.assertEqual(p.pruefe({"text": "Ultar", "bereich": [0, 0, 50, 40]}, bild)[0], FEHLER)
            self.assertEqual(p.pruefe({"text": "Quatsch", "fehlt": True}, bild)[0], OK)
            self.assertEqual(p.pruefe({"gleich": [[0, 0, 1, 0.1], [0, 0.5, 1, 1]]}, bild)[0], FEHLER)
            ref = {"bild": "r.png", "bereich": [0, 0, 1, 0.1]}
            self.assertEqual(p.pruefe(ref, bild)[0], UEBER)
            Pruefer(g, d, aufnehmen=True).pruefe(ref, bild)
            self.assertEqual(p.pruefe(ref, bild)[0], OK)
        self.assertLess(helligkeit(bild, [0, 0, 1, 0.1]), 20)

    def test_ohne_texterkennung_uebersprungen(self):
        p = Pruefer(FakeGeraet(BASIS), ".")
        self.assertEqual(p.pruefe({"text": "x"}, Image.new("RGB", (4, 4)))[0], UEBER)

    def test_antworten_lesen(self):
        self.assertEqual(wert_aus("appearance.theme = dark\n", "appearance.theme"), "dark")
        with self.assertRaises(GeraetFehler):
            wert_aus("لم يُحدَّد", "x")
        self.assertEqual(zeilen_aus("10 20 30 40 91 نص عربي\nmüll\n"), [(10, 20, 30, 40, 91, "نص عربي")])
        self.assertTrue(text_gefunden([(0, 0, 10, 10, 90, "Hallo  Welt")], "hallo welt"))


if __name__ == "__main__":
    unittest.main()
