"""Expectations of a step: the state over the bus, the text on the screen (the system's own text
recognition through `lesen`), the brightness of an area, or an area compared with a reference
picture. Each check returns (status, detail) with status "ok", "fehler" or "übersprungen"."""

import io
from pathlib import Path

from PIL import Image, ImageChops, ImageStat

OK, FEHLER, UEBER = "ok", "fehler", "übersprungen"


def bereich_px(bereich, w, h):
    """Shares [x0, y0, x1, y1] (0..1) or pixels (any value > 1) → pixel box."""
    if all(0 <= v <= 1 for v in bereich):
        x0, y0, x1, y1 = bereich
        return (round(x0 * w), round(y0 * h), round(x1 * w), round(y1 * h))
    return tuple(int(v) for v in bereich)


def helligkeit(bild, bereich):
    """Mean brightness (0..255) of an area."""
    box = bereich_px(bereich, *bild.size)
    return ImageStat.Stat(bild.convert("L").crop(box)).mean[0]


def abweichung(a, b):
    """Mean difference of two pictures of the same size, 0..1."""
    if a.size != b.size:
        return 1.0
    d = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
    return sum(ImageStat.Stat(d).mean) / (3 * 255)


def _norm(t):
    return " ".join(t.split()).casefold()


def text_gefunden(zeilen, gesucht, box=None):
    """Whether one recognised line contains `gesucht` (spaces and case ignored), with its centre
    in `box` (pixels) when given."""
    g = _norm(gesucht)
    for x, y, w, h, _, t in zeilen:
        mitte = (x + w / 2, y + h / 2)
        drin = box is None or (box[0] <= mitte[0] <= box[2] and box[1] <= mitte[1] <= box[3])
        if drin and g in _norm(t):
            return True
    return False


class Pruefer:
    """Checks the expectations of one step against the device and the step's photo."""

    def __init__(self, geraet, referenzen, aufnehmen=False):
        self.geraet = geraet
        self.referenzen = Path(referenzen)
        self.aufnehmen = aufnehmen

    def pruefe(self, e, foto):
        """One expectation; `foto` is (PIL image) or None."""
        if "zustand" in e:
            return self._zustand(e)
        if "dienst" in e:
            ist = self.geraet.dienst(e["dienst"])
            return (OK if ist == e["ist"] else FEHLER), f"Dienst {e['dienst']} = {ist}"
        if foto is None:
            return FEHLER, "kein Foto"
        if "hell" in e:
            return self._hell(e, foto)
        if "gleich" in e:
            return self._gleich(e, foto)
        if "bild" in e:
            return self._bild(e, foto)
        return self._text(e, foto)

    def _zustand(self, e):
        ist = self.geraet.zustand(e["zustand"])
        if "ist" in e:
            ok = ist == str(e["ist"]).lower() or ist == str(e["ist"])
            return (OK if ok else FEHLER), f"{e['zustand']} = {ist} (erwartet {e['ist']})"
        ok = ist != str(e["nicht"])
        return (OK if ok else FEHLER), f"{e['zustand']} = {ist} (nicht {e['nicht']})"

    def _hell(self, e, foto):
        v = helligkeit(foto, e["hell"])
        lo, hi = e.get("min", 0), e.get("max", 255)
        return (OK if lo <= v <= hi else FEHLER), f"Helligkeit {v:.0f} (soll {lo}–{hi})"

    def _gleich(self, e, foto):
        """Two areas equally bright (same theme in shell and app, finding B3)."""
        a, b = (helligkeit(foto, r) for r in e["gleich"])
        tol = e.get("toleranz", 40)
        return (OK if abs(a - b) <= tol else FEHLER), f"Helligkeit {a:.0f} gegen {b:.0f} (Toleranz {tol})"

    def _bild(self, e, foto):
        ref = self.referenzen / e["bild"]
        teil = foto.crop(bereich_px(e["bereich"], *foto.size))
        if self.aufnehmen:
            ref.parent.mkdir(parents=True, exist_ok=True)
            teil.save(ref)
            return UEBER, f"Referenz {e['bild']} aufgenommen"
        if not ref.exists():
            return UEBER, f"Referenz {e['bild']} fehlt (--referenzen-aufnehmen)"
        d = abweichung(teil, Image.open(ref))
        tol = e.get("toleranz", 0.02)
        return (OK if d <= tol else FEHLER), f"Abweichung {d:.3f} (Toleranz {tol})"

    def _text(self, e, foto):
        if "lesen" not in self.geraet.faehigkeiten():
            return UEBER, f"„{e['text']}“: keine Texterkennung im Abbild (lesen)"
        zeilen = self.geraet.lesen()
        box = bereich_px(e["bereich"], *foto.size) if "bereich" in e else None
        da = text_gefunden(zeilen, e["text"], box)
        soll = not e.get("fehlt", False)
        wort = "gefunden" if da else "nicht gefunden"
        return (OK if da == soll else FEHLER), f"„{e['text']}“ {wort}"


def als_bild(png):
    """PNG bytes → PIL image."""
    return Image.open(io.BytesIO(png)).convert("RGB")
