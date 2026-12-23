#!/usr/bin/env python3
"""The files apps-funktion.sh lays into the person's areas: pictures, a sound, and damaged ones of every kind.

   apps-funktion-daten.py <folder>      one folder per area below it, and anlegen.sh (run in the machine)"""
import math
import os
import random
import struct
import sys
import wave

from PIL import Image, ImageDraw, ImageFont

out = sys.argv[1]
AREAS = ["home", "documents", "downloads", "media-pictures", "media-music", "media-videos", "desktop"]
for area in AREAS:
    os.makedirs(os.path.join(out, area), exist_ok=True)


def at(area, name):
    return os.path.join(out, area, name)


def picture(name, text, ground):
    im = Image.new("RGB", (800, 500), ground)
    ImageDraw.Draw(im).text((80, 180), text, fill="black", font=ImageFont.load_default(90))
    im.save(at("media-pictures", name))


picture("bild.png", "BILD 4711", "white")
picture("bild2.png", "ZWEITES", "#ffe0a0")
with wave.open(at("media-music", "ton.wav"), "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(22050)
    w.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(i * 0.12))) for i in range(22050 * 20)))
# damaged files: a good head and noise after it, always the same noise
noise = random.Random(4711)
junk = bytes(noise.randrange(256) for _ in range(60000))
with open(at("media-pictures", "bild.png"), "rb") as f:
    good = f.read()
heads = {"kaputt.png": good[:200], "kaputt.jpg": b"\xff\xd8\xff\xe0\0\x10JFIF\0",
         "kaputt.pdf": b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\n",
         "kaputt.wav": b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\0\0\0\1\0\2\0", "kaputt.mp4": b"\0\0\0\x18ftypmp42",
         "kaputt.txt": b"\xff\xfe\0\xd8", "kaputt.zip": b"PK\3\4\x14\0\0\0\x08\0"}
for name, head in heads.items():
    with open(at("documents", name), "wb") as f:
        f.write(head + junk)
with open(os.path.join(out, "anlegen.sh"), "w") as f:
    # as if the person's apps had made them: the files group (ids.toml userfiles), nobody else
    f.write('cd "$(dirname "$0")" || exit 1\nfor a in ' + " ".join(AREAS) + "; do\n"
            '  for f in $a/*; do [ -f "$f" ] && cp "$f" "$1/$a/" && chown 805:836 "$1/$f" && chmod 660 "$1/$f"; done\n'
            "done\ntrue\n")
