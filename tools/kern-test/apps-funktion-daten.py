#!/usr/bin/env python3
"""The files apps-funktion.sh lays into the person's areas: pictures, a sound, and damaged ones of every kind.

   apps-funktion-daten.py <folder>      one folder per area below it, and anlegen.sh (run in the machine)"""
import math
import os
import random
import struct
import sys
import wave
import zipfile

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


def stream(entries, data):
    return b"<< %s /Length %d >>\nstream\n%s\nendstream" % (entries, len(data), data)


def pdf(name, *pages, more=()):
    """A page for each of `pages`: a text in large letters, or what the page draws; `more`: the streams it names, as
    /X0, /X1 and so on."""
    first = 4 + 2 * len(pages)
    named = b" ".join(b"/X%d %d 0 R" % (i, first + i) for i in range(len(more)))
    kids = b" ".join(b"%d 0 R" % (4 + 2 * i) for i in range(len(pages)))
    parts = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [%s] /Count %d >>" % (kids, len(pages)),
             b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    names = b"<< /Font << /F1 3 0 R >> /XObject << %s >> >>" % named
    for i, page in enumerate(pages):
        said = page if isinstance(page, bytes) else f"BT /F1 64 Tf 60 600 Td ({page}) Tj ET".encode()
        parts += [b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents %d 0 R /Resources %s >>"
                  % (5 + 2 * i, names), stream(b"", said)]
    parts += [stream(entries % names if b"%s" in entries else entries, data) for entries, data in more]
    body, places = b"%PDF-1.5\n", []
    for n, part in enumerate(parts, 1):
        places.append(len(body))
        body += b"%d 0 obj\n%s\nendobj\n" % (n, part)
    table = b"".join(b"%010d 00000 n \n" % place for place in places)
    end = b"xref\n0 %d\n0000000000 65535 f \n%strailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n"
    with open(at("documents", name), "wb") as f:
        f.write(body + end % (len(parts) + 1, table, len(parts) + 1, len(body)))


def docx(name, text):
    """A document with one line in large letters."""
    word = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
    package = "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
    files = {"[Content_Types].xml": f'<Types xmlns="{package}/content-types"><Default Extension="rels" '
             'ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
             f'<Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
             "_rels/.rels": f'<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" '
             f'Type="{office}" Target="word/document.xml"/></Relationships>',
             "word/document.xml": f'<w:document xmlns:w="{word}"><w:body><w:p><w:r><w:rPr><w:sz w:val="72"/></w:rPr>'
             f"<w:t>{text}</w:t></w:r></w:p></w:body></w:document>"}
    with zipfile.ZipFile(at("documents", name), "w") as z:
        for path, body in files.items():
            z.writestr(path, head + body)


pdf("zweites.pdf", "ZWEITES")
# page 2 ends whoever reads it: a picture of 60,000 by 60,000 points (four bytes of it are there), and forms that draw
# a form ten times each, ten times over (both at the end of the list: the names other parts read on the screen stay there)
mask = b"/Type /XObject /Subtype /Image /Width 60000 /Height 60000 /BitsPerComponent 1 /ImageMask true"
pdf("zuviel.pdf", "ERSTE", b"q 500 0 0 500 0 0 cm /X0 Do Q", "DRITTE", more=[(mask, b"abcd")])
form = b"/Type /XObject /Subtype /Form /BBox [0 0 595 842]"
pdf("zulang.pdf", "ERSTE", b"/X0 Do", "DRITTE",
    more=[(form + b" /Resources %s", b"/X%d Do " % (i + 1) * 10) for i in range(10)] + [(form, b"0 0 9 9 re f")])


def segment(mark, data):
    return b"\xff" + bytes([mark]) + struct.pack(">H", 2 + len(data)) + data


# a photo of 16,384 by 16,384 points in 1.5 MB: all grey, and each of its tables knows one sign, written as one bit
# (part "kamera" puts it beside the camera's own photo)
one = bytes([1] + [0] * 15) + b"\0"
photo = segment(0xDB, b"\0" + b"\1" * 64) + segment(0xC4, b"\x00" + one) + segment(0xC4, b"\x10" + one)
photo += segment(0xC0, struct.pack(">BHHB", 8, 16384, 16384, 3) + b"\1\x22\0\2\x11\0\3\x11\0")
photo += segment(0xDA, b"\3\1\0\2\0\3\0\0\x3f\0") + bytes(1024 * 1024 * 12 // 8)
with open(os.path.join(out, "riesig.jpg"), "wb") as f:
    f.write(b"\xff\xd8" + photo + b"\xff\xd9")
docx("eins.docx", "Erster Brief")
docx("zwei.docx", "Zweiter Brief")
for name, text in (("eins.csv", "Erste Tabelle"), ("zwei.csv", "Zweite Tabelle")):
    with open(at("documents", name), "w") as f:
        f.write(f"{text};Betrag\nMiete;700\nStrom;80\n")
# (ton: 421 Hz; umzug: 523 Hz for longer, it goes from one sound card to another)
for name, step, seconds in (("ton.wav", 0.12, 20), ("umzug.wav", 2 * math.pi * 523 / 22050, 150)):
    with wave.open(at("media-music", name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(22050)
        w.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(i * step))) for i in range(22050 * seconds)))
# damaged files: a good head and noise after it, always the same noise
noise = random.Random(4711)
junk = bytes(noise.randrange(256) for _ in range(60000))
with open(at("media-pictures", "bild.png"), "rb") as f:
    good = f.read()
heads = {"kaputt.png": good[:200], "kaputt.jpg": b"\xff\xd8\xff\xe0\0\x10JFIF\0",
         "kaputt.pdf": b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\n",
         "kaputt.wav": b"RIFF\xff\xff\xff\x7fWAVEfmt \x10\0\0\0\1\0\2\0", "kaputt.mp4": b"\0\0\0\x18ftypmp42",
         "kaputt.txt": b"\x7fELF\0\0\0", "kaputt.zip": b"PK\3\4\x14\0\0\0\x08\0"}
for name, head in heads.items():
    with open(at("documents", name), "wb") as f:
        f.write(head + junk)
with open(os.path.join(out, "anlegen.sh"), "w") as f:
    # as if the person's apps had made them: the files group (ids.toml userfiles), nobody else
    f.write('cd "$(dirname "$0")" || exit 1\nfor a in ' + " ".join(AREAS) + "; do\n"
            '  for f in $a/*; do [ -f "$f" ] && cp "$f" "$1/$a/" && chown 805:836 "$1/$f" && chmod 660 "$1/$f"; done\n'
            "done\ntrue\n")
