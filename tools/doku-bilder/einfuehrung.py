#!/usr/bin/env python3
"""Bilder der Einführung (docs/EINFUEHRUNG.md) mit nummerierten Pfeilen erzeugen.

Quelle sind Bilder, die schon im Repository liegen: die Vergleichsbilder der Oberflächentests
(platform/ultar-desktop/tests/snapshots, gerendert vom echten Code der Hülle) und die Bilder aus dem
QEMU-Lauf der CI (tools/release/site/img/shots/qemu-*, das laufende System). Ändert sich eine Quelle,
dieses Skript erneut laufen lassen und die Legende in docs/EINFUEHRUNG.md prüfen:

    python3 tools/doku-bilder/einfuehrung.py
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs" / "einfuehrung"
SNAP = ROOT / "platform" / "ultar-desktop" / "tests" / "snapshots"
SHOTS = ROOT / "tools" / "release" / "site" / "img" / "shots"
FONT = ROOT / "assets" / "fonts" / "NotoSans-Bold.ttf"

RED = (220, 38, 38)
WHITE = (255, 255, 255)

# Name -> (Quelle, Ausschnitt oder None, [(Nummer, Ziel (x, y), Marke (x, y))])
BILDER = {
    "01-desktop": (SNAP / "desktop-en-light.png", None, [
        (1, (505, 873), (430, 770)),
        (2, (590, 873), (580, 760)),
        (3, (800, 862), (800, 750)),
        (4, (34, 862), (90, 770)),
        (5, (1286, 873), (1215, 770)),
        (6, (1322, 873), (1320, 750)),
        (7, (1385, 868), (1410, 770)),
        (8, (72, 56), (180, 56)),
    ]),
    "02-startflaeche": (SNAP / "start-en-light.png", None, [
        (1, (1010, 157), (1120, 157)),
        (2, (424, 205), (330, 205)),
        (3, (1001, 207), (1120, 230)),
        (4, (424, 448), (330, 448)),
        (5, (438, 795), (330, 795)),
        (6, (998, 795), (1120, 795)),
    ]),
    "03-schnelleinstellungen": (SNAP / "quick-en-light.png", None, [
        (1, (1003, 402), (880, 402)),
        (2, (1188, 402), (1120, 300)),
        (3, (1003, 594), (880, 594)),
        (4, (1003, 654), (880, 664)),
        (5, (1156, 762), (1100, 712)),
        (6, (1365, 762), (1290, 712)),
    ]),
    "04-helfer": (SNAP / "helper-answered-en-light.png", None, [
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
    "05-einstellungen-ar": (SHOTS / "qemu-settings-ar.webp", None, [
        (1, (1012, 208), (1120, 208)),
        (2, (1000, 278), (1120, 290)),
        (3, (288, 326), (150, 326)),
        (4, (270, 160), (150, 160)),
        (5, (843, 772), (930, 680)),
        (6, (80, 770), (80, 680)),
        (7, (212, 768), (230, 680)),
    ]),
    "06-dateien-ar": (SHOTS / "qemu-files-ar.webp", None, [
        (1, (1186, 175), (960, 230)),
        (2, (900, 63), (900, 150)),
        (3, (190, 82), (190, 160)),
        (4, (68, 63), (68, 160)),
        (5, (1130, 282), (960, 320)),
    ]),
    "07-sperrbildschirm-ar": (SHOTS / "qemu-lock-ar.webp", None, [
        (1, (760, 410), (900, 410)),
        (2, (690, 488), (900, 488)),
        (3, (700, 545), (900, 570)),
        (4, (1207, 742), (1207, 660)),
        (5, (117, 742), (117, 660)),
    ]),
    "08-rechtefrage": (SNAP / "dialog-permission-en-light.png", (380, 250, 1060, 580), [
        (1, (640, 460), (600, 540)),
        (2, (740, 460), (740, 540)),
        (3, (871, 460), (900, 540)),
    ]),
}


def arrow(d: ImageDraw.ImageDraw, a, b, r):
    """Pfeil von der Marke a zum Ziel b; beginnt am Rand der Marke."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    n = math.hypot(dx, dy)
    if n < r + 6:
        return
    ux, uy = dx / n, dy / n
    b = (b[0] - ux * 5, b[1] - uy * 5)  # kurz vor dem Ziel enden, damit es sichtbar bleibt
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


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, (src, crop, marks) in BILDER.items():
        img = Image.open(src).convert("RGB")
        d = ImageDraw.Draw(img)
        r = 17
        font = ImageFont.truetype(str(FONT), 20)
        for _, target, mark in marks:
            arrow(d, mark, target, r)
        for n, _, mark in marks:
            badge(d, mark, n, font, r)
        if crop:
            img = img.crop(crop)
        dst = OUT / f"{name}.png"
        img.save(dst)
        print(dst.relative_to(ROOT), img.size, dst.stat().st_size // 1024, "KiB")


if __name__ == "__main__":
    main()
