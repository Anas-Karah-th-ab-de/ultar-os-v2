#!/usr/bin/env python3
"""Prüfdateien für geraet-medien.sh (OFFEN-PLAN 9.7a, 9.12, 11.4, 11.20): ein Bild mit Text, ein Film mit Ton
(H.264 und AAC im MP4, je Sekunde ein anderer Ton), ein Text von drei Seiten zum Drucken, je eine docx-, xlsx- und
pptx-Datei.

    python3 geraet-medien-proben.py <Ordner>      braucht Pillow, python-docx, openpyxl, python-pptx und ffmpeg
"""
import pathlib
import subprocess
import sys

import docx
import openpyxl
import pptx
from PIL import Image, ImageDraw, ImageFont

ZEILEN = ["Rechnung Nr. 4711", "Datum: 25.12.2026", "Summe: 128,50 Euro", "Vielen Dank"]


def bild(ziel, schrift):
    feld = Image.new("RGB", (1200, 800), "white")
    stift, gross = ImageDraw.Draw(feld), ImageFont.truetype(str(schrift), 72)
    for i, zeile in enumerate(ZEILEN):
        stift.text((90, 90 + i * 150), zeile, fill="black", font=gross)
    feld.save(ziel)


def film(ziel):
    ton = "aevalsrc='0.25*sin(2*PI*t*(330+110*mod(floor(t),4)))':s=48000:c=stereo:d=12"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=25:duration=12",
                    "-f", "lavfi", "-i", ton, "-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p",
                    "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", str(ziel)], check=True)


def main():
    ordner = pathlib.Path(sys.argv[1])
    ordner.mkdir(parents=True, exist_ok=True)
    wurzel = pathlib.Path(__file__).resolve().parents[2]
    bild(ordner / "Ultar-Textprobe.png", wurzel / "assets/fonts/NotoSans-Medium.ttf")
    film(ordner / "Ultar-Filmprobe.mp4")
    seiten = [f"Druckprobe Ultar OS, Seite {s}\n" + "".join(f"Zeile {z:02}  äöüß  أهلًا  0123456789\n" for z in range(1, 60))
              for s in (1, 2, 3)]
    (ordner / "Ultar-Druckprobe.txt").write_text("".join(seiten), encoding="utf-8")
    brief = docx.Document()
    brief.add_heading("Ultar-Wordprobe", 1)
    brief.add_paragraph("Hier steht der alte Text.")
    brief.save(ordner / "Ultar-Wordprobe.docx")
    mappe = openpyxl.Workbook()
    blatt = mappe.active
    for reihe in (["Posten", "Betrag"], ["Miete", 700], ["Strom", 85], ["Summe", "=B2+B3"]):
        blatt.append(reihe)
    mappe.save(ordner / "Ultar-Excelprobe.xlsx")
    vortrag = pptx.Presentation()
    folie = vortrag.slides.add_slide(vortrag.slide_layouts[0])
    folie.shapes.title.text, folie.placeholders[1].text = "Ultar-Powerpointprobe", "Hier steht der alte Text."
    vortrag.save(ordner / "Ultar-Powerpointprobe.pptx")
    for datei in sorted(ordner.iterdir()):
        print(f"{datei.name}: {datei.stat().st_size} Byte")


if __name__ == "__main__":
    main()
