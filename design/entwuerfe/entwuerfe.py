# Tafel-Entwürfe: was sie zeigen, ist gebaut; der Inhaber hat sie noch nicht freigegeben. Gleiche Bausteine und Werte wie die
# freigegebenen Tafeln (design/boards/gen.py, design/tokens.toml, Stil „Ultar Klar“), aber getrennt abgelegt.
#
# Gibt er eine frei, zieht sie um: ihre Funktion nach design/boards (b17.py …, Wort für Wort), ihre Aktionen nach actions.py,
# in design/conformance/coverage.toml der Tag der Freigabe. Danach build.py dort und dieses Skript hier laufen lassen.
#
# Aufruf:  python3 design/entwuerfe/entwuerfe.py      -> project/*.dc.html, boards-layout.json, KLICKS.md, index.html und ihr
#                                                        Abschnitt am Ende von docs/referenz/CLICKS.md
#          python3 design/entwuerfe/vorschau.py       -> vorschau/*.png (Headless-Chrome, Schriften aus assets/fonts)
import glob, json, os, re, sys, tempfile
sys.dont_write_bytecode = True
DRAFTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(DRAFTS))
os.environ['ULTAR_TOKENS'] = os.path.join(REPO, 'design', 'tokens.toml')
sys.path.insert(0, os.path.join(REPO, 'design', 'boards'))
import gen
from actions import ACTIONS
STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
OUT = os.path.join(DRAFTS, 'project')

# The scripts of the approved boards draw them when they are imported (the drafts use their pieces): into a folder nobody keeps.
with tempfile.TemporaryDirectory(prefix='ultar-entwurf-') as gen.ROOT:
    import b17, b18, b19, b20, b21, b23, b27, b28, b29
import words
words.KEPT.clear()   # a draft says what the built surface says today
APPROVED, FIRST = set(ACTIONS), len(gen.order)
gen.ROOT = OUT
os.makedirs(OUT, exist_ok=True)
for f in glob.glob(os.path.join(OUT, '*.dc.html')):
    os.remove(f)
import medien, dateien, texterkennung, werkstatt, leistung, ayo, browser, ton
NAMES = gen.order[FIRST:]

# ---------- checks: the ones of the approved boards ----------
import check
ref = check.skeleton(open(os.path.join(gen.HERE, 'project', 'Main.dc.html'), encoding='utf-8').read())
fails = []
for n in NAMES:
    b = gen.boards[n]; s = open(os.path.join(OUT, n), encoding='utf-8').read()
    p = check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(s); p.close()
    if p.stack: p.e('unclosed tags: %s' % p.stack)
    if check.skeleton(s) != ref: p.e('file skeleton differs from the approved boards')
    if p.clicks != len(gen.CLICKS[n]): p.e('click register (%d) and HTML (%d) differ' % (len(gen.CLICKS[n]), p.clicks))
    if b['rtl']: p.err += ['banned wording: %s' % w for w in check.BANNED_AR if re.search(w, s)]
    fails += ['%s: %s' % (n, m) for m in sorted(set(p.err))]
used = {a for n in NAMES for _, a in gen.CLICKS[n]}
NEW = set(ACTIONS) - APPROVED
assert NEW <= used, 'draft actions defined but unused: %s' % sorted(NEW - used)

# ---------- every file says that it is a draft (after the check of its skeleton) ----------
for n in NAMES:
    f = os.path.join(OUT, n); s = open(f, encoding='utf-8').read()
    s = s.replace('<title>', '<title>%s · ' % STATUS, 1)
    s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="entwurf; freigabe durch den inhaber offen; OFFEN-PLAN %s">' % gen.boards[n]['rows'], 1)
    open(f, 'w', encoding='utf-8').write(s)

# ---------- layout, click list, overview ----------
layout, y = {}, 0
for r in sorted({gen.boards[n]['row'] for n in NAMES}):
    x = 0; line = [n for n in NAMES if gen.boards[n]['row'] == r]
    for n in line:
        b = gen.boards[n]; layout[n] = dict(x=x, y=y, w=b['w'], h=b['h'], title=b['title']); x += b['w'] + 80
    y += max(gen.boards[n]['h'] for n in line) + 120
json.dump(layout, open(os.path.join(DRAFTS, 'boards-layout.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)

total = sum(len(gen.CLICKS[n]) for n in NAMES)
lines = ['# Tafel-Entwürfe – Klickverzeichnis', '', '**%d Tafeln, gebaut, die Freigabe durch den Inhaber steht aus** (freigegebene stehen in `design/boards`). Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.' % len(NAMES), '',
         '%d klickbare Elemente, davon %d neue Aktionen. **vorhanden** = Aktion einer freigegebenen Tafel; **NEU** = kommt mit der Freigabe nach `design/boards/actions.py`.' % (total, len(NEW)), '',
         'Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).', '',
         '| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks |', '|---|---|---|---|']
lines += ['| [%s](vorschau/%s.png) | %s | %s | %d |' % (n[:-8], n[:-8], gen.boards[n]['rows'], gen.boards[n]['text'].replace('|', '/'), len(gen.CLICKS[n])) for n in NAMES]
for n in NAMES:
    lines += ['', '## %s (%d)' % (n[:-8], len(gen.CLICKS[n])), '', '| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |', '|---|---|---|---|---|']
    lines += ['| %d | %s | `%s` | %s | %s |' % (i, label.replace('|', '/'), a, ACTIONS[a][0], 'NEU (%s)' % ACTIONS[a][1] if a in NEW else 'vorhanden') for i, (label, a) in enumerate(gen.CLICKS[n], 1)]
open(os.path.join(DRAFTS, 'KLICKS.md'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')

listed = ['<!-- drafts: written by design/entwuerfe/entwuerfe.py -->', '', 'Drafts: built, the approval of the owner is outstanding (`design/entwuerfe/`).', '']
for n in NAMES:
    listed += gen.click_section(n)
file = os.path.join(REPO, 'docs', 'referenz', 'CLICKS.md')
approved = open(file, encoding='utf-8').read().split('\n<!-- drafts: ')[0]
open(file, 'w', encoding='utf-8').write(approved + '\n' + '\n'.join(listed) + '<!-- drafts: end -->\n')

dark = gen.THEMES['dark']
cards = ''.join(f'<figure><figcaption><b>{STATUS}; gebaut</b> · <code>{n[:-8]}</code> · OFFEN-PLAN {gen.boards[n]["rows"]}<br>{gen.boards[n]["text"]} ({STATUS})</figcaption>'
                f'<a href="project/{n}"><img loading="lazy" src="vorschau/{n[:-8]}.png" alt="{n[:-8]}"></a></figure>' for n in NAMES)
open(os.path.join(DRAFTS, 'index.html'), 'w', encoding='utf-8').write(
    '<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Ultar OS – Tafel-Entwürfe</title>'
    f'<style>body{{margin:0;padding:2em;font-family:"Noto Sans",sans-serif;background:{dark.ground};color:{dark.text}}}'
    f'figure{{margin:0 0 3em}}figcaption{{padding:.6em 1em;border-inline-start:.4em solid {dark.warn};margin-bottom:.6em}}img{{max-width:100%;border:{gen.HAIR} solid {dark.line}}}a{{color:{dark.acctext}}}</style></head>'
    f'<body><h1>Ultar OS – Tafel-Entwürfe</h1><p>{len(NAMES)} Tafeln, gebaut; die Freigabe durch den Inhaber steht aus. Klick auf ein Bild öffnet die Tafel selbst; Klickverzeichnis: <code>KLICKS.md</code>.</p>{cards}</body></html>')

for m in fails: print('FAIL', m)
print('entwuerfe: %d boards, %d clickable elements, %d new actions, %d failures' % (len(NAMES), total, len(NEW), len(fails)))
sys.exit(1 if fails else 0)
