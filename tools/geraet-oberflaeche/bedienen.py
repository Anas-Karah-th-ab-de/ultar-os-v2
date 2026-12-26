#!/usr/bin/env python3
"""bedienen.py <ablauf.txt> [marke ...]: bedient ein Ultar-Gerät (oder die Probe-VM) über den Entwicklerzugang nach einer Liste von Schritten.
Text auf dem Bildschirm findet die Texterkennung des Geräts selbst (`lesen`: x y b h sicher text); antwortet sie nicht oder ist GUI_LESEN=tesseract
gesetzt, liest tesseract das Bildschirmfoto. Umgebung: GUI_ZIEL, GUI_PORT (2222), GUI_KEY, GUI_AUS, GUI_KENNWORT (Datei mit dem Kennwort des Prüfkontos).
Zwei Geräte in einem Lauf: GUI_ZIEL2, GUI_PORT2, GUI_KENNWORT2 nennen das zweite; „ziel b“ wechselt hin, jeder Abschnitt beginnt bei „a“.

  == 9.15 Titel          neuer Abschnitt (Marke = erstes Wort); Fehler beenden nur den Abschnitt, danach schließt `neu` alle Fenster
  ==! stick Titel        ein Abschnitt, der nur läuft, wenn man ihn nennt, etwa weil er etwas löscht
  root <befehl>          als root, Ausgabe ins Protokoll; `root! <befehl>` verlangt Rückgabe 0; `root? <regex> :: <befehl>` verlangt eine passende Ausgabe
  app <name> [uri]       ulaunch start (als root); hat schon ein Fenster die Tastatur, bleibt das neue dahinter, dann:
  oeffne <uri|app:name>  wie ein Klick der Person, das Fenster kommt nach vorn: `oeffne settings://sharing/developer`, `oeffne app:editor`
  warte <text> [:: s]    bis der Text da ist (15 s), sonst Fehler       weg <text> [:: s]   bis er verschwunden ist
  klick <text> [#n]      auf den n-ten Fund (von oben, #-1: den letzten) klicken; `klick <text> [#n] @dx,dy` versetzt in Pixeln; doppelklick, rechts ebenso
                         `klick <text> >0.96` auf der Höhe des Textes bei 96 % der Bildschirmbreite (der Schalter am Ende seiner Zeile)
                         `klick <text> ~<name>` von mehreren Funden den, der einem `ort` am nächsten liegt (der Knopf auf der Karte mit diesem Namen)
                         `=text` (überall, wo Text gesucht wird): die ganze gelesene Zeile muss so lauten, z. B. `klick =OK`
  tippe x y              auf die Stelle (Anteile 0..1)    ziehe x1 y1 x2 y2 [ms]    rolle x y n
  ziehe <text> => <text> [:: ms]   mit gedrückter Taste vom ersten Text zum zweiten (800 ms), beide wie bei `klick` (#n, ~name, @dx,dy, >0.96)
  taste strg+s           Taste oder Kombination           text <zeichen>            pause <s>
                         (`taste` nennt Tasten nach US-Lage: Strg+Z ist auf einer deutschen Tastatur `strg+y`)
  foto <name>            Bildschirmfoto                   da <text> / fehlt <text>  Urteil ohne Abbruch
                         (`da a | b`: eines von beiden, etwa wenn der Satz an verschiedenen Stellen umbrechen kann)
  wenn <text> :: <schritt>   den Schritt nur, wenn der Text jetzt da ist (etwa einen Schalter, der noch aus ist)
  gilt <a> = <b> :: <schritt>   den Schritt nur, wenn beides gleich ist, etwa ein {name} aus `merke`
  lege <was …> <ordner>  Dateien oder Ordner aus tools/ (dort beginnt der Weg) nach /data/ultar/entwickler-heim/<ordner>
  anmelden               ist der Bildschirm gesperrt, mit dem Kennwort des Prüfkontos anmelden (steht nie im Protokoll); bis zum Ende der Liste
                         dunkelt und sperrt er dann nicht mehr von selbst
  kennwort               dasselbe Kennwort in das offene Feld tippen, Eingabe
  ziel a|b               ab hier das erste oder das zweite Gerät bedienen
  merke <name> <regex> [:: <befehl>]   die erste Klammer aus der Ausgabe des Befehls (als root), ohne Befehl aus dem Text auf dem Bildschirm (15 s);
                         danach steht {name} in jedem Schritt dafür, auch auf dem anderen Gerät
  ort <name> <text>      wo der Text steht: {namex} {namey} seine Mitte, {nameb} seine Breite in Pixeln, {namef} die Farbe links daneben (#rrggbb);
                         damit urteilt z. B. `root? ^ja$ :: [ {ax} -lt {bx} ] && echo ja`
  esp <befehl>           Prüfgerät (tools/bios-fern: USB-Kamera, Tastatur, Maus, Bluetooth) am bedienenden PC: `esp U 1`, `esp BT T hallo`;
                         `esp J <bild>` legt ein Bild vor seine Linse (neben dem Ablauf oder ein `foto` dieses Laufs), `esp QR <text>` einen QR-Code
                         dieses Textes; `esp? <regex> :: <befehl>` fragt bis zu 30 s lang, bis die Antwort passt
  frage <text> [:: s]    den Helfer fragen (Super+H) und warten, bis er fertig ist oder das System fragt (900 s); das Blatt bleibt offen
  fertig [s]             ebenso weiter warten, nachdem das System gefragt hat      bild <text>   ins Blatt tippen und mit dem Bildschirm senden
  rand                   der Bildschirmrand leuchtete golden, solange er arbeitete, und jetzt nicht mehr
  gold x0 y0 x1 y1       in diesem Ausschnitt (Anteile 0..1) steht ein gefüllter goldener Knopf oder die Figur des Helfers
  wartegold x0 y0 x1 y1 [s]   bis dort einer steht (15 s); ohne Texterkennung, also schnell genug für eine Karte, die nach vier Sekunden geht
  goldklick <text>       auf den gefüllten goldenen Knopf in der Zeile dieses Textes klicken (seine Schrift liest die Texterkennung nicht sicher): Text und
                         Knopf stammen aus demselben Bild; `goldzeile <text>` urteilt nur, ob dort einer steht
  blaettere <text>       im Fenster vorn nach unten rollen, bis der Text da ist
  zusagen [s] [n]        solange der Helfer arbeitet (höchstens s Sekunden), jede Frage des Systems festhalten (Foto) und zusagen: mit Kennwort, wo eines
                         verlangt ist, sonst „Erlauben“; mehr als n Fragen (12) sind ein Fehler
  unterschreibe <ordner> die Modellpakete unter diesem Ordner des Geräts mit einem Wegwerfschlüssel unterschreiben; er steht danach in <ordner>/keys
  helfer? <regex>        seine Schritte seit der letzten Frage (Protokoll: `tool=… outcome=…`) und danach seine Antwort (Verlauf: `antwort <schlüssel>
                         <worte>`) müssen passen, je Zeile; `helfer! <regex>` dürfen nicht passen
  zuletzt <befehl>       als root am Ende des Abschnitts, auch wenn er abbricht: was er eingeschaltet oder angelegt hat, bleibt nicht liegen
  neu                    alle Apps beenden, Startmenü zu"""
import csv, difflib, io, json, os, re, shlex, subprocess, sys, tarfile, tempfile, time
Z, P = os.environ.get("GUI_ZIEL", "192.168.10.247"), os.environ.get("GUI_PORT", "2222")
KEY = os.path.expanduser(os.environ.get("GUI_KEY", "~/w4/sitzung_ed25519"))
AUS = os.environ.get("GUI_AUS", "/tmp/gui"); os.makedirs(AUS, exist_ok=True)
HEIM = "/data/ultar/entwickler-heim"
def ssh(ziel, port): return ["ssh", "-p", port, "-i", KEY, "-o", "IdentitiesOnly=yes", "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
       "-o", "ConnectTimeout=10", "-o", "ControlMaster=auto", "-o", "ControlPath=/tmp/gui-%C", "-o", "ControlPersist=120", f"root@{ziel}"]
ZIELE = {"a": (ssh(Z, P), "GUI_KENNWORT")}
if os.environ.get("GUI_PORT2"): ZIELE["b"] = (ssh(os.environ.get("GUI_ZIEL2") or Z, os.environ["GUI_PORT2"]), "GUI_KENNWORT2")
JETZT, MERK = ["a"], {}
def ziel(name):
    if name not in ZIELE: raise Fehler(f"kein Gerät {name} (GUI_PORT2 nicht gesetzt)")
    JETZT[0] = name; GR[:] = [0, 0]
class Fehler(Exception): pass
LOG = open(os.path.join(AUS, "protokoll.txt"), "a", encoding="utf-8")
def sag(*a):
    t = " ".join(str(x) for x in a); print(t, flush=True); LOG.write(t + "\n"); LOG.flush()
def roh(cmd, ein=None, zeit=60, bin=False):
    for v in range(3):
        try: r = subprocess.run(ZIELE[JETZT[0]][0] + [cmd], input=ein, capture_output=True, timeout=zeit)
        except subprocess.TimeoutExpired: r = None
        if r is not None and r.returncode != 255: break
        time.sleep(3)
    if r is None or r.returncode == 255: raise Fehler(f"keine Verbindung ({cmd[:40]})")
    return r.returncode, r.stdout if bin else r.stdout.decode("utf-8", "replace") + r.stderr.decode("utf-8", "replace")
def bef(cmd, **k):
    rc, o = roh(cmd, **k)
    if rc or o.startswith("fehler:"): raise Fehler(f"{cmd[:60]}: {o.strip()[:160]}")
    return o
NR = [0]
def root(cmd, zeit=120):
    NR[0] += 1; n = f"gui{os.getpid()}-{NR[0]}"; h = f"{HEIM}/auftrag"
    bef(f"cat > {h}/{n}.tmp; mv {h}/{n}.tmp {h}/{n}.sh", ein=("export ULTAR_BUS_SOCKET=/run/ultar/bus/system.sock\n" + cmd + "\n").encode())
    t = time.time()
    while time.time() - t < zeit:
        rc, o = roh(f"cat {h}/{n}.rc 2>/dev/null")
        if o.strip(): break
        time.sleep(0.4)
    else: raise Fehler(f"root: keine Antwort nach {zeit} s: {cmd[:60]}")
    _, aus = roh(f"cat {h}/{n}.txt 2>/dev/null; rm -f {h}/{n}.*")
    return int(re.sub(r"\D", "", o) or 1), aus
def lege(r):
    *was, o = r.split(); p = io.BytesIO(); wurzel = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
    with tarfile.open(fileobj=p, mode="w") as t:
        for w in was: t.add(os.path.join(wurzel, w), arcname=os.path.basename(w.rstrip("/")))
    bef(f"mkdir -p {HEIM}/{o} && tar -x -C {HEIM}/{o}", ein=p.getvalue())
GR = [0, 0]
def foto(name):
    a = bef("bildschirm").split(); w, h = (int(x) for x in a[1].split("x")); GR[:] = [w, h]
    rc, d = roh(f"cat {shlex.quote(a[0])}", bin=True)
    if name:
        with open(os.path.join(AUS, name + ".png"), "wb") as f: f.write(d)
    return d
LESER = [os.environ.get("GUI_LESEN", "geraet"), 0]   # wer liest; wie oft das Gerät hintereinander nicht antwortete
def geraet(male=40):
    for v in range(male):   # liest das Gerät gerade für eine App, ist seine Texterkennung kurz belegt; auf einem ausgelasteten Rechner läuft die Frist ab
        rc, o = roh("lesen")
        if not re.search("Busy|timed out", o): break
        time.sleep(0.5)
    if rc or o.startswith("fehler:"):   # „Failed“: Sperrbildschirm und Systemdialoge gibt es ihr nicht
        if "Failed" not in o: LESER[1] += 1; sag("   (Texterkennung des Geräts:", o.strip()[:80] + ")")
        return None
    LESER[1] = 0; tt = [l.split(None, 5) for l in o.splitlines()]
    return [(int(t[0]), int(t[1]), int(t[2]), int(t[3]), t[5]) for t in tt if len(t) == 6]
def zeilen():
    if LESER[0] != "tesseract" and LESER[1] < 3:
        z = geraet()
        if z is not None: return z
    return tesseract_zeilen(foto(None))
def knoepfe(bild, breit=4):   # gefüllte (goldene) Knöpfe: ihre dunkle Schrift übersieht tesseract im ganzen Bild; hier ihre Kästen
    k = bild.resize((bild.width // 8, bild.height // 8), 4); p = k.load()   # 4 = BOX, der Mittelwert
    offen = {(x, y) for x in range(k.width) for y in range(k.height) if p[x, y][0] > 125 and p[x, y][1] > 95 and p[x, y][0] - p[x, y][2] > 85}
    while offen:
        rand = [offen.pop()]; x0, y0 = x1, y1 = rand[0]
        while rand:
            x, y = rand.pop(); x0, y0, x1, y1 = min(x0, x), min(y0, y), max(x1, x), max(y1, y)
            for n in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if n in offen: offen.remove(n); rand.append(n)
        if breit < x1 - x0 < 200 and 1 < y1 - y0 < 9: yield x0 * 8 - 4, y0 * 8, x1 * 8 + 12, y1 * 8 + 12   # mit etwas Rand
def raender(bild):   # Knöpfe mit Rand: zwei gleich lange waagerechte Linien 28 bis 40 Punkte untereinander; der Rand verdirbt tesseract die Schrift darin
    from PIL import ImageChops
    g = ImageChops.lighter(ImageChops.lighter(*bild.split()[:2]), bild.split()[2]).point([int(v > 80) for v in range(256)]).tobytes(); w = bild.width
    lang = [[m.span() for m in re.finditer(rb"\x01{36,460}", g[y * w:(y + 1) * w])] for y in range(bild.height)]; fertig = []
    for y in range(bild.height - 40):
        for a, b in lang[y]:
            unten = next((y + h for h in range(28, 41) for c, d in lang[y + h] if abs(a - c) < 4 and abs(b - d) < 4), 0)
            if unten and not any(abs(a - c) < 9 and abs(b - d) < 9 for c, d in lang[y + 5]) and not any(abs(a - f[0]) < 12 and abs(y - f[1]) < 12 for f in fertig):
                fertig.append((a, y)); yield a - 3, y + 4, b + 3, unten - 3
def tesseract_zeilen(png):   # drei Blicke nebeneinander: normale Schrift, graue Schrift, einzelne Knöpfe (gefüllt oder mit Rand)
    from PIL import Image
    bild, laeufe, out = Image.open(io.BytesIO(png)).convert("RGB"), [], []; rot = bild.getchannel("R")
    gold = list(knoepfe(bild))[:6]; innen = [(k[0] + 12, k[1] + 8, k[2] - 10, k[3] - 6) for k in gold]   # mit Rand fehlt manchem die Schrift ganz, ohne ihn liest er sich eher falsch: beides
    for b, art, wie, x, y in [(rot, "0", "11", 0, 0), (bild.convert("L"), "1", "11", 0, 0)] + [(rot.crop(k), "0", "7", k[0], k[1]) for k in gold + innen + list(raender(bild))[:14]]:
        f = tempfile.TemporaryFile(); b.resize((b.width * 2, b.height * 2), Image.LANCZOS).save(f, "PNG", compress_level=1); f.seek(0)
        laeufe.append((x, y, subprocess.Popen(["tesseract", "-", "-", "--psm", wie, "-l", os.environ.get("GUI_SPRACHE", "eng"), "-c", "thresholding_method=" + art, "tsv"],
                                              stdin=f, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=dict(os.environ, OMP_THREAD_LIMIT="1"))))
    for dx, dy, l in laeufe:
        zl = {}
        for w in csv.DictReader(io.StringIO(l.communicate()[0].decode("utf-8", "replace")), delimiter="\t", quoting=csv.QUOTE_NONE):
            if (w.get("text") or "").strip() and float(w["conf"]) > (0 if dx else 20): zl.setdefault((w["block_num"], w["par_num"], w["line_num"]), []).append((int(w["left"]), int(w["top"]), int(w["width"]), int(w["height"]), w["text"].strip()))
        for ws in zl.values():
            x, y = min(w[0] for w in ws), min(w[1] for w in ws); r, u = max(w[0] + w[2] for w in ws), max(w[1] + w[3] for w in ws)
            z = (dx + x // 2, dy + y // 2, (r - x) // 2, (u - y) // 2, " ".join(w[4] for w in ws))
            if not any(abs(z[0] - o[0]) < 9 and abs(z[1] - o[1]) < 9 and norm(z[4]) == norm(o[4]) for o in out): out.append(z)
    return sorted(out, key=lambda z: (z[1] // 12, z[0]))
def norm(s): return "".join(c for c in s.lower().translate(UMLAUT) if c.isalnum())
UMLAUT = str.maketrans("äöüß", "aous")   # so liest sie tesseract
def suche(phrase, zl, grob=False):   # grob: ein, zwei Zeichen falsch gelesen
    ganz = phrase.startswith("="); p, out = norm(phrase).replace("ii", "u"), []; genug = 0.75 if p != "".join(c for c in phrase.lower() if c.isalnum()) else 0.84
    for x, y, b, h, t in zl:
        idx = [i for i, c in enumerate(t) if c.isalnum()]; n = "".join(norm(t[i]) for i in idx)
        while (k := n.find("ii")) >= 0: n = n[:k] + "u" + n[k + 2:]; del idx[k + 1]   # „ü“ liest tesseract oft als „ii“
        if ganz and (abs(len(n) - len(p)) > len(p) // 6 if grob else n != p): continue
        a = n.find(p) if p else -1
        if grob and a < 0 and len(p) >= 4:
            beste = max(((difflib.SequenceMatcher(None, p, n[i:i + len(p)]).ratio(), i) for i in range(max(1, len(n) - len(p) + 1))), default=(0, 0))
            a = beste[1] if beste[0] >= genug and len(n) >= len(p) - 1 else -1
        if a >= 0:
            i, j = idx[a], idx[min(a + len(p), len(idx)) - 1] + 1; l = max(len(t), 1)
            out.append((x + b * (i + j) / 2 / l, y + h / 2, t, b * (j - i) / l))
    out = [f for i, f in enumerate(out) if not any(abs(f[0] - o[0]) < 14 and abs(f[1] - o[1]) < 9 for o in out[:i])]   # zweimal gelesen, einmal da
    return sorted(out, key=lambda f: (round(f[1] / 12), f[0]))
GELESEN = [""]   # was `warte` und `da` zuletzt lasen: ein `merke` gleich dahinter liest nicht noch einmal (auf einem ausgelasteten Rechner 20 s)
def funde(phrase, zl=None, grob=True):
    a = zeilen() if zl is None else zl; f = suche(phrase, a)
    # was der eine nicht findet, liest der andere noch einmal: manchen Systemdialog lässt die Aufnahme des Geräts einfach aus
    b = None if f or zl is not None else geraet(2) if LESER[0] == "tesseract" else tesseract_zeilen(foto(None))
    if zl is None: GELESEN[0] = "\n".join(l[4] for l in a + (b or []))
    return f or suche(phrase, b or []) or (suche(phrase, a, True) or suche(phrase, b or [], True) if grob else [])
def warte(phrase, s=15, weg=False):
    t, frei, blick = time.time(), weg, 0
    while True:   # erst zweimal genau hinsehen: „Installiert“ steht schon da, während „Installieren“ noch kommt
        f = funde(phrase, grob=weg or blick > 1); blick += 1
        if bool(f) != weg: return f
        if not frei and time.time() - t > 4: bef("rollen 0.5 0.002 0"); frei = True   # der Zeiger steht vom letzten Klick vielleicht darauf
        if time.time() - t > s and blick > 2: raise Fehler(f"„{phrase}“ {'ist noch da' if weg else 'erschien nicht'} nach {s} s")
        time.sleep(0.5)
def punkt(arg):   # wo der n-te Fund steht, in Anteilen des Bildschirms
    m = re.match(r"(.*?)(?: #(-?\d+)| ~\w+)?(?: @(-?\d+),(-?\d+))?(?: >(0?\.\d+))?$", arg); ph, n = m[1], int(m[2] or 1)
    f = warte(ph, 12)
    if k := re.search(r" ~(\w+)", arg[len(ph):]):
        if k[1] + "y" not in MERK: raise Fehler(f"kein ort {k[1]}")
        x, y = (float(MERK[k[1] + a]) for a in "xy"); f = sorted(f, key=lambda o: (abs(o[1] - y) // 8, abs(o[0] - x)))
    n = len(f) + 1 + n if n < 0 else n
    if not 0 < n <= len(f): raise Fehler(f"„{ph}“ nur {len(f)}-mal da, gesucht #{n}")
    if not GR[0]: foto(None)
    return float(m[5]) if m[5] else (f[n - 1][0] + int(m[3] or 0)) / GR[0], (f[n - 1][1] + int(m[4] or 0)) / GR[1]
def klick(arg, art="links"): stelle(*punkt(arg), art)
def ziehe(r):
    if " => " in r:
        r, _, ms = r.partition(" :: "); a, _, b = r.partition(" => "); a, b = punkt(a), punkt(b); r = "%.5f %.5f %.5f %.5f " % (*a, *b) + (ms or "800")
    bef("wischen " + r); time.sleep(0.4)
def stelle(u, v, art="links"):
    c = f"tippen {u:.5f} {v:.5f}"
    if art == "rechts": c = f"rechtsklick {u:.5f} {v:.5f}"
    bef(c)
    if art == "doppel": bef(c)
    time.sleep(0.35)
def kennwort():
    with open(os.path.expanduser(os.environ[ZIELE[JETZT[0]][1]])) as f: pw = f.read().strip()
    rc, o = roh("text " + pw)
    if rc: raise Fehler("Kennwort nicht getippt")
    time.sleep(0.3); bef("taste enter")
WACH = ["privacy.lock.after", "power.screen_dim_after", "power.screen_off_after", "power.suspend_after_ac"]   # Sekunden, 0 = nie
WACHT = set()   # die Geräte, bei denen das schon gilt
def anmelden():   # gesperrt ist, solange das Gerät seinen eigenen Bildschirm nicht liest; die Eingabetaste führt von der Uhr zum Kennwortfeld
    for v in range(4):
        if "Failed" not in roh("lesen")[1]: break
        bef("taste esc"); time.sleep(0.5); bef("taste enter"); time.sleep(1.5); kennwort(); time.sleep(4)
    else: raise Fehler("nicht angemeldet")
    if JETZT[0] not in WACHT: root("".join(f"usettings set {k} 0; " for k in WACH) + "true"); WACHT.add(JETZT[0])
def esp(was, neben):
    hier = os.path.dirname(os.path.abspath(__file__)); pc = lambda p: subprocess.run(["wslpath", "-w", p], capture_output=True, text=True, check=True).stdout.strip()
    if was.startswith("QR "):
        subprocess.run([sys.executable, f"{hier}/../bios-fern/bild.py", "qr", was[3:], AUS + "/linse.jpg"], check=True); was = "J linse.jpg"
    if re.match(r"J \S*\D", was):
        b = next((p for p in (os.path.join(neben, was[2:]), os.path.join(AUS, was[2:])) if os.path.exists(p)), None)
        if not b: raise Fehler("kein Bild " + was[2:])
        if not b.endswith(".jpg"): subprocess.run([sys.executable, f"{hier}/../bios-fern/bild.py", "datei", b, AUS + "/linse.jpg"], check=True); b = AUS + "/linse.jpg"
        was = "J " + pc(b)
    c = ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", pc(f"{hier}/../bios-fern/esp.ps1"), was]
    try: r = subprocess.run(c, capture_output=True, stdin=subprocess.DEVNULL, timeout=40)
    except subprocess.TimeoutExpired: r = subprocess.run(c, capture_output=True, stdin=subprocess.DEVNULL, timeout=40)   # der Übergang vom WSL zu Windows hängt selten einmal
    o = r.stdout.decode("utf-8", "replace").split("\n")[0].strip(); sag("   esp " + was[:2] + o[o.find(" -> "):] if was[:2] == "J " else "   esp " + o)
    if r.returncode: raise Fehler("esp: " + o[-160:])
    return o
def neu():
    root("for a in $(ulaunch list | awk '$5 != \"service\" && $6 == \"running\" {print $1}'); do ulaunch stop $a; done; true"); bef("taste esc"); time.sleep(0.6)
FRAGE, RAND = ["", 0], []   # die letzte Frage und wann vor ihr zuletzt eine beantwortet war
def golden(png):   # die gefüllten Knöpfe und ob der rechte Rand leuchtet
    from PIL import Image
    b = Image.open(io.BytesIO(png)).convert("RGB"); r, _, bl = b.getpixel((b.width - 3, b.height // 2)); GR[:] = b.size
    return list(knoepfe(b, 2)), r - bl > 40
def steht(zl, *worte): return any(suche(w, zl) for w in worte)
def im_ausschnitt(kn, x0, y0, x1, y1): return any(x0 * GR[0] < (a + c) / 2 < x1 * GR[0] and y0 * GR[1] < (b + d) / 2 < y1 * GR[1] for a, b, c, d in kn)
def wartegold(x0, y0, x1, y1, s=15.0):
    t = time.time()
    while not im_ausschnitt(golden(foto(None))[0], x0, y0, x1, y1):
        if time.time() - t > s: raise Fehler(f"kein goldener Knopf nach {s:.0f} s")
        time.sleep(0.2)
    return time.time() - t
def goldknopf(phrase, s=15, klicken=True):   # der gefüllte goldene Knopf auf der Höhe dieses Textes, der nächste zuerst
    t = time.time()
    while True:
        png = foto(None); kn = golden(png)[0]
        nah = sorted((abs((a + c) / 2 - f[0]), a, b, c, d) for f in suche(phrase, tesseract_zeilen(png)) for a, b, c, d in kn if b - 8 <= f[1] <= d + 8)
        if nah:
            _, a, b, c, d = nah[0]
            if klicken: stelle((a + c) / 2 / GR[0], (b + d) / 2 / GR[1])
            return (a + c) // 2, (b + d) // 2
        if time.time() - t > s:
            if klicken: raise Fehler(f"kein goldener Knopf in der Zeile „{phrase}“")
            return None
        time.sleep(0.5)
def blaettere(phrase):
    for v in range(40):
        if suche(phrase, tesseract_zeilen(foto(None))): return v
        bef("rollen 0.6 0.6 6"); time.sleep(0.5)
    raise Fehler(f"„{phrase}“ kam beim Rollen nicht")
def unterschreibe(ordner):   # der private Teil bleibt auf diesem Rechner und ist danach weg; Form: ultar-modelpack, sign.rs
    import base64, hashlib
    with tempfile.TemporaryDirectory() as t:
        ssl = lambda *a: subprocess.run(["openssl", *a], check=True, capture_output=True).stdout
        ssl("genpkey", "-algorithm", "ed25519", "-out", f"{t}/k"); pub = ssl("pkey", "-in", f"{t}/k", "-pubout", "-outform", "DER")[-32:]
        c, n = f"mkdir -p {ordner}/keys && echo {pub.hex()} > {ordner}/keys/probe.ed25519", 0
        for z in root(f"find {ordner} -name '*.modelpack.toml' -exec sha256sum {{}} +")[1].splitlines():
            h, datei = z.split(None, 1); n += 1
            with open(f"{t}/m", "w") as f: f.write(f"ultar-modelpack-v1\n{h}\n")
            name = base64.b64encode(ssl("pkeyutl", "-sign", "-rawin", "-inkey", f"{t}/k", "-in", f"{t}/m")).decode()
            c += f" && printf '%s\\n%s' {hashlib.sha256(pub).hexdigest()[:16]} {name} > {shlex.quote(datei)}.sig"
        if not n or root(c)[0]: raise Fehler("nichts zu unterschreiben" if not n else "Unterschrift nicht abgelegt")
    return n
BLATT, FRAGT = ("Was ist auf dem Bildschirm", "Erst nach deiner Erlaubnis", "Inkognito"), ("Das System fragt dich", "=Erlauben", "=Bestätigen")
def fertig(s=900, nach=0):   # „Senden“ ist erst wieder golden, wenn die Antwort ganz da ist; ein Systemdialog schließt das Blatt, Super+H zeigt es wieder
    t = time.time(); RAND.clear()
    while time.time() - t < float(s):
        png = foto(None); zl = tesseract_zeilen(png); kn, hell = golden(png); RAND.append(hell)   # die Texterkennung des Geräts lässt die Blätter der Hülle aus
        if steht(zl, *FRAGT):   # die eben beantwortete Frage (`nach`) geht nicht sofort weg
            if time.time() - t >= nach: return time.time() - t
            time.sleep(1); continue
        if not steht(zl, *BLATT): bef("taste super+h"); time.sleep(1.5); continue
        if any(a < f[0] < c and b < f[1] < d for f in suche("Senden", zl) for a, b, c, d in kn) and ("\nantwort " in schritte() or time.time() - t > 25):
            return time.time() - t   # (die Antwort steht im Verlauf: gleich nach dem Senden ist der Knopf noch einen Augenblick golden)
        time.sleep(1)
    raise Fehler(f"der Helfer ist nach {s} s nicht fertig")
def zusagen(ab, r):
    s, _, n = r.partition(" "); ende = time.time() + float(s or 900); gefragt = 0
    while True:
        fertig(max(1, ende - time.time()), 20 if gefragt else 0)
        png = foto(f"{ab}-zusage{gefragt + 1}"); zl = tesseract_zeilen(png)
        if not steht(zl, *FRAGT): return gefragt
        gefragt += 1; sag(f"   gefragt {gefragt}: " + " / ".join(z[4] for z in zl if len(z[4]) > 12)[:300])
        if gefragt > int(n or 12): raise Fehler(f"mehr als {n or 12} Fragen")
        if steht(zl, "=Bestätigen"): kennwort()
        else: klick("=Erlauben")
def frage(r, taste="enter"):
    t, _, s = r.partition(" :: "); FRAGE[:] = [t, verlauf()[1].get("at", 0)]
    root("date +%s000 > /tmp/frage-seit")
    for v in range(4):   # Super+H schließt ein offenes Blatt, Esc hält eine laufende Anfrage an: nur öffnen, wenn keines da ist
        if steht(tesseract_zeilen(foto(None)), *BLATT): break
        bef("taste super+h"); time.sleep(1.5)
    else: raise Fehler("das Blatt des Helfers geht nicht auf")
    ruhig(); bef("taste strg+a"); bef("text " + t); time.sleep(0.3); bef("taste " + taste); time.sleep(2.5)
    return fertig(s or 900)
def ruhig(s=900):   # arbeitet er noch an der vorigen Frage, nimmt das Blatt keine neue an: „Senden“ ist so lange nicht golden
    t = time.time()
    while time.time() - t < s:
        png = foto(None); zl = tesseract_zeilen(png); kn, _ = golden(png)
        if steht(zl, *FRAGT): bef("taste esc")   # eine Frage des Systems, die zur vorigen gehört
        elif any(a < f[0] < c and b < f[1] < d for f in suche("Senden", zl) for a, b, c, d in kn): return
        time.sleep(1)
    raise Fehler("der Helfer arbeitet noch an der vorigen Frage")
def verlauf():   # sein Protokoll seit der letzten Frage und der jüngste Eintrag seines Verlaufs
    o = root("ulog query --service system.agentd --since \"$(cat /tmp/frage-seit)\" --limit 1000 | cut -f6-; echo; echo =VERLAUF=; "
             "cat \"$(ls -t /data/ultar/agentd/people/*/activity.json | head -n 1)\"")[1]
    o, _, v = o.partition("=VERLAUF="); v = v.strip()
    return o, ((json.loads(v)["entries"] if v.startswith("{") else []) or [{}])[-1]
def schritte():
    o, e = verlauf()
    if e and e["at"] != FRAGE[1] and e["request"].strip() == FRAGE[0].strip():
        o += f"\nantwort {e['said']['key']} " + " | ".join(str(w) for a in e["said"].get("args", []) for w in a.values()).replace("\n", " / ")
    return o
def merke(name, muster, cmd):
    t = time.time(); m = None if cmd else re.search(muster, GELESEN[0])
    while True:
        m = m or re.search(muster, root(cmd)[1] if cmd else "\n".join(l[4] for l in zeilen() + tesseract_zeilen(foto(None))))
        if m: MERK[name] = m[1].strip(); return
        if time.time() - t > 15: raise Fehler(f"{name}: nichts passt auf {muster}")
        time.sleep(1)
ZULETZT = []
def aufraeumen():   # die `zuletzt` des Abschnitts, jedes auf seinem Gerät; geht eines nicht, laufen die übrigen trotzdem
    da = sorted({g for g, _ in ZULETZT})
    while ZULETZT:
        g, c = ZULETZT.pop(0)
        try: ziel(g); sag(f"   zuletzt {c[:90]} -> rc {root(c, 120)[0]}")
        except Exception as e: sag(f"   zuletzt {c[:90]}: {e}")
    for g in da:   # eine Frage des Systems, die noch offen ist, läge über dem nächsten Abschnitt: Esc sagt Nein
        try:
            ziel(g)
            if steht(tesseract_zeilen(foto(None)), *FRAGT): bef("taste esc"); sag("   zuletzt: eine offene Frage des Systems verneint")
        except Exception as e: sag("   zuletzt:", e)
def lauf(datei, marken):
    try: abschnitte(datei, marken)
    finally: aufraeumen()   # auch bei Strg+C
def abschnitte(datei, marken):
    ab, erg = None, {}
    if marken and any(z.strip() == "anmelden" for z in open(datei, encoding="utf-8")):   # auch wenn der Abschnitt damit nicht dran ist
        for g in sorted(ZIELE, reverse=True): ziel(g); anmelden()
    for z in open(datei, encoding="utf-8"):
        z = z.rstrip("\n")
        if not z.strip() or z.lstrip().startswith("#"): continue
        if k := re.match("==(!?) (.*)", z):
            aufraeumen(); ab = k[2].split()[0]; aktiv = ab in marken or not marken and not k[1]
            if aktiv:
                erg.setdefault(ab, "OK"); sag(f"\n== {k[2]}  [{time.strftime('%H:%M:%S')}]")
                for g in sorted(ZIELE, reverse=True):
                    ziel(g)
                    try: neu()
                    except Fehler as e: sag(f"   neu ({g}):", e)
            tot = False; continue
        if not ab or not aktiv or tot: continue
        w, _, r = z.strip().partition(" "); GELESEN[0] = GELESEN[0] if w == "merke" else ""; r = re.sub(r"\{(\w+)\}", lambda m: MERK.get(m[1], m[0]), r)
        try:
            if w == "wenn":
                t, _, r = r.partition(" :: "); f = funde(t); sag(f"   wenn {t}: {'ja' if f else 'nein, ausgelassen'}"); w, _, r = r.partition(" ")
                if not f: continue
            if w == "gilt":
                t, _, r = r.partition(" :: "); w, _, r = r.partition(" "); a, _, b = t.partition(" = ")
                if a.strip() != b.strip(): sag(f"   gilt {t}: nein, ausgelassen"); continue
            if w in ("root", "root!", "root?"):
                muster = None
                if w == "root?": muster, _, r = r.partition(" :: ")
                rc, o = root(r, 600 if "sleep" in r or ".sh" in r else 120); o = o.strip()
                sag(f"   {w} {r[:90]} -> rc {rc}" + ("\n" + "\n".join("      " + l[:200] for l in o.splitlines()[-(90 if ".sh" in r else 12):]) if o else ""))
                if w == "root!" and rc: raise Fehler(f"rc {rc}: {r[:60]}")
                if muster and not re.search(muster, o): erg[ab] = "FEHLER"; sag(f"   FEHLER nicht gefunden: {muster}")
                elif muster: sag(f"   ok {muster}")
            elif w == "app":
                rc, o = root("ulaunch start " + r); sag(f"   app {r} -> {o.strip()[-120:]}")
                if rc: raise Fehler(f"start {r}: {o.strip()[-160:]}")
                time.sleep(1.5)
            elif w == "oeffne": sag("   " + bef("oeffne " + r).strip()[:120]); time.sleep(1.5)
            elif w in ("warte", "weg"):
                t, _, s = r.partition(" :: "); f = warte(t, float(s or 15), w == "weg"); sag(f"   {w} {t}: ja" + (f" ({f[0][2][:60]})" if f else ""))
            elif w in ("klick", "doppelklick", "rechts"): klick(r, {"klick": "links", "doppelklick": "doppel", "rechts": "rechts"}[w]); sag(f"   {w} {r}")
            elif w == "tippe": stelle(*(float(x) for x in r.split()))
            elif w == "ziehe": ziehe(r); sag(f"   ziehe {r}")
            elif w == "rolle": bef("rollen " + r); time.sleep(0.4)
            elif w == "taste": bef("taste " + r); time.sleep(0.35); sag(f"   taste {r}")
            elif w == "text": bef("text " + r); time.sleep(0.25); sag(f"   text {r}")
            elif w == "pause": time.sleep(float(r))
            elif w == "foto": foto(f"{ab}-{r}"); sag(f"   foto {ab}-{r}")
            elif w in ("da", "fehlt"):
                f = next((g for g in map(funde, r.split(" | ")) if g), []); gut = bool(f) == (w == "da"); sag(f"   {'ok' if gut else 'FEHLER'} {w}: {r}" + (f" ({f[0][2][:70]})" if f else ""))
                if not gut: erg[ab] = "FEHLER"
            elif w in ("frage", "bild"): sag(f"   {w} {r} -> {frage(r, 'enter' if w == 'frage' else 'super+shift+h'):.0f} s")
            elif w == "fertig": sag(f"   fertig nach {fertig(r or 900, 20):.0f} s")
            elif w in ("rand", "gold"):
                if w == "rand": time.sleep(1.5)
                kn, hell = golden(foto(None))
                gut = any(RAND) and not hell if w == "rand" else im_ausschnitt(kn, *(float(x) for x in r.split()))
                sag(f"   {'ok' if gut else 'FEHLER'} {w} {r}" + (f" (leuchtete auf {sum(RAND)} von {len(RAND)} Bildern, jetzt: {hell})" if w == "rand" else f" {kn}"))
                if not gut: erg[ab] = "FEHLER"
            elif w in ("helfer?", "helfer!"):
                o = schritte().strip(); gut = bool(re.search(r, o, re.M)) == (w == "helfer?")
                sag(f"   {'ok' if gut else 'FEHLER'} {w} {r}\n" + "\n".join("      " + l[:400] for l in o.splitlines()[-12:] if l.strip()))
                if not gut: erg[ab] = "FEHLER"
            elif w in ("goldklick", "goldzeile"):
                o = goldknopf(r, klicken=w == "goldklick"); sag(f"   {'FEHLER' if o is None else 'ok' if w == 'goldzeile' else ''} {w} {r} {o or ''}")
                if o is None: erg[ab] = "FEHLER"
            elif w == "wartegold": sag(f"   wartegold {r}: nach {wartegold(*(float(x) for x in r.split())):.1f} s")
            elif w == "blaettere": sag(f"   blaettere {r}: nach {blaettere(r)} Schritten")
            elif w == "zusagen": sag(f"   zusagen: {zusagen(ab, r)} Fragen, fertig")
            elif w == "unterschreibe": sag(f"   unterschreibe {r}: {unterschreibe(r)} Pakete")
            elif w == "lies": sag("\n".join("      " + l[4] for l in (tesseract_zeilen(foto(None)) if r == "bild" else zeilen())))
            elif w == "neu": neu()
            elif w == "zuletzt": ZULETZT.append((JETZT[0], r))
            elif w in ("esp", "esp?"):
                muster, _, b = r.partition(" :: ") if w == "esp?" else ("", "", r); ende = time.time() + 30
                while not (gut := re.search(muster, esp(b, os.path.dirname(os.path.abspath(datei))))) and time.time() < ende: time.sleep(2)
                if not gut: erg[ab] = "FEHLER"; sag(f"   FEHLER nicht gefunden: {muster}")
            elif w == "lege": lege(r); sag(f"   lege {r}")
            elif w == "ziel": ziel(r); sag(f"   ziel {r}")
            elif w == "merke":
                n, _, r = r.partition(" "); muster, _, c = r.partition(" :: "); merke(n, muster, c); sag(f"   merke {n} = {MERK[n][:120]}")
            elif w == "ort":
                n, _, r = r.partition(" "); x, y, t, b = warte(r)[0]; import PIL.Image as bild
                f = bild.open(io.BytesIO(foto(None))).convert("RGB").getpixel((max(0, round(x - b / 2) - 6), round(y)))
                w = {"x": round(x), "y": round(y), "b": round(b), "f": "#%02x%02x%02x" % f}; sag(f"   ort {n}: {w} ({t[:50]})")
                MERK.update({n + k: str(v) for k, v in w.items()})
            elif w == "anmelden": anmelden(); sag("   anmelden")
            elif w == "kennwort": kennwort(); time.sleep(0.8); sag("   kennwort")
            else: raise Fehler("unbekannter Schritt " + w)
        except (Fehler, ValueError, subprocess.SubprocessError) as e:
            erg[ab] = "ABBRUCH"; tot = True; sag(f"   ABBRUCH bei „{z.strip()[:80]}“: {e}")
            for g in ZIELE:
                try: ziel(g); foto(f"{ab}-ABBRUCH" + ("" if len(ZIELE) == 1 else "-" + g))
                except Exception as x: sag("   kein Foto:", x)
    aufraeumen()
    if WACH[-1] == "an": root("".join(f"usettings reset {k}; " for k in WACH[:-1]) + "true")
    sag("\n" + "\n".join(f"{v:8} {k}" for k, v in erg.items())); json.dump(erg, open(os.path.join(AUS, "ergebnis.json"), "w"))
    sag("GUI: " + ("ALLES OK" if all(v == "OK" for v in erg.values()) else "SIEHE OBEN") + f" ({len(erg)} Abschnitte)")
if __name__ == "__main__":
    if len(sys.argv) < 2: sys.exit(__doc__)
    lauf(sys.argv[1], [m for m in sys.argv[2:] if m])
