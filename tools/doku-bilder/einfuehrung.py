#!/usr/bin/env python3
"""Bilder der früheren Einführung (docs/archiv/EINFUEHRUNG{,.en,.ar}.md) mit nummerierten Pfeilen erzeugen.

Je Sprache (ar, en, de) entstehen dieselben Bilder unter docs/archiv/einfuehrung/<sprache>/. Quellen sind die Bilder der
Oberflächentests, gezeichnet vom echten Code (Linux, helles Aussehen):

  ar, en  liegen im Repository: platform/ultar-desktop/tests/snapshots/<name>-<ar|en>-light.png,
          apps/ultar-settings/tests/snapshots/area-home-<ar|en>-light.png; Dateien: siehe unten
  de      wird nur gerendert (Deutsch ist ein Sprachpaket, die Tests prüfen nur ar und en). Vorgehen:
          1. platform/ultar-desktop/tests/common/shots.rs: (Lang::De, ThemeKind::Light) in VARIANTS, im
             Dateinamen "de" für Lang::De; dann
             ULTAR_SHOTS_DIR=/tmp/shots cargo test -p ultar-desktop --test screens --test helper_shots
             (die Tests scheitern an den fehlenden de-Referenzen, die Bilder sind trotzdem geschrieben)
          2. apps/ultar-settings/tests/snapshots.rs: VARIANTS = [(Lang::De, ThemeKind::Light)],
             ULTAR_UPDATE_SNAPSHOTS=1 cargo test -p ultar-settings --test snapshots every_area,
             tests/snapshots/area-home-de-light.png nach /tmp/shots kopieren, die übrigen *-de-light.png löschen
          3. apps/ultar-files/tests/screens.rs: Lang::De in die Sprachliste von window_in_four_variants_and_states,
             ULTAR_FILES_SHOTS=/tmp/shots cargo test -p ultar-files --test screens window_in
             (gilt für alle drei Sprachen: files-grid-lang(0|1|2)-light.png = ar, en, de)
          Danach alle Änderungen an den Tests zurücknehmen (git checkout).

    python3 tools/doku-bilder/einfuehrung.py --shots /tmp/shots

Ändert sich eine Oberfläche: Bilder neu erzeugen und die Tabellen unter den Bildern in allen drei Fassungen prüfen.
"""
import argparse
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs" / "archiv" / "einfuehrung"
DESK = ROOT / "platform" / "ultar-desktop" / "tests" / "snapshots"
SETTINGS = ROOT / "apps" / "ultar-settings" / "tests" / "snapshots"
FONT = ROOT / "assets" / "fonts" / "NotoSans-Bold.ttf"
FILES_INDEX = {"ar": 0, "en": 1, "de": 2}

RED = (220, 38, 38)
WHITE = (255, 255, 255)
PAD_COLOUR = (244, 245, 247)

# Name -> (Quelle, Ausschnitt, Rand (oben, unten), Breite zum Spiegeln, [(Nummer, Ziel, Marke)]).
# Koordinaten gelten für links-nach-rechts (en, de); für ar werden sie gespiegelt (x -> Breite - x), außer wo
# eine Liste je Sprache steht.
PERMISSION = {
    "en": [(1, (640, 462), (600, 540)), (2, (740, 462), (740, 540)), (3, (871, 462), (900, 540))],
    "de": [(1, (558, 462), (540, 540)), (2, (693, 462), (693, 540)), (3, (858, 462), (880, 540))],
    "ar": [(1, (755, 462), (790, 540)), (2, (666, 462), (666, 540)), (3, (557, 462), (530, 540))],
}

BILDER = {
    "01-desktop": ("desk:desktop", None, (0, 0), 1440, [
        (1, (505, 873), (430, 770)),
        (2, (590, 873), (580, 760)),
        (3, (800, 862), (800, 750)),
        (4, (34, 862), (90, 770)),
        (5, (1286, 873), (1215, 770)),
        (6, (1322, 873), (1320, 750)),
        (7, (1385, 868), (1410, 770)),
        (8, (72, 56), (180, 56)),
    ]),
    "02-startflaeche": ("desk:start", None, (0, 0), 1440, [
        (1, (1010, 157), (1120, 157)),
        (2, (424, 205), (330, 205)),
        (3, (1001, 207), (1120, 230)),
        (4, (424, 448), (330, 448)),
        (5, (438, 795), (330, 795)),
        (6, (998, 795), (1120, 795)),
    ]),
    "03-schnelleinstellungen": ("desk:quick", None, (0, 0), 1440, [
        (1, (1003, 402), (880, 402)),
        (2, (1188, 402), (1120, 300)),
        (3, (1003, 594), (880, 594)),
        (4, (1003, 654), (880, 664)),
        (5, (1156, 762), (1100, 712)),
        (6, (1365, 762), (1290, 712)),
    ]),
    "04-helfer": ("desk:helper-answered", None, (0, 0), 1440, [
        (1, (937, 182), (830, 170)),
        (2, (937, 226), (830, 226)),
        (3, (937, 274), (830, 282)),
        (4, (937, 358), (830, 358)),
        (5, (937, 424), (830, 424)),
        (6, (1365, 526), (1240, 590)),
        (7, (1322, 122), (1322, 50)),
        (8, (1216, 122), (1150, 50)),
        (9, (937, 803), (830, 803)),
    ]),
    "05-einstellungen": ("settings:area-home", None, (70, 0), 1440, [
        (1, (150, 10), (150, -35)),
        (2, (122, 98), (230, 98)),
        (3, (870, 104), (870, -35)),
        (4, (700, 384), (700, 470)),
        (5, (1325, 311), (1325, 470)),
    ]),
    "06-dateien": ("files", None, (70, 70), 832, [
        (1, (40, 12), (40, -35)),
        (2, (340, 10), (340, -35)),
        (3, (600, 8), (600, -35)),
        (4, (724, 10), (724, -35)),
        (5, (795, 10), (795, -35)),
        (6, (90, 296), (90, 490)),
        (7, (163, 258), (163, 490)),
    ]),
    "07-sperrbildschirm": ("desk:lock", None, (0, 0), 1440, [
        (1, (845, 385), (1000, 385)),
        (2, (760, 443), (1000, 443)),
        (3, (797, 496), (1000, 500)),
        (4, (925, 610), (1060, 610)),
        (5, (78, 842), (78, 770)),
        (6, (1315, 842), (1315, 770)),
    ]),
    "08-rechtefrage": ("desk:dialog-permission", (380, 250, 1060, 580), (0, 0), 1440, PERMISSION),
}


def source(spec: str, lang: str, shots: Path | None) -> Path:
    if spec == "files":
        if shots is None:
            raise SystemExit("files: --shots fehlt (Bilder aus ultar-files, siehe oben)")
        return shots / f"files-grid-lang({FILES_INDEX[lang]})-light.png"
    kind, name = spec.split(":")
    if lang == "de":
        if shots is None:
            raise SystemExit("de: --shots fehlt (deutsche Bilder werden nur gerendert, siehe oben)")
        return shots / f"{name}-de-light.png"
    return (DESK if kind == "desk" else SETTINGS) / f"{name}-{lang}-light.png"


def arrow(d: ImageDraw.ImageDraw, a, b, r):
    """Pfeil von der Marke a zum Ziel b; beginnt am Rand der Marke, endet kurz vor dem Ziel."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    n = math.hypot(dx, dy)
    if n < r + 6:
        return
    ux, uy = dx / n, dy / n
    b = (b[0] - ux * 5, b[1] - uy * 5)
    start = (a[0] + ux * r, a[1] + uy * r)
    head = 14
    base = (b[0] - ux * head, b[1] - uy * head)
    d.line([start, base], fill=RED, width=4)
    px, py = -uy, ux
    d.polygon([b, (base[0] + px * 8, base[1] + py * 8), (base[0] - px * 8, base[1] - py * 8)], fill=RED)


def badge(d, c, n, font, r):
    d.ellipse([c[0] - r - 2, c[1] - r - 2, c[0] + r + 2, c[1] + r + 2], fill=WHITE)
    d.ellipse([c[0] - r, c[1] - r, c[0] + r, c[1] + r], fill=RED)
    d.text(c, str(n), fill=WHITE, font=font, anchor="mm")


def make(name, spec, crop, pad, width, marks, lang, shots):
    if isinstance(marks, dict):
        marks = marks[lang]
    elif lang == "ar":
        marks = [(n, (width - t[0], t[1]), (width - m[0], m[1])) for n, t, m in marks]
    img = Image.open(source(spec, lang, shots)).convert("RGB")
    top, bottom = pad
    if top or bottom:
        framed = Image.new("RGB", (img.width, img.height + top + bottom), PAD_COLOUR)
        framed.paste(img, (0, top))
        img = framed
    d = ImageDraw.Draw(img)
    r = 17
    font = ImageFont.truetype(str(FONT), 20)
    shift = lambda p: (p[0], p[1] + top)  # noqa: E731
    for _, target, mark in marks:
        arrow(d, shift(mark), shift(target), r)
    for n, _, mark in marks:
        badge(d, shift(mark), n, font, r)
    if crop:
        img = img.crop(crop)
    dst = OUT / lang / f"{name}.png"
    dst.parent.mkdir(parents=True, exist_ok=True)
    img.save(dst)
    print(dst.relative_to(ROOT), img.size, dst.stat().st_size // 1024, "KiB")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shots", type=Path, help="Ordner mit den gerenderten Bildern (de, Dateien)")
    ap.add_argument("--lang", choices=["ar", "en", "de"], action="append", help="nur diese Sprache(n)")
    args = ap.parse_args()
    for lang in args.lang or ["ar", "en", "de"]:
        for name, (spec, crop, pad, width, marks) in BILDER.items():
            make(name, spec, crop, pad, width, marks, lang, args.shots)


if __name__ == "__main__":
    main()
