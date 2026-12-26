#!/usr/bin/env python3
"""Proben für geraet-dateien.sh und den Ablauf „dateien“ (OFFEN-PLAN 5.2b, 9.8a): zwei RAR-Archive mit großem Wörterbuch
(256 MiB, das größte, das „Dateien“ nimmt; 512 MiB, zu groß) und ein Lieferschein, einmal wie mit der Kamera aufgenommen
und einmal als eingescannte PDF ohne Text. Alles selbst gemacht: das „Foto“ ist nachgestellt (schräg, ungleich hell,
unscharf, verrauscht), kein echtes.

    python3 geraet-dateien-proben.py <Ordner>      braucht Pillow; danach liegen dort gross.rar, mega.rar, foto.jpg, scan.pdf
"""
import pathlib
import random
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

HIER = pathlib.Path(__file__).resolve().parent
SCHRIFT = HIER.parents[1] / "assets/fonts/NotoSans-Medium.ttf"
ZEILEN = ["Lieferschein Nr. 20815", "Birnenhof, 01067 Dresden", "250 Schrauben M4", "Summe: 12,40 Euro",
          "Bitte bis Freitag zahlen"]


def blatt(breit, hoch, gross):
    feld = Image.new("L", (breit, hoch), 246)
    stift, art = ImageDraw.Draw(feld), ImageFont.truetype(str(SCHRIFT), gross)
    for i, zeile in enumerate(ZEILEN):
        stift.text((breit // 12, hoch // 9 + i * hoch // 6), zeile, fill=28, font=art)
    return feld


def aufloesen(von, nach):
    """Die acht Zahlen der Abbildung, die jede Ecke `nach` auf ihre Ecke `von` legt (Gauß)."""
    reihen = []
    for (x, y), (u, v) in zip(nach, von):
        reihen += [[x, y, 1, 0, 0, 0, -u * x, -u * y, u], [0, 0, 0, x, y, 1, -v * x, -v * y, v]]
    for i in range(8):
        k = max(range(i, 8), key=lambda r: abs(reihen[r][i]))
        reihen[i], reihen[k] = reihen[k], reihen[i]
        reihen[i] = [w / reihen[i][i] for w in reihen[i]]
        for r in range(8):
            if r != i:
                reihen[r] = [a - reihen[r][i] * b for a, b in zip(reihen[r], reihen[i])]
    return [r[8] for r in reihen]


def foto(ziel):
    breit, hoch = 1600, 1200
    papier, zufall = blatt(1300, 900, 74), random.Random(4711)
    ecken = [(190, 170), (1430, 110), (1500, 1040), (120, 1090)]
    zahlen = aufloesen([(0, 0), (1300, 0), (1300, 900), (0, 900)], ecken)
    gelegt = papier.transform((breit, hoch), Image.Transform.PERSPECTIVE, zahlen, Image.Resampling.BICUBIC)
    maske = Image.new("L", papier.size, 255).transform((breit, hoch), Image.Transform.PERSPECTIVE, zahlen)
    bild = Image.composite(gelegt, Image.new("L", (breit, hoch), 74), maske)
    licht = Image.linear_gradient("L").resize((4000, 4000)).rotate(35).crop((1200, 1400, 1200 + breit, 1400 + hoch))
    licht = licht.point(lambda v: min(255, 90 + v * 200 // 255))
    bild = ImageChops.multiply(bild, licht).filter(ImageFilter.GaussianBlur(1.1))
    rauschen = Image.frombytes("L", (400, 300), zufall.randbytes(120000)).resize((breit, hoch)).point(lambda v: v // 14)
    bild = ImageChops.add(bild, rauschen, offset=-9)
    farbe = Image.merge("RGB", (bild, bild.point(lambda v: v * 97 // 100), bild.point(lambda v: v * 88 // 100)))
    farbe.save(ziel, quality=72)


def main():
    ordner = pathlib.Path(sys.argv[1])
    ordner.mkdir(parents=True, exist_ok=True)
    for name, mib in (("gross.rar", ["256"]), ("mega.rar", ["512", "8"])):
        subprocess.run([sys.executable, str(HIER / "rar_gross.py"), str(ordner / name), *mib], check=True)
    foto(ordner / "foto.jpg")
    blatt(1240, 860, 66).save(ordner / "scan.pdf", resolution=150)
    for datei in sorted(ordner.iterdir()):
        print(f"{datei.name}: {datei.stat().st_size} Byte")


if __name__ == "__main__":
    main()
