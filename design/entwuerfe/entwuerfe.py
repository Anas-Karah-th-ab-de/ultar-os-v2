# Tafel-Entwürfe. Die am 21.12.2026 freigegebenen Tafeln sind umgesetzt und stehen in design/boards (b12 … b16).
# Tafel-Entwürfe für Zeilen von docs/OFFEN-PLAN.md, die auf eine Tafel warten (Auftrag des Inhabers 21.12.2026:
# „Du entwirfst Tafeln, ich gebe frei“). Gleiche Bausteine und Werte wie die freigegebenen Tafeln
# (design/boards/gen.py, design/tokens.toml, Stil „Ultar Klar“), aber getrennt abgelegt, bis sie umgesetzt sind.
# Ablauf der Umsetzung je Tafel: die Sitzung, die den Code baut, zieht die Tafel im selben Zweig nach design/boards
# (b12.py …), nimmt ihre Klicks in actions.py, docs/referenz/CLICKS.md und design/conformance/coverage.toml auf und nimmt
# sie hier heraus – so bleibt die Konformanz-CI grün.
#
# Aufruf:  python3 design/entwuerfe/entwuerfe.py      -> project/*.dc.html, boards-layout.json, KLICKS.md, index.html
#          python3 design/entwuerfe/vorschau.py       -> vorschau/*.png (Headless-Chrome, Schriften aus assets/fonts)
import json, os, re, sys, tempfile, glob
sys.dont_write_bytecode = True
DRAFTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(DRAFTS))
BOARDS = os.path.join(REPO, 'design', 'boards')
os.environ['ULTAR_TOKENS'] = os.path.join(REPO, 'design', 'tokens.toml')
sys.path.insert(0, BOARDS)
import gen
import actions as _actions
from icons import I as _ICONS
# The approved board scripts write their boards when imported: send that output to a throw-away folder.
gen.ROOT = tempfile.mkdtemp(prefix='ultar-entwurf-')
import b1, b3, b4, b5, b6, b7, b8, b9, b11, b12h, b14
from b2 import notif
OUT = os.path.join(DRAFTS, 'project')
gen.ROOT = OUT
os.makedirs(OUT, exist_ok=True)
for f in glob.glob(os.path.join(OUT, '*.dc.html')):
    os.remove(f)
from gen import *
from b3 import settings
from b5 import store_side
from b4 import frame
from b6 import phone, avatar
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, big, what, system_line, mtoast, mono, lead, peer
from b11 import helper, said
from b1 import item

APPROVED = set(_actions.ACTIONS)
FIRST = len(gen.order)
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# ---------- new actions of the drafts: name -> (what it does, row of OFFEN-PLAN) ----------
NEW = {
    'installer.repair.confirm': ('Repair: the disk name typed again confirms that the system is rewritten; the data partition and the partition table stay untouched.', 'P5.7'),
}
import medien as _medien   # Welle 4: Editor, Drucken, PDF, Bilder, Kamera, Texterkennung, Medien
import personen as _personen   # Welle 4: Abmelden, Benutzer wechseln, Anmelden (1.6)
import leistung as _leistung   # Welle 4: Aufgaben (Leistung), Startbildschirm eines niedrigen Telefons (11.22, 7.35)
import dateien as _dateien   # Welle 4: verschlüsselte Laufwerke, Datenträger, Packen, Freigaben, „Dateien“ am Handy
import verbund as _verbund   # Welle 4: Fernansicht, Weitermachen mit einem Entwurf, Anrufe am Rechner (6.4, 6.7, 6.8)
import netz as _netz   # Welle 4: Internet teilen (8.1)
import werkstatt as _werkstatt   # Welle 4: „wird gespeichert“, Rechtschreibung, gebaute Apps, Datensicherung (9.15, 11.13, 11.23)
import fenster as _fenster   # Welle 4: ein Fenster wartet hinter dem benutzten (2.19, 2.20)
import ayo as _ayo   # Welle 4: Helfer – Ringe, Vorschlag, Rand, Figur, Handy, Erlauben, fremde Stimme, Prüfmodus (5.2a … 5.16)
import texterkennung as _text   # Welle 4: „Text scannen“ in Dateien, PDF und Kamera, Textleiste der Bilder, Schwärzen (5.2b, 5.7)
import kamera as _kamera   # Welle 4: Kamera – Zoom, Selbstauslöser, mehrere Kameras, Codes (9.11)
import ober as _ober   # Welle 4: Einstellungen, Browser, Kalender, Zwischenablage (1.5, 1.6, 3.2c, 3.18, 5.8, 7.6a, 8.2, 11.x)
import ober_apps   # (trägt seine Tafeln in ober.BOARDS ein)
MODULES = (_medien, _personen, _leistung, _dateien, _verbund, _netz, _fenster, _ayo, _kamera, _text, _ober, _werkstatt)
WAVE4 = {n: m for m in MODULES for n in m.BOARDS}   # board -> its module
for _m in MODULES:
    assert not set(NEW) & set(_m.NEW), sorted(set(NEW) & set(_m.NEW))
    NEW.update(_m.NEW)
assert not set(NEW) & APPROVED, 'draft action already approved: %s' % sorted(set(NEW) & APPROVED)
for k, (text, rowno) in NEW.items():
    _actions.ACTIONS[k] = (text, 'TAF-1 %s' % rowno)

# ---------- new icons of the drafts (same 24 grid and stroke; not yet in ultar-ui) ----------
NEW_ICONS = {}
for k, (d, meaning) in NEW_ICONS.items():
    assert k not in _ICONS, k
    _ICONS[k] = dict(d=d, meaning=meaning, mirror=False)

META = {}   # board -> (OFFEN-PLAN rows, German description)
# Boards drafted after the owner's approval of 21.12.2026: shown as drafts until he approves them.
PENDING = {'InstallerRepair.dc.html'} | {n + '.dc.html' for n in WAVE4}
def status_of(n):
    if n[:-8] in WAVE4:
        return WAVE4[n[:-8]].STATUS + '; gebaut'
    return 'ENTWURF – Freigabe durch den Inhaber offen' if n in PENDING else 'freigegeben 21.12.2026, Umsetzung offen'
def draft(name, theme='dark', rtl=True):
    begin(name + '.dc.html', theme, rtl)
def done(title, w, h, body, rows, text):
    META[cx.name] = (rows, text)
    out(title, w, h, body, ('ENTWURF (Freigabe offen) · ' if cx.name in PENDING else 'FREIGEGEBEN (Inhaber 21.12.2026) · ') + text, len({m[0] for m in META.values()}))

def muted(s):
    return f'<span style="font-size: {f12}; color: {t.mute}">{tx(s)}</span>'
def label(s):
    """Small heading inside a side bar or a list."""
    return f'<div style="padding: {s2} {s3} {s1}; font-size: {f12}; font-weight: {w6}; color: {t.mute}">{tx(s)}</div>'
def hr():
    return f'<div aria-hidden="true" style="height: {HAIR}; flex: none; background: {t.line}; margin: {s1} 0"></div>'
def main_(inner, pad=None):
    return f'<main style="flex: 1; min-width: 0; padding: {pad or (s5 + " " + s6)}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main>'

# =====================================================================================================
# P5.7 – Installer: Ultar OS reparieren, Daten behalten (ENTWURF, Freigabe offen)
# =====================================================================================================
draft('InstallerRepair')
keep_rows = (row('يُعاد كتابته', 'قسم الإقلاع، النظام (A و B)، بيانات التحكّم بالإقلاع – من وسيط التثبيت', badge('جديد', 'info', 'update'), icon='update')
             + row('يبقى كما هو', 'بياناتك ultar-data كاملة (مشفّرة أو لا) وجدول الأقسام، دون أن يُقرأ منها شيء', badge('محفوظ', 'ok', 'check'), icon='secure')
             + row('بعد الإصلاح', 'تفتح بياناتك بشريحة الجهاز أو بعبارة المرور كما قبل · لا يمكن الرجوع إلى إصدار أقدم من المثبَّت', '', last=True, icon='info'))
modes = radiogroup('طريقة استخدام القرص', radiocard('إصلاح Ultar OS', 'يُكتب النظام من جديد، وتبقى بياناتك وحساباتك وإعداداتك.', True, 'installer.disk.mode', False,
                                                    f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge("وُجد Ultar OS 0.9.9 على هذا القرص", "ok", "check")}</span>')
                   + radiocard('استخدام القرص كاملاً', 'يُمحى كل ما على القرص، ومنه بياناتك على Ultar OS.', False, 'installer.disk.mode', False)
                   + radiocard('يدوي', 'الأقسام ونقاط الضمّ ونظام الملفات وقسم الإقلاع.', False, 'installer.disk.mode', False), True)
rdisk = card(cardhead('القرص', 'Samsung SSD 980 · 476 GB', select('Samsung SSD 980 · 476 GB', 'القرص', 'installer.disk.select')) + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s3}">' + modes + '</div>', grow=True)
rside = (f'<div style="width: {g(110)}; flex: none; display: flex; flex-direction: column; gap: {s3}">' + card(keep_rows)
         + card(f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">' + field('اكتب اسم القرص للتأكيد', 'installer.repair.confirm', value='Samsung SSD 980', hint='يُكتب كما يظهر أعلاه: «Samsung SSD 980»') + '</div>')
         + hint('warn', 'احتفظ بمفتاح الاستعادة', 'إذا لم تفتح الشريحة بياناتك بعد الإصلاح، تفتحها بمفتاح الاستعادة المؤلّف من 48 رقماً.') + '</div>')
done('تثبيت Ultar OS – القرص: إصلاح', 320, 200, frame(9, 'إصلاح Ultar OS', 'وُجد Ultar OS على هذا القرص. يمكنك إعادة كتابة النظام دون المساس ببياناتك.',
     f'<div style="display: flex; gap: {s4}; align-items: flex-start">{rdisk}{rside}</div>', sub('لن يُكتب شيء قبل تأكيدك في الملخّص.')),
     'P5.7', 'Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen)')

for _m in MODULES:
    _m.draw(draft, done)

# =====================================================================================================
# checks, layout, click list, index
# =====================================================================================================
import check as _check
NAMES = gen.order[FIRST:]
# The self-check of design/boards (check.py) lags behind gen.py in places (Arabic type offset, app symbol colours,
# icon size inside app symbols): the same findings appear on every approved board. Only findings that no approved
# board has count here.
BASELINE = set()
for n in gen.order[:FIRST]:
    b = gen.boards[n]
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(open(os.path.join(BOARDS, 'project', n), encoding='utf-8').read())
    BASELINE |= set(p.err)
TOKEN_COLOURS = {v.upper() for th in gen.TOK['theme'].values() for v in th.values() if isinstance(v, str)}
AR_SIZES = {v + gen.TOK['type']['arabic_offset'] for v in gen.TOK['type']['sizes']}
def lagging(m):
    c = re.match(r'colour (#[0-9A-F]{6}) not a token', m)
    f = re.match(r'font-size: (\d+)px is not derivable', m)
    return bool(c and c.group(1) in TOKEN_COLOURS) or bool(f and int(f.group(1)) in AR_SIZES)
ref = _check.skeleton(open(os.path.join(BOARDS, 'project', 'Main.dc.html'), encoding='utf-8').read())
fails = []
for n in NAMES:
    b = gen.boards[n]; s = open(os.path.join(OUT, n), encoding='utf-8').read()
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(s); p.close()
    if p.stack: p.e('unclosed tags: %s' % p.stack)
    if _check.skeleton(s) != ref: p.e('file skeleton differs from the approved boards')
    if p.clicks != len(gen.CLICKS[n]): p.e('click register (%d) and HTML (%d) differ' % (len(gen.CLICKS[n]), p.clicks))
    fails += ['%s: %s' % (n, m) for m in sorted(set(p.err) - BASELINE) if not lagging(m)]
src = open(os.path.abspath(__file__), encoding='utf-8').read()
for pat, what_ in ((r'\d\s*px', 'px literal'), (r'#[0-9A-Fa-f]{6}\b', 'hex colour'), (r'rgba?\(', 'rgb function'), (r'font-size: \d', 'font size literal')):
    for m in re.finditer(pat, src):
        fails.append('entwuerfe.py: %s: %s' % (what_, src[max(0, m.start() - 20):m.end() + 5].replace('\n', ' ')))
bad_ar = [w for w in _check.BANNED_AR for n in NAMES if gen.boards[n]['rtl'] and re.search(w, open(os.path.join(OUT, n), encoding='utf-8').read())]
fails += ['banned wording: %s' % w for w in bad_ar]

# mark every file as a draft (after the skeleton check): status in the <title> and a meta line
for n in NAMES:
    f = os.path.join(OUT, n); s = open(f, encoding='utf-8').read()
    rows_, text_ = META[n]
    if n in PENDING:
        wave4 = WAVE4[n[:-8]].STATUS if n[:-8] in WAVE4 else 'ENTWURF – Freigabe durch den Inhaber offen'
        s = s.replace('<title>', '<title>%s · ' % wave4, 1)
        s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="entwurf; freigabe durch den inhaber offen; OFFEN-PLAN %s">' % rows_, 1)
    else:
        s = s.replace('<title>', '<title>FREIGEGEBEN vom Inhaber 21.12.2026 · ', 1)
        s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="freigegeben vom Inhaber 21.12.2026; umsetzung offen; OFFEN-PLAN %s">' % rows_, 1)
    open(f, 'w', encoding='utf-8').write(s)

GAP_X, GAP_Y = 80, 120
layout = {}; y = 0
for r_ in sorted({gen.boards[n]['row'] for n in NAMES}):
    x = 0; hmax = 0
    for n in NAMES:
        b = gen.boards[n]
        if b['row'] != r_: continue
        layout[n] = dict(x=x, y=y, w=b['w'], h=b['h'], title=b['title']); x += b['w'] + GAP_X; hmax = max(hmax, b['h'])
    y += hmax + GAP_Y
json.dump(layout, open(os.path.join(DRAFTS, 'boards-layout.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)

lines = ['# Tafel-Entwürfe – Klickverzeichnis', '', '**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.', '',
         '**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),',
         'nimmt ihre Klicks in `design/boards/actions.py`, `docs/referenz/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.',
         'Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.', '',
         'Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).', '',
         'Status je Klick: **vorhanden** = Aktion steht schon in `docs/referenz/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).', '',
         '| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |', '|---|---|---|---|---|']
for n in NAMES:
    rows_, text_ = META[n]
    lines.append('| [%s](vorschau/%s.png) | %s | %s | %d | %s |' % (n[:-8], n[:-8], rows_, text_.replace('|', '/'), len(gen.CLICKS[n]), status_of(n)))
lines += ['', '## Neue Symbole (noch nicht in `ultar-ui`)', '', '| Name | Bedeutung | Pfad (24er Raster) |', '|---|---|---|']
lines += ['| `%s` | %s | `%s` |' % (k, m, d) for k, (d, m) in NEW_ICONS.items()]
total = 0
for n in NAMES:
    rows = gen.CLICKS[n]; total += len(rows)
    lines += ['', '## %s (%d)' % (n[:-8], len(rows)), '', '| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |', '|---|---|---|---|---|']
    for i, (lab, a) in enumerate(rows, 1):
        st = 'vorhanden' if a in APPROVED else ('NEU (%s, Definition im Entwurf, Freigabe offen)' if n in PENDING else 'NEU (%s, Definition freigegeben)') % NEW[a][1]
        lines.append('| %d | %s | `%s` | %s | %s |' % (i, lab.replace('|', '/'), a, _actions.ACTIONS[a][0].replace('|', '/'), st))
used_new = {a for n in NAMES for _, a in gen.CLICKS[n] if a in NEW}
assert used_new == set(NEW), 'draft actions defined but unused: %s' % sorted(set(NEW) - used_new)
lines.insert(6, '')
lines.insert(6, 'Gesamt: **%d Tafeln, %d klickbare Elemente**, davon %d neue Aktionen.' % (len(NAMES), total, len(NEW)))
open(os.path.join(DRAFTS, 'KLICKS.md'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')

warn = THEMES['dark'].warn
cards_ = ''.join(f'<figure><figcaption><b>{status_of(n) if n in PENDING else "FREIGEGEBEN vom Inhaber 21.12.2026"}</b> · <code>{n[:-8]}</code> · OFFEN-PLAN {META[n][0]}<br>{META[n][1]}</figcaption>'
                 f'<a href="project/{n}"><img loading="lazy" src="vorschau/{n[:-8]}.png" alt="{n[:-8]}"></a></figure>' for n in NAMES)
entwurf_ = ', %d als ENTWURF (Freigabe durch den Inhaber offen)' % len(PENDING) if PENDING else ''
open(os.path.join(DRAFTS, 'index.html'), 'w', encoding='utf-8').write(
    '<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Ultar OS – Tafeln (freigegeben 21.12.2026, Umsetzung offen)</title>'
    f'<style>body{{margin:0;padding:2em;font-family:"Noto Sans",sans-serif;background:{THEMES["dark"].ground};color:{THEMES["dark"].text}}}'
    f'figure{{margin:0 0 3em}}figcaption{{padding:.6em 1em;border-inline-start:.4em solid {warn};margin-bottom:.6em}}img{{max-width:100%;border:{HAIR} solid {THEMES["dark"].line}}}a{{color:{THEMES["dark"].accent_text if hasattr(THEMES["dark"], "accent_text") else THEMES["dark"].acctext}}}</style></head>'
    f'<body><h1>Ultar OS – Tafeln (freigegeben 21.12.2026)</h1><p>{len(NAMES)} Tafeln für blockierte Zeilen in <code>docs/OFFEN-PLAN.md</code>, {len(NAMES) - len(PENDING)} freigegeben vom Inhaber am 21.12.2026{entwurf_}; Umsetzung offen (Ablauf in <code>KLICKS.md</code>). Klick auf ein Bild öffnet die Tafel selbst; Klickverzeichnis: <code>KLICKS.md</code>.</p>{cards_}</body></html>')

for m in fails: print('FAIL', m)
print('entwuerfe: %d boards, %d clickable elements, %d new actions, %d new icons, %d failures' % (len(NAMES), total, len(NEW), len(NEW_ICONS), len(fails)))
sys.exit(1 if fails else 0)
