#!/usr/bin/env python3
"""Bilder für die Kamera des Prüfgeräts (tools/bios-fern/pruefgeraet): 640x480, JPEG in festen Tabellen mit einer Neustartmarke
alle fünf Blöcke. Dadurch ist jedes Stück von 80x16 Pixeln für sich lesbar, und das Prüfgerät setzt seine laufende Nummer in die
unteren zwei Reihen, ohne selbst JPEG zu rechnen.

  bild.py qr <text> <aus.jpg>      QR-Code (Adresse, WLAN, Kopplung …)         braucht segno
  bild.py ean <12 oder 13 ziffern> <aus.jpg>   Strichcode EAN-13
  bild.py datei <bild> <aus.jpg>   ein vorhandenes Bild, eingepasst
  bild.py fest <ordner>            testbild.jpg und ziffern.bin der Firmware"""
import struct, sys
from PIL import Image, ImageDraw, ImageFont

B, H, STUECK, REIHEN = 640, 480, 5, 2  # ein Stück: 5 Blöcke von 16x16 Pixeln; die Nummer: 8 Stellen, 2 Reihen


def schrift(groesse):
    for name in ("DejaVuSans-Bold.ttf", "arialbd.ttf", "LiberationSans-Bold.ttf"):
        try:
            return ImageFont.truetype(name, groesse)
        except OSError:
            pass
    return ImageFont.load_default(groesse)


def jpeg(bild, aus):
    bild.convert("RGB").save(aus, "JPEG", quality=85, subsampling="4:2:0", optimize=False, progressive=False, restart_marker_blocks=STUECK)


def leer(grund="white"):
    b = Image.new("RGB", (B, H), grund)
    ImageDraw.Draw(b).rectangle((0, H - 16 * REIHEN, B, H), fill="black")
    return b


def qr(text):
    import segno
    c = segno.make(text, error="m", boost_error=False, micro=False)
    n = c.symbol_size(border=4)[0]
    mal = max(1, (H - 16 * REIHEN) // n)
    q = Image.new("1", (n, n), 1)
    for y, reihe in enumerate(c.matrix):
        for x, an in enumerate(reihe):
            q.putpixel((x + 4, y + 4), 0 if an else 1)
    b = leer()
    q = q.resize((n * mal, n * mal), Image.NEAREST)
    b.paste(q, ((B - q.width) // 2, (H - 16 * REIHEN - q.height) // 2))
    return b


def ean(ziffern):
    z = [int(c) for c in ziffern if c.isdigit()][:12]
    if len(z) != 12:
        sys.exit("bild.py: EAN-13 braucht 12 oder 13 Ziffern")
    z.append(-sum(v * (3 if i % 2 else 1) for i, v in enumerate(z)) % 10)
    l_code = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"]
    art = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"][z[0]]
    um = lambda s: "".join("1" if c == "0" else "0" for c in s)
    links = "".join(l_code[v] if a == "L" else um(l_code[v])[::-1] for v, a in zip(z[1:7], art))
    strich = "101" + links + "01010" + "".join(um(l_code[v]) for v in z[7:]) + "101"
    b, mal = leer(), 5
    d, x0 = ImageDraw.Draw(b), (B - len(strich) * 5) // 2
    for i, c in enumerate(strich):
        if c == "1":
            d.rectangle((x0 + i * mal, 90, x0 + i * mal + mal - 1, 350), fill="black")
    text = "".join(map(str, z))
    d.text((B // 2, 390), text, fill="black", font=schrift(36), anchor="mm")
    return b


def eingepasst(datei):
    q = Image.open(datei).convert("RGB")
    q.thumbnail((B, H - 16 * REIHEN), Image.LANCZOS)
    b = leer("black")
    b.paste(q, ((B - q.width) // 2, (H - 16 * REIHEN - q.height) // 2))
    return b


def testbild():
    b = leer()
    d = ImageDraw.Draw(b)
    farben = ["#ffffff", "#f0f000", "#00e0e0", "#00d000", "#e000e0", "#e00000", "#0000e0", "#101010"]
    for i, f in enumerate(farben):
        d.rectangle((i * 80, 0, i * 80 + 79, 239), fill=f)
    for i in range(16):
        d.rectangle((i * 40, 240, i * 40 + 39, 303), fill=(i * 17,) * 3)
    d.rectangle((0, 304, B, H - 16 * REIHEN - 1), fill="#203040")
    d.text((B // 2, 350), "ULTAR PRUEFGERAET", fill="white", font=schrift(48), anchor="mm")
    d.text((B // 2, 410), "ESP32-S3 · selbst gebaut · 640x480", fill="#a0c0e0", font=schrift(26), anchor="mm")
    return b


def stuecke(daten):
    """Kopf bis einschließlich SOS und die Stücke zwischen den Neustartmarken."""
    i = 2
    while daten[i + 1] != 0xDA:
        i += 2 + struct.unpack(">H", daten[i + 2:i + 4])[0]
    kopf = i + 2 + struct.unpack(">H", daten[i + 2:i + 4])[0]
    teile, an, i = [], kopf, kopf
    while True:
        if daten[i] == 0xFF and daten[i + 1] != 0:
            teile.append(daten[an:i])
            if daten[i + 1] == 0xD9:
                return daten[:kopf], teile
            an = i = i + 2
        else:
            i += 1


def tabellen(kopf):
    """Prüfsumme (FNV-1a) der Teile des Kopfs, die gleich sein müssen: Tabellen, Blockabstand, Bauteile."""
    s, i = 0x811C9DC5, 2
    while i < len(kopf):
        art, n = kopf[i + 1], struct.unpack(">H", kopf[i + 2:i + 4])[0]
        if art in (0xDB, 0xC4, 0xDD, 0xC0, 0xDA):
            for c in kopf[i + 1:i + 2 + n]:
                s = (s ^ c) * 0x01000193 & 0xFFFFFFFF
        i += 2 + n
    return s


def fest(ordner):
    import io
    jpeg(testbild(), ordner + "/testbild.jpg")
    alle, summe = [], None
    for ziffer in range(10):
        b = Image.new("RGB", (B, H), "black")
        d = ImageDraw.Draw(b)
        d.text((40, 16), str(ziffer), fill="#ffff40", font=schrift(32), anchor="mm")
        f = io.BytesIO()
        jpeg(b, f)
        kopf, teile = stuecke(f.getvalue())
        summe = tabellen(kopf)
        alle += [teile[r * (B // 16 // STUECK)] for r in range(REIHEN)]
    if summe != tabellen(stuecke(open(ordner + "/testbild.jpg", "rb").read())[0]):
        sys.exit("bild.py: Tabellen verschieden")
    aus, ort = bytearray(b"ZIF1" + struct.pack("<IHBB", summe, B // 16 // STUECK, REIHEN, 10)), 0
    for t in alle:
        aus += struct.pack("<HH", ort, len(t))
        ort += len(t)
    open(ordner + "/ziffern.bin", "wb").write(bytes(aus) + b"".join(alle))
    print(f"testbild.jpg {len(open(ordner + '/testbild.jpg', 'rb').read())} Bytes, ziffern.bin {len(aus) + ort} Bytes, Tabellen {summe:08x}")


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "fest":
        fest(a[1])
    elif len(a) == 3 and a[0] in ("qr", "ean", "datei"):
        jpeg({"qr": qr, "ean": ean, "datei": eingepasst}[a[0]](a[1]), a[2])
    else:
        sys.exit(__doc__)
