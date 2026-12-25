#!/usr/bin/env python3
"""Ersatzdrucker: ein IPP-Everywhere-Drucker als Programm, für den Beleg am Gerät ohne echten Drucker
(OFFEN-PLAN 11.20, docs/archiv/integration/ultar-print.md). Nur Python 3, läuft unter Linux und Windows.

    python3 ersatzdrucker.py [--port 8631] [--ordner druck] [--format beide|pdf|raster] [--name TEXT]
                             [--nur-offen] [--anderer-schluessel] [--nicht-melden] [--auftraege N]

Er steht auf einem anderen Rechner im selben Netz, sagt beim Start seine Adresse, meldet sich über mDNS
(„Drucker suchen“ findet ihn) und nimmt offen und verschlüsselt (IPPS) am selben Anschluss an. Jeder Auftrag
wird abgelegt und in einer Zeile beschrieben; Raster zusätzlich als PNG je Seite, zum Ansehen. Mit
`--anderer-schluessel` weist er sich anders aus als beim Mal davor: Ultar muss dann fragen, bevor etwas gesendet
ist. Die Zertifikate stellt openssl aus (Wegwerfschlüssel im Ordner); ohne openssl oder mit `--nur-offen` gibt es
nur den offenen Weg. Nichts wird gedruckt, nichts geht weiter.

Damit eine Prüfung am Gerät ohne Mensch am Drucker auskommt, antwortet er auch auf zwei einfache Fragen:
`wget -q -O - http://<IP>:8631/stand` nennt die Zahl der Aufträge und die Zeile des letzten,
`…/anderer-schluessel` wechselt im laufenden Betrieb den Schlüssel, wie nach einem Zurücksetzen.

Letzte Zeile je Auftrag: „ERSATZDRUCKER: Auftrag 1 OK – …“ oder „… FEHLER – <Grund>“.
Ende: 0, wenn alle Aufträge OK waren (mit --auftraege N nach dem N-ten), sonst 1.
"""
import argparse
import os
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
import zlib

GRUPPEN = {1: "operation", 2: "job", 4: "printer"}
INT, BOOL, ENUM, AUFL, BEREICH = 0x21, 0x22, 0x23, 0x32, 0x33
TEXT, NAME, WORT, URI, ZEICHEN, SPRACHE, MIME = 0x41, 0x42, 0x44, 0x45, 0x47, 0x48, 0x49
AUFTRAG, PRUEFEN, ANLEGEN, SENDEN, EINER, ALLE, DRUCKER = 2, 4, 5, 6, 9, 10, 11
GROESSTER = 256 * 1024 * 1024
A4 = "iso_a4_210x297mm"


def lies_ipp(daten):
    """Zerlegt eine Anfrage: Vorgang, Nummer, Angaben {Name: [Werte]}, das Dokument dahinter."""
    vorgang, nummer = struct.unpack(">HI", daten[2:8])
    i, angaben, letzte = 8, {}, None
    while True:
        marke = daten[i]
        i += 1
        if marke == 3:
            return vorgang, nummer, angaben, daten[i:]
        if marke < 0x10:
            continue
        n = struct.unpack(">H", daten[i:i + 2])[0]
        name = daten[i + 2:i + 2 + n].decode("utf-8")
        i += 2 + n
        n = struct.unpack(">H", daten[i:i + 2])[0]
        wert = daten[i + 2:i + 2 + n]
        i += 2 + n
        if marke in (INT, ENUM):
            wert = struct.unpack(">i", wert)[0]
        elif marke == BOOL:
            wert = wert != b"\0"
        elif marke == BEREICH:
            wert = "%d-%d" % struct.unpack(">ii", wert)
        elif 0x40 <= marke < 0x50:
            wert = wert.decode("utf-8", "replace")
        letzte = name or letzte
        angaben.setdefault(letzte, []).append(wert)


def antwort(nummer, angaben, gruppe, status=0):
    """Eine Antwort: (Marke, Name, Wert oder Liste von Werten) in `gruppe` (2 Auftrag, 4 Drucker)."""
    aus = bytearray(struct.pack(">BBHI", 1, 1, status, nummer))

    def schreib(marke, name, werte):
        for k, wert in enumerate(werte if isinstance(werte, list) else [werte]):
            if marke in (INT, ENUM):
                wert = struct.pack(">i", wert)
            elif marke == BOOL:
                wert = b"\1" if wert else b"\0"
            elif isinstance(wert, str):
                wert = wert.encode()
            n = b"" if k else name.encode()
            aus.extend(struct.pack(">BH", marke, len(n)) + n + struct.pack(">H", len(wert)) + wert)

    aus.append(1)
    schreib(ZEICHEN, "attributes-charset", "utf-8")
    schreib(SPRACHE, "attributes-natural-language", "de")
    if angaben:
        aus.append(gruppe)
        for a in angaben:
            schreib(*a)
    aus.append(3)
    return bytes(aus)


def seiten_raster(daten):
    """Liest PWG-Raster (PWG 5102.4): je Seite Breite, Höhe, Farben und die Bildpunkte."""
    if daten[:4] != b"RaS2":
        raise ValueError("kein PWG-Raster")
    i, seiten = 4, []
    while i < len(daten):
        kopf = daten[i:i + 1796]
        if len(kopf) < 1796:
            raise ValueError("Seitenkopf abgeschnitten")
        i += 1796
        breite, hoehe, _, _, bits, je_zeile = struct.unpack(">6I", kopf[372:396])
        if bits not in (8, 24) or not 0 < breite <= 20000 or not 0 < hoehe <= 30000:
            raise ValueError(f"Seite {breite}x{hoehe} mit {bits} Bit")
        farben, zeilen = bits // 8, bytearray()
        if je_zeile != breite * farben:
            raise ValueError(f"Zeile zu {je_zeile} Byte bei {breite} Punkten mit {bits} Bit")
        while len(zeilen) < hoehe * je_zeile:
            mal, i, zeile = daten[i] + 1, i + 1, bytearray()
            while len(zeile) < je_zeile:
                n, i = daten[i], i + 1
                if n < 128:
                    zeile += daten[i:i + farben] * (n + 1)
                    i += farben
                else:
                    zeile += daten[i:i + farben * (257 - n)]
                    i += farben * (257 - n)
            zeilen += bytes(zeile[:je_zeile]) * mal
        seiten.append((breite, hoehe, farben, bytes(zeilen[:hoehe * je_zeile])))
    if not seiten:
        raise ValueError("keine Seite")
    return seiten


def png(seite):
    breite, hoehe, farben, punkte = seite
    je = breite * farben
    roh = b"".join(b"\0" + punkte[z * je:(z + 1) * je] for z in range(hoehe))

    def stueck(art, inhalt):
        return struct.pack(">I", len(inhalt)) + art + inhalt + struct.pack(">I", zlib.crc32(art + inhalt))

    kopf = struct.pack(">IIBBBBB", breite, hoehe, 8, 2 if farben == 3 else 0, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + stueck(b"IHDR", kopf) + stueck(b"IDAT", zlib.compress(roh, 6)) + stueck(b"IEND", b"")


class Drucker:
    def __init__(self, wahl, adresse):
        self.wahl, self.adresse = wahl, adresse
        self.nummer, self.schlecht, self.offen, self.letzter = 0, 0, {}, "noch keiner"
        self.sperre, self.fertig, self.letzter_faden = threading.Lock(), threading.Event(), None
        self.tls = None if wahl.nur_offen else ausweis(wahl)

    def beschreibung(self):
        ort = f"{self.adresse}:{self.wahl.port}/ipp/print"
        wege = [("ipp://", "none")] + ([("ipps://", "tls")] if self.tls else [])
        formate = {"beide": ["application/pdf", "image/pwg-raster"], "pdf": ["application/pdf"], "raster": ["image/pwg-raster"]}
        return [
            (URI, "printer-uri-supported", [w + ort for w, _ in wege]),
            (WORT, "uri-security-supported", [s for _, s in wege]),
            (WORT, "uri-authentication-supported", ["none"] * len(wege)),
            (NAME, "printer-name", "Ersatzdrucker"), (TEXT, "printer-info", self.wahl.name),
            (TEXT, "printer-make-and-model", self.wahl.name), (ENUM, "printer-state", 3),
            (WORT, "printer-state-reasons", "none"), (BOOL, "printer-is-accepting-jobs", True),
            (WORT, "ipp-versions-supported", ["1.1", "2.0"]),
            (ENUM, "operations-supported", [AUFTRAG, PRUEFEN, ANLEGEN, SENDEN, EINER, ALLE, DRUCKER]),
            (MIME, "document-format-supported", formate[self.wahl.format]),
            (BOOL, "color-supported", True), (BOOL, "page-ranges-supported", True),
            (WORT, "print-color-mode-supported", ["color", "monochrome"]),
            (WORT, "sides-supported", ["one-sided", "two-sided-long-edge", "two-sided-short-edge"]),
            (WORT, "media-supported", [A4, "iso_a5_148x210mm", "na_letter_8.5x11in"]), (WORT, "media-default", A4),
            (AUFL, "pwg-raster-document-resolution-supported", struct.pack(">IIB", 300, 300, 3)),
            (WORT, "pwg-raster-document-type-supported", ["srgb_8", "sgray_8"]),
            (WORT, "pwg-raster-document-sheet-back", "normal"),
        ]

    def auskunft(self, was):
        """Die zwei einfachen Fragen (siehe oben); alles andere: nichts."""
        if was == "anderer-schluessel" and self.tls:
            self.wahl.anderer_schluessel = True
            self.tls = ausweis(self.wahl)
            print("ERSATZDRUCKER: weist sich ab jetzt anders aus", flush=True)
            return "OK"
        return f"{self.nummer} Aufträge, {self.schlecht} FEHLER, letzter: {self.letzter}" if was == "stand" else ""

    def nimm(self, daten, sicher):
        """Beantwortet eine Anfrage; ein Auftrag wird abgelegt und beschrieben."""
        vorgang, nummer, angaben, dokument = lies_ipp(daten)
        if vorgang == DRUCKER:
            print(f"ERSATZDRUCKER: nach seinen Angaben gefragt ({'verschlüsselt' if sicher else 'offen'})", flush=True)
            return antwort(nummer, self.beschreibung(), 4)
        if vorgang in (PRUEFEN, ALLE):
            return antwort(nummer, [], 2)
        if vorgang not in (AUFTRAG, ANLEGEN, SENDEN, EINER):
            return antwort(nummer, [], 2, 0x0501)
        with self.sperre:
            if vorgang == SENDEN:
                angaben = {**self.offen.pop(angaben.get("job-id", [0])[0], {}), **angaben}
            if vorgang != EINER:
                self.nummer += 1
            if vorgang == ANLEGEN:
                self.offen[self.nummer] = angaben
            elif vorgang != EINER:
                self.leg_ab(angaben, dokument, sicher)
            ort = f"ipp://{self.adresse}:{self.wahl.port}/ipp/print/{self.nummer}"
            return antwort(nummer, [(INT, "job-id", self.nummer), (URI, "job-uri", ort), (ENUM, "job-state", 9),
                                    (WORT, "job-state-reasons", "job-completed-successfully")], 2)

    def leg_ab(self, angaben, dokument, sicher):
        eins = lambda name, sonst="-": angaben.get(name, [sonst])[0]
        art, inhalt = eins("document-format"), ""
        ziel = os.path.join(self.wahl.ordner, f"auftrag-{self.nummer}." + ("pdf" if art == "application/pdf" else "pwg"))
        with open(ziel, "wb") as f:
            f.write(dokument)
        try:
            if art == "application/pdf":
                if not dokument.startswith(b"%PDF-") or b"%%EOF" not in dokument[-1024:]:
                    raise ValueError("kein ganzes PDF")
            else:
                seiten = seiten_raster(dokument)
                for k, seite in enumerate(seiten, 1):
                    with open(f"{ziel[:-4]}-seite-{k}.png", "wb") as f:
                        f.write(png(seite))
                inhalt = f", {len(seiten)} Seiten zu {seiten[0][0]}x{seiten[0][1]}"
            urteil = "OK"
        except (ValueError, IndexError, struct.error) as e:
            urteil, inhalt = "FEHLER", f", {e}"
            self.schlecht += 1
        bereich = ",".join(angaben.get("page-ranges", ["alle"]))
        self.letzter = (f"Auftrag {self.nummer} {urteil} – „{eins('job-name')}“, {art}, {len(dokument)} Byte{inhalt}; "
                        f"{'verschlüsselt' if sicher else 'OFFEN'}, {eins('copies', 1)} Exemplare, Seiten {bereich}, {eins('sides')}, "
                        f"{eins('print-color-mode')}, {eins('media')}")
        print(f"ERSATZDRUCKER: {self.letzter} → {ziel}", flush=True)
        if self.wahl.auftraege and self.nummer >= self.wahl.auftraege:
            self.letzter_faden = threading.get_ident()


def ausweis(wahl):
    """Der Schlüssel des Druckers: einer je Ordner, mit --anderer-schluessel ein neuer."""
    cert, key = (os.path.join(wahl.ordner, n) for n in ("ausweis.pem", "ausweis.key.pem"))
    if wahl.anderer_schluessel or not os.path.exists(key):
        if not shutil.which("openssl"):
            print("ERSATZDRUCKER: openssl fehlt, nur der offene Weg", flush=True)
            return None
        subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
                        "-days", "30", "-subj", "/CN=ersatzdrucker", "-keyout", key, "-out", cert],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    zusammen = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    zusammen.load_cert_chain(cert, key)
    return zusammen


def rumpf(strom):
    """Der Rumpf einer HTTP-Anfrage (mit Länge oder in Stücken); None, wenn keine ankam."""
    zeile = strom.readline(8192)
    if not zeile.startswith(b"POST "):
        return None
    laenge, stuecke = 0, False
    while (feld := strom.readline(8192)).strip():
        name, _, wert = feld.decode("latin-1").partition(":")
        laenge = int(wert) if name.lower() == "content-length" else laenge
        stuecke |= name.lower() == "transfer-encoding" and "chunked" in wert.lower()
    if not stuecke:
        return strom.read(min(laenge, GROESSTER))
    aus = bytearray()
    while (n := int(strom.readline(64), 16)) and len(aus) < GROESSTER:
        aus += strom.read(n)
        strom.readline(8)
    return bytes(aus)


def bediene(drucker, weg):
    try:
        weg.settimeout(120)
        anfang = weg.recv(32, socket.MSG_PEEK)
        if anfang.startswith(b"GET /"):
            text = drucker.auskunft(anfang[5:].split()[0].decode("latin-1")).encode() + b"\n"
            weg.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % len(text) + text)
            return
        sicher = anfang[:1] == b"\x16"
        if sicher and not drucker.tls:
            return
        if sicher:
            weg = drucker.tls.wrap_socket(weg, server_side=True)
        with weg.makefile("rb") as strom:
            daten = rumpf(strom)
        if daten:
            zurueck = drucker.nimm(daten, sicher)
            kopf = f"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {len(zurueck)}\r\nConnection: close\r\n\r\n"
            weg.sendall(kopf.encode() + zurueck)
    except (OSError, ValueError, IndexError, struct.error) as e:
        print(f"ERSATZDRUCKER: Verbindung abgebrochen ({e.__class__.__name__}: {e})", flush=True)
    finally:
        weg.close()
        if drucker.letzter_faden == threading.get_ident():
            drucker.fertig.set()  # erst nach der Antwort: sonst gälte der letzte Auftrag als nicht angekommen


def dns_name(name):
    return b"".join(bytes([len(t)]) + t for t in (s.encode() for s in name.split("."))) + b"\0"


def melde(drucker):
    """Antwortet über mDNS auf die Frage nach _ipp._tcp und _ipps._tcp (nur antworten, IPv4)."""
    wahl, ip = drucker.wahl, socket.inet_aton(drucker.adresse)
    dose = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    dose.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    if hasattr(socket, "SO_REUSEPORT"):
        dose.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
    dose.bind(("", 5353))
    dose.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP, socket.inet_aton("224.0.0.251") + ip)
    dose.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, ip)
    dose.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 255)
    rechner = "ersatzdrucker.local"

    def satz(name, art, inhalt, einzig=True):
        return dns_name(name) + struct.pack(">HHIH", art, 0x8001 if einzig else 1, 120, len(inhalt)) + inhalt

    texte = b"".join(bytes([len(t)]) + t for t in (b"txtvers=1", b"rp=ipp/print", b"ty=" + wahl.name.encode()[:200],
                                                   b"pdl=application/pdf,image/pwg-raster"))
    while True:
        frage, wer = dose.recvfrom(9000)
        for dienst in ("_ipps._tcp.local",) * bool(drucker.tls) + ("_ipp._tcp.local",):
            if frage[2] & 0x80 or dns_name(dienst) not in frage:
                continue
            name = "Ersatzdrucker." + dienst
            saetze = [satz(dienst, 12, dns_name(name), False), satz(name, 16, texte), satz(rechner, 1, ip),
                      satz(name, 33, struct.pack(">HHH", 0, 0, wahl.port) + dns_name(rechner))]
            dose.sendto(struct.pack(">6H", 0, 0x8400, 0, len(saetze), 0, 0) + b"".join(saetze), ("224.0.0.251", 5353))
            print(f"ERSATZDRUCKER: von {wer[0]} gesucht ({dienst.split('.')[0]})", flush=True)


def eigene_adresse():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.connect(("192.168.0.1", 9))  # (sendet nichts, wählt nur den Weg ins Heimnetz)
        return s.getsockname()[0]


def main():
    p = argparse.ArgumentParser(description="IPP-Everywhere-Drucker als Programm (OFFEN-PLAN 11.20)")
    p.add_argument("--port", type=int, default=8631)
    p.add_argument("--adresse", help="eigene IPv4-Adresse im Heimnetz (sonst selbst gefunden)")
    p.add_argument("--ordner", default="druck")
    p.add_argument("--format", choices=["beide", "pdf", "raster"], default="beide")
    p.add_argument("--name", default="Ersatzdrucker Ultar")
    p.add_argument("--nur-offen", action="store_true")
    p.add_argument("--anderer-schluessel", action="store_true")
    p.add_argument("--nicht-melden", action="store_true")
    p.add_argument("--auftraege", type=int, default=0)
    wahl = p.parse_args()
    os.makedirs(wahl.ordner, exist_ok=True)
    tuer = socket.create_server((wahl.adresse or "", wahl.port))
    wahl.port = tuer.getsockname()[1]
    drucker = Drucker(wahl, wahl.adresse or eigene_adresse())
    if not wahl.nicht_melden:
        threading.Thread(target=melde, args=(drucker,), daemon=True).start()
    wege = "offen und verschlüsselt" if drucker.tls else "nur offen"
    print(f"ERSATZDRUCKER: bereit, Adresse {drucker.adresse}:{wahl.port} ({wege}), Ordner {wahl.ordner}", flush=True)

    def tuersteher():
        while True:
            weg, _ = tuer.accept()
            threading.Thread(target=bediene, args=(drucker, weg), name="weg", daemon=True).start()

    threading.Thread(target=tuersteher, daemon=True).start()
    try:
        while not drucker.fertig.wait(0.5):
            pass
    except KeyboardInterrupt:
        pass
    # die Antwort auf den letzten Auftrag ist noch unterwegs: wer jetzt endet, war für den Absender nicht erreichbar
    schluss = time.monotonic() + 5
    for faden in threading.enumerate():
        if faden.name == "weg":
            faden.join(max(0, schluss - time.monotonic()))
    print(f"ERSATZDRUCKER: ENDE, {drucker.nummer} Aufträge, {drucker.schlecht} FEHLER", flush=True)
    return 1 if drucker.schlecht or not drucker.nummer else 0


if __name__ == "__main__":
    sys.exit(main())
