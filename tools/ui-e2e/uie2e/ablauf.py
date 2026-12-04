"""Runs scenarios on the device: steps, photos, expectations, and always the clean-up."""

import time
from dataclasses import dataclass, field
from pathlib import Path

from .geraet import GeraetFehler
from .pruefen import FEHLER, OK, UEBER, Pruefer, als_bild
from .szenario import einsetzen, plan, platzhalter


@dataclass
class Ergebnis:
    """The outcome of one scenario."""

    szenario: dict
    status: str = "nicht gelaufen"
    grund: str = ""
    zeilen: list = field(default_factory=list)  # (step, action, status, detail, picture)

    def zeile(self, nr, aktion, status, detail="", bild=""):
        self.zeilen.append((nr, aktion, status, detail, bild))


def aktion_zeile(s):
    """The developer-access command of a step (`None`: no command, only wait/photo/check)."""
    zahl = lambda v: " ".join(f"{x:g}" if isinstance(x, float) else str(x) for x in v)
    if "tippen" in s:
        return f"tippen {zahl(s['tippen'])}"
    if "wischen" in s:
        return f"wischen {zahl(s['wischen'])}"
    if "rollen" in s:
        return f"rollen {zahl(s['rollen'])}"
    if "text" in s:
        return 'text "' + s["text"] + '"'
    if "taste" in s:
        return f"taste {s['taste']}"
    if "oeffne" in s:
        return f"oeffne {s['oeffne']}"
    return s.get("befehl")


class Ablauf:
    """One run into one output folder."""

    def __init__(self, geraet, aus, referenzen, erlaubt=(), aufnehmen=False, pause=1.0, werte=None):
        self.geraet = geraet
        self.werte = dict(werte or {})
        self.aus = Path(aus)
        self.erlaubt = set(erlaubt)
        self.pause = pause
        self.pruefer = Pruefer(geraet, referenzen, aufnehmen)

    def ausfuehrbar(self, sz):
        """Why a scenario cannot run here ('' = it can)."""
        if sz.get("nur_anlegen"):
            return "nur angelegt: " + sz["grund"]
        gefahr = set(sz.get("gefahr", [])) - self.erlaubt
        if gefahr:
            return "Gefahr nicht freigegeben: " + ", ".join(sorted(gefahr)) + " (--erlaube)"
        offen = sorted(platzhalter(sz) - set(self.werte))
        if offen:
            return "Werte fehlen: " + ", ".join(offen) + " (--wert NAME=WERT)"
        f = self.geraet.faehigkeiten()
        alles = sz.get("schritt", []) + sz.get("aufraeumen", [])
        for s in sz.get("sicherstellen", []):
            alles = alles + s["sonst"] + [{"erwarte": [{"zustand": s["zustand"], "ist": s["ist"]}]}]
        _, fehlt = plan(alles, f)
        return ("braucht neues Abbild: " + ", ".join(sorted(fehlt))) if fehlt else ""

    def lauf(self, sz):
        """Runs one scenario; the clean-up runs even after a failed step."""
        e = Ergebnis(sz)
        e.grund = self.ausfuehrbar(sz)
        if e.grund:
            return e
        sz = einsetzen(sz, self.werte)
        f = self.geraet.faehigkeiten()
        schritte, _ = plan(sz.get("schritt", []), f)
        e.status = "grün"
        try:
            for nr, s in enumerate(schritte, 1):
                if not self._schritt(e, sz["id"], nr, s):
                    e.status = "rot"
                    break
        finally:
            self._aufraeumen(e, sz, f)
        if e.status == "grün" and any(z[2] == UEBER for z in e.zeilen):
            e.status = "grün (Teile übersprungen)"
        return e

    def _schritt(self, e, sid, nr, s):
        """One step; False when it failed (the scenario stops)."""
        mal = int(s.get("mal", 1))
        zeile = aktion_zeile(s)
        try:
            for _ in range(mal):
                if zeile:
                    self.geraet.befehl(zeile)
                time.sleep(s.get("warte", self.pause if zeile else 0))
            if zeile:
                notiz = s.get("notiz", "")
                e.zeile(nr, zeile + (f" ×{mal}" if mal > 1 else ""), OK, notiz)
            foto = self._foto(e, sid, nr, s)
            gut = True
            for x in s.get("erwarte", []):
                status, detail = self.pruefer.pruefe(x, foto)
                e.zeile(nr, "erwarte " + _kurz(x), status, detail)
                gut = gut and status != FEHLER
            return gut
        except GeraetFehler as err:
            e.zeile(nr, zeile or "prüfen", FEHLER, str(err))
            return False

    def _foto(self, e, sid, nr, s):
        name = s.get("foto")
        if not name and not any(k in x for x in s.get("erwarte", []) for k in ("hell", "gleich", "bild", "text")):
            return None
        png, _, _ = self.geraet.foto()
        datei = f"{sid}-{nr:02d}-{name or 'pruefung'}"
        self.aus.mkdir(parents=True, exist_ok=True)
        (self.aus / f"{datei}.png").write_bytes(png)
        bild = als_bild(png)
        klein = bild.resize((900, round(bild.height * 900 / bild.width)))
        klein.save(self.aus / f"{datei}_k.jpg", quality=70)
        e.zeile(nr, f"foto {name or ''}".strip(), OK, "", f"{datei}_k.jpg")
        return bild

    def _aufraeumen(self, e, sz, f):
        schritte, _ = plan(sz.get("aufraeumen", []), f)
        for nr, s in enumerate(schritte, 1):
            self._schritt(e, sz["id"], 900 + nr, s)
        for s in sz.get("sicherstellen", []):
            self._sicherstellen(e, sz["id"], s, f)

    def _sicherstellen(self, e, sid, s, f):
        """Brings one setting back: its `sonst` steps until the state is right (`versuche`
        rounds, default 3: a switch that cycles, like dark/light/auto, may need more)."""
        soll = str(s["ist"])
        try:
            ist = self.geraet.zustand(s["zustand"])
            for runde in range(int(s.get("versuche", 3))):
                if ist == soll:
                    break
                sonst, _ = plan(s["sonst"], f)
                for nr, x in enumerate(sonst, 1):
                    self._schritt(e, sid, 950 + 10 * runde + nr, x)
                ist = self.geraet.zustand(s["zustand"])
            ok = ist == soll
            e.zeile(990, f"zurückgestellt {s['zustand']}", OK if ok else FEHLER, f"= {ist}")
        except GeraetFehler as err:
            ok = False
            e.zeile(990, f"zurückgestellt {s['zustand']}", FEHLER, str(err))
        if not ok:
            e.status = "rot"


def _kurz(x):
    return ", ".join(f"{k}={v}" for k, v in x.items() if k != "notiz")
