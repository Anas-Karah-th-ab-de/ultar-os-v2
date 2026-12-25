#!/usr/bin/env python3
"""Bilder für die Kamera des Prüfgeräts (tools/bios-fern/pruefgeraet): 640x480, JPEG in festen Tabellen mit einer Neustartmarke
alle fünf Blöcke. Dadurch ist jedes Stück von 80x16 Pixeln für sich lesbar, und das Prüfgerät setzt seine laufende Nummer in die
unteren zwei Reihen, ohne selbst JPEG zu rechnen.

  bild.py qr <text> <aus.jpg>      QR-Code (Adresse, WLAN, Kopplung …), höchstens 106 Byte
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


def qr_punkte(text):
    """QR-Code der Fassungen 1 bis 6, Stufe M, Maske 0: Zeilen aus 0 und 1 (1 = dunkel)."""
    b = text.encode()
    stufen = [(1, 16, 10), (1, 28, 16), (1, 44, 26), (2, 32, 18), (2, 43, 24), (4, 27, 16)]  # Blöcke, Daten je Block, Prüfzeichen
    v = next((i for i, (z, d, _) in enumerate(stufen) if z * d >= len(b) + 2), None)
    if v is None:
        sys.exit("bild.py: Text zu lang für den QR-Code (höchstens 106 Byte)")
    zahl, lang, pruef = stufen[v]
    strom = list(((4 << 8 | len(b)) << 8 * len(b) + 4 | int.from_bytes(b, "big") << 4).to_bytes(len(b) + 2, "big"))
    strom += [(0xEC, 0x11)[i % 2] for i in range(zahl * lang - len(strom))]
    hoch = [1]
    while len(hoch) < 255:
        hoch.append(hoch[-1] << 1 ^ (0x11D if hoch[-1] > 127 else 0))
    mal = lambda x, y: hoch[(hoch.index(x) + hoch.index(y)) % 255] if x and y else 0
    erz = [1]
    for i in range(pruef):
        erz = [x ^ mal(y, hoch[i]) for x, y in zip(erz + [0], [0] + erz)]
    bloecke, reste = [strom[i * lang:(i + 1) * lang] for i in range(zahl)], []
    for block in bloecke:
        r = block + [0] * pruef
        for i in range(lang):
            r[i:i + pruef + 1] = [x ^ mal(y, r[i]) for x, y in zip(r[i:], erz)]
        reste.append(r[lang:])
    zeichen = [t[i] for teil in (bloecke, reste) for i in range(len(teil[0])) for t in teil]
    bits = iter([z >> k & 1 for z in zeichen for k in range(7, -1, -1)])
    n = 21 + 4 * v
    m = [[None] * n for _ in range(n)]
    ecken = [(3, 3, 4, (2, 4)), (3, n - 4, 4, (2, 4)), (n - 4, 3, 4, (2, 4))] + ([(n - 7, n - 7, 2, (1,))] if v else [])
    for my, mx, r, hell in ecken:  # Suchmuster und Ausrichtung: Ringe um ihre Mitte
        for y in range(max(0, my - r), min(n, my + r + 1)):
            for x in range(max(0, mx - r), min(n, mx + r + 1)):
                m[y][x] = int(max(abs(y - my), abs(x - mx)) not in hell)
    for i in range(8, n - 8):
        m[6][i] = m[i][6] = 1 - i % 2
    for i in range(15):  # Stufe M, Maske 0: 101010000010010, zweimal
        bit = 0x5412 >> i & 1
        m[i if i < 6 else i + 1 if i < 8 else n - 15 + i][8] = bit
        m[8][n - 1 - i if i < 8 else 7 if i == 8 else 14 - i] = bit
    m[n - 8][8] = 1
    for s, rechts in enumerate(x - (x < 7) for x in range(n - 1, 0, -2)):
        for y in (range(n) if s % 2 else range(n - 1, -1, -1)):
            for x in (rechts, rechts - 1):
                if m[y][x] is None:
                    m[y][x] = next(bits, 0) ^ int((x + y) % 2 == 0)
    return m


def qr(text):
    punkte = qr_punkte(text)
    n = len(punkte) + 8  # vier Punkte Rand
    mal = max(1, (H - 16 * REIHEN) // n)
    q = Image.new("1", (n, n), 1)
    for y, reihe in enumerate(punkte):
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
