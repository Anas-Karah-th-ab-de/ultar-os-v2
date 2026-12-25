#!/usr/bin/env python3
"""Prüfdateien für geraet-medien.sh (OFFEN-PLAN 9.7a, 9.12, 11.4, 11.20): ein Bild mit Text, ein Film mit Ton
(H.264 und AAC im MP4, je Sekunde ein anderer Ton) und Untertiteln, die Bilder sind (.sup, wie auf einer Blu-ray), ein
Text von drei Seiten zum Drucken, je eine docx-, xlsx- und pptx-Datei.

    python3 geraet-medien-proben.py <Ordner>      braucht Pillow, python-docx, openpyxl, python-pptx und ffmpeg
"""
import itertools
import pathlib
import struct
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


def zeile_als_bild(text, schrift):
    """Breite, Höhe und je Punkt eine Farbe: 0 durchsichtig, 1 weiß, 2 dunkler Rand."""
    art = ImageFont.truetype(str(schrift), 30)
    breit, hoch = int(art.getlength(text)) + 12, 48
    rand, hell = Image.new("L", (breit, hoch)), Image.new("L", (breit, hoch))
    ImageDraw.Draw(rand).text((6, 2), text, fill=255, font=art, stroke_width=3)
    ImageDraw.Draw(hell).text((6, 2), text, fill=255, font=art)
    punkte = [1 if h > 120 else 2 if r > 120 else 0 for h, r in zip(hell.tobytes(), rand.tobytes())]
    return breit, hoch, punkte


def laeufe(breit, punkte):
    """Lauflängen wie auf der Scheibe; jede Zeile endet mit zwei Nullen."""
    aus = bytearray()
    for y in range(0, len(punkte), breit):
        for farbe, gleiche in itertools.groupby(punkte[y:y + breit]):
            n = len(list(gleiche))
            aus += bytes([0, (0x80 if farbe else 0) | 0x40 | n >> 8, n & 255]) + (bytes([farbe]) if farbe else b"")
        aus += b"\0\0"
    return bytes(aus)


def untertitel(ziel, schrift, von, bis):
    """Eine Zeile von `von` bis `bis` Sekunden über einem Film von 640 × 360."""
    breit, hoch, punkte = zeile_als_bild("Untertitel als Bild", schrift)
    links, oben = (640 - breit) // 2, 300
    daten = laeufe(breit, punkte)

    def teil(zeit, art, inhalt):
        return b"PG" + struct.pack(">IIBH", int(zeit * 90000), 0, art, len(inhalt)) + inhalt

    def satz(zeit, nummer, zeigt):
        kopf = struct.pack(">HHBHBBBB", 640, 360, 0x10, nummer, 0x80, 0, 0, int(zeigt))
        ort = struct.pack(">HBBHH", 0, 0, 0, links, oben) if zeigt else b""
        fenster = struct.pack(">BBHHHH", 1, 0, links, oben, breit, hoch)
        farben = bytes([0, 0, 1, 235, 128, 128, 255, 2, 16, 128, 128, 255])
        bild_ = struct.pack(">HBB", 0, 0, 0xC0) + (len(daten) + 4).to_bytes(3, "big") + struct.pack(">HH", breit, hoch) + daten
        mitte = teil(zeit, 0x14, farben) + teil(zeit, 0x15, bild_) if zeigt else b""
        return teil(zeit, 0x16, kopf + ort) + teil(zeit, 0x17, fenster) + mitte + teil(zeit, 0x80, b"")

    ziel.write_bytes(satz(von, 0, True) + satz(bis, 1, False))


def main():
    ordner = pathlib.Path(sys.argv[1])
    ordner.mkdir(parents=True, exist_ok=True)
    wurzel = pathlib.Path(__file__).resolve().parents[2]
    bild(ordner / "Ultar-Textprobe.png", wurzel / "assets/fonts/NotoSans-Medium.ttf")
    film(ordner / "Ultar-Filmprobe.mp4")
    untertitel(ordner / "Ultar-Filmprobe.sup", wurzel / "assets/fonts/NotoSans-Medium.ttf", 2, 11)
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
