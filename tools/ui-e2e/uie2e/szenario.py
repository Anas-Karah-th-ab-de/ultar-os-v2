"""Scenarios as TOML files (format: README.md): loading, checking, and what each step needs."""

import re
import tomllib
from pathlib import Path

# Fields of a step: at most one action; `foto` (photo after the action) and `warte` (pause)
# go with any of them or stand alone.
AKTIONEN = ("tippen", "wischen", "rollen", "text", "taste", "oeffne", "befehl", "foto", "warte")
# Dangers a scenario may carry; it runs only when the call allows each of them.
GEFAHREN = {"wlan", "neustart", "sperre", "sprache", "abbild", "konto", "anzeige", "ton"}
ERWARTUNGEN = ("zustand", "dienst", "hell", "gleich", "bild", "text")


class SzenarioFehler(Exception):
    """A scenario file that does not follow the format."""


def _zahlen(wert, n, was):
    if not isinstance(wert, list) or len(wert) not in n:
        raise SzenarioFehler(f"{was}: Liste mit {n} Zahlen erwartet")
    if not all(isinstance(x, (int, float)) for x in wert):
        raise SzenarioFehler(f"{was}: nur Zahlen")


def pruefe_schritt(s, ort):
    """Raises SzenarioFehler for a malformed step."""
    aktionen = [a for a in AKTIONEN if a in s and a not in ("warte", "foto")]
    if len(aktionen) > 1:
        raise SzenarioFehler(f"{ort}: mehrere Aktionen {aktionen}")
    if not aktionen and not {"warte", "foto", "erwarte"} & set(s):
        raise SzenarioFehler(f"{ort}: keine Aktion")
    unbekannt = set(s) - set(AKTIONEN) - {"erwarte", "oder", "mal", "notiz"}
    if unbekannt:
        raise SzenarioFehler(f"{ort}: unbekannte Felder {sorted(unbekannt)}")
    for k, n in (("tippen", (2,)), ("wischen", (4, 5)), ("rollen", (3, 4))):
        if k in s:
            _zahlen(s[k], n, f"{ort}.{k}")
    for i, e in enumerate(s.get("erwarte", [])):
        art = [k for k in ERWARTUNGEN if k in e]
        if len(art) != 1:
            raise SzenarioFehler(f"{ort}.erwarte[{i}]: genau eine von {ERWARTUNGEN}")
        if art[0] == "gleich":
            if not isinstance(e["gleich"], list) or len(e["gleich"]) != 2:
                raise SzenarioFehler(f"{ort}.erwarte[{i}].gleich: zwei Bereiche")
            for r in e["gleich"]:
                _zahlen(r, (4,), f"{ort}.erwarte[{i}].gleich")
        elif art[0] in ("hell", "bild") or "bereich" in e:
            _zahlen(e.get("bereich", e.get("hell")), (4,), f"{ort}.erwarte[{i}].bereich")
    for i, o in enumerate(s.get("oder", [])):
        pruefe_schritt(o, f"{ort}.oder[{i}]")


def braucht(s):
    """The device abilities one step needs (without its `oder` alternative)."""
    f = set()
    if "tippen" in s:
        f.add("tippen")
    if "wischen" in s:
        f.add("wischen")
    if "rollen" in s:
        f.add("rollen")
    if "oeffne" in s:
        f.add("oeffne")
    if "taste" in s:
        f.add("taste_kombi" if ("+" in s["taste"] or s["taste"] == "super") else "taste")
    if "text" in s:
        f.add("text" if s["text"].isascii() else "text_unicode")
    if "foto" in s:
        f.add("bildschirm")
    for e in s.get("erwarte", []):
        if "zustand" in e:
            f.add("zustand|zustand_ersatz")
        if "dienst" in e:
            f.add("dienst")
        if any(k in e for k in ("hell", "gleich", "bild", "text")):
            f.add("bildschirm")
    return f


def geht(bedarf, faehig):
    """Whether every need (`a|b`: one of them) is met."""
    return all(any(x in faehig for x in b.split("|")) for b in bedarf)


def plan(schritte, faehig):
    """The steps as they will run on this device: a step whose action cannot run is replaced
    by its `oder` steps. Returns (steps, missing needs); missing non-empty: not runnable."""
    out, fehlt = [], set()
    for s in schritte:
        b = braucht(s)
        if geht(b, faehig):
            out.append(s)
            continue
        oder = s.get("oder")
        nur_aktion = {k: v for k, v in s.items() if k not in ("erwarte", "oder")}
        if oder is not None and all(geht(braucht(o), faehig) for o in oder) and geht(
            braucht({"erwarte": s.get("erwarte", [])}), faehig
        ):
            out.extend(oder)
            if s.get("erwarte"):
                out.append({"erwarte": s["erwarte"], "warte": nur_aktion.get("warte", 0)})
            continue
        fehlt |= {x for x in b if not geht({x}, faehig)}
    return out, fehlt


def lade(pfad):
    """Loads and checks one scenario file."""
    pfad = Path(pfad)
    with open(pfad, "rb") as f:
        d = tomllib.load(f)
    for k in ("id", "titel", "gegeben", "wenn", "dann"):
        if not isinstance(d.get(k), str):
            raise SzenarioFehler(f"{pfad.name}: Feld {k} fehlt")
    if d["id"] != pfad.stem:
        raise SzenarioFehler(f"{pfad.name}: id {d['id']} passt nicht zum Dateinamen")
    falsch = set(d.get("gefahr", [])) - GEFAHREN
    if falsch:
        raise SzenarioFehler(f"{pfad.name}: unbekannte Gefahr {sorted(falsch)}")
    if not d.get("nur_anlegen") and not d.get("schritt"):
        raise SzenarioFehler(f"{pfad.name}: keine Schritte (oder nur_anlegen = true mit grund)")
    if d.get("nur_anlegen") and not d.get("grund"):
        raise SzenarioFehler(f"{pfad.name}: nur_anlegen braucht einen grund")
    for teil in ("schritt", "aufraeumen"):
        for i, s in enumerate(d.get(teil, [])):
            pruefe_schritt(s, f"{pfad.name}:{teil}[{i}]")
    for i, s in enumerate(d.get("sicherstellen", [])):
        if "zustand" not in s or "ist" not in s or not s.get("sonst"):
            raise SzenarioFehler(f"{pfad.name}: sicherstellen[{i}] braucht zustand, ist, sonst")
        for j, o in enumerate(s["sonst"]):
            pruefe_schritt(o, f"{pfad.name}:sicherstellen[{i}].sonst[{j}]")
    d["_pfad"] = str(pfad)
    return d


def alle(ordner):
    """All scenarios of a folder, sorted by id."""
    return [lade(p) for p in sorted(Path(ordner).glob("S*.toml"))]


def platzhalter(wert):
    """Names of `${NAME}` placeholders in all texts of a scenario part."""
    if isinstance(wert, str):
        return set(re.findall(r"\$\{([A-Z0-9_]+)\}", wert))
    if isinstance(wert, list):
        return set().union(*(platzhalter(x) for x in wert)) if wert else set()
    if isinstance(wert, dict):
        return set().union(*(platzhalter(x) for x in wert.values())) if wert else set()
    return set()


def einsetzen(wert, werte):
    """`${NAME}` replaced by `werte[NAME]` in all texts (lists and tables included)."""
    if isinstance(wert, str):
        return re.sub(r"\$\{([A-Z0-9_]+)\}", lambda m: werte.get(m.group(1), m.group(0)), wert)
    if isinstance(wert, list):
        return [einsetzen(x, werte) for x in wert]
    if isinstance(wert, dict):
        return {k: einsetzen(v, werte) for k, v in wert.items()}
    return wert
