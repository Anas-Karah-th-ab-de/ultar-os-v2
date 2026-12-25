# Tafeln Welle 4, Bereich Kern und Dienste (Auftrag 24.12.2026): die Leistungsseite der Aufgaben-App mit Verlaufsgrafiken und
# der Startbildschirm eines niedrigen Telefons. Beide sind gebaut; „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in
# jeder. Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py); aufgerufen von entwuerfe.py.
from gen import *
from b7 import tab, tablist
from b8 import app_tile, sbox, statusbar, APPS9, PW, PH

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
MW = 240      # mittel (Fenster 960 breit)
LOW = 190     # ein Telefon von 360 x 760

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'mobile.page': ('Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction.', '7.35'),
    'mobile.recents': ('Opens the recent apps; a swipe up from the bottom edge does the same.', '7.35'),
    'mobile.back': ('One step back: closes the sheet or page on top; on the home screen it does nothing.', '7.35'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


def muted(s):
    return f'<span style="font-size: {f12}; color: {t.mute}">{tx(s)}</span>'


# ---------- 11.22 (d): Leistung in „Aufgaben“ ----------
def trace(row, sign, width, half):
    """One row of readings: the line and, lighter, the area down to the ground line. The newest is at the end side."""
    color = t.acctext if sign > 0 else t.info
    last = len(row) - 1
    at = lambda i: width * (last - i if cx.rtl else i) / last
    points = [f'{at(i):.0f} {half - sign * value * half:.0f}' for i, value in enumerate(row)]
    line = 'M' + ' L'.join(points)
    area = rgba(color, TOK['state']['pressed_overlay'])
    return f'<path d="{line} L{at(last):.0f} {half} L{at(0):.0f} {half}Z" fill="{area}" stroke="none"></path><path d="{line}" stroke="{color}"></path>'


def graph(said, width, upper, lower=None, top=''):
    """The last two minutes (ultar-ui `Graph`): one row rises from the ground line; a second one hangs from it and the ground
    line lies in the middle. `top`: the end of the scale, where it is not 100 %."""
    high = 64
    half = high // 2 if lower else high
    rules = ''.join(f'M0 {y}H{width}' for y in (16, 32, 48))
    rows = trace(upper, 1, width, half) + (trace(lower, -1, width, half) if lower else '')
    plot = (f'<svg aria-hidden="true" data-illus="history" width="{width}" height="{high}" viewBox="0 0 {width} {high}" fill="none" stroke="{t.line}" stroke-width="{STROKE}">'
            f'<path d="{rules}" stroke-width="{BORDER}"></path>{rows}</svg>')
    return (f'<div role="img" aria-label="{plain(said)}" style="padding: {s1}; border-radius: {r_ctl}; background: {t.ground}; border: {HAIR} solid {t.line}; display: flex; flex-direction: column; align-items: center">'
            + (f'<span style="align-self: flex-start">{muted(top)}</span>' if top else '') + plot + '</div>')


def meter(title, value, detail, shown='', more=''):
    head = f'<div style="display: flex; gap: {s2}"><span style="flex: 1">{tx(title)}</span><span>{tx(value)}</span></div>'
    return card(f'<div style="display: flex; flex-direction: column; gap: {s2}">{head}{shown}{muted(detail)}{more}</div>', pad=s4, grow=True, label=title)


def pc(value):
    """A share as the system writes it, an island in Arabic text."""
    return ltr(f'{value}٪') if cx.rtl else f'{value}%'


def cores(loads):
    one = lambda i, load: f'<div style="width: {g(23)}; display: flex; flex-direction: column; gap: {s1}">{muted(f"{tx(i)}: {pc(load)}")}{progress(f"{i}: {load}", float(load))}</div>'
    return f'<div style="display: flex; flex-wrap: wrap; gap: {s2}">' + ''.join(one(i, load) for i, load in enumerate(loads, 1)) + '</div>'


CPU = [.05, .06, .04, .05, .07, .12, .1, .08, .55, .6, .62, .58, .6, .57, .59, .55, .12, .1, .09, .08, .07, .06, .05, .07]
MEM = [.4, .4, .41, .41, .41, .42, .42, .42, .56, .56, .57, .57, .57, .56, .56, .44, .44, .44, .44, .44, .44, .44, .44, .44]
GPU = [.02, .02, .03, .02, .1, .12, .1, .28, .3, .34, .4, .42, .4, .38, .1, .06, .03, .02, .02, .03, .02, .02, .02, .02]
IN = [.3, .5, .42, .36, .55, .4, .34, .52, .46, .38, .58, .44, .36, .5, .42, .34, .56, .4, .38, .54, .44, .36, .5, .48]
OUT = [.1, .14, .08, .12, .16, .1, .08, .14, .1, .12, .16, .1, .08, .12, .1, .14, .16, .1, .08, .12, .14, .1, .12, .1]
READ = [0, 0, 0, 0, 0, 0, .1, .85, .2, .02, 0, 0, 0, 0, 0, 0, 0, .05, 0, 0, 0, 0, .06, .02]
WROTE = [0, 0, 0, .1, .2, .1, .16, .22, .12, .2, .14, .1, .18, .1, 0, 0, 0, 0, 0, 0, 0, .04, 0, 0]


def meters(width):
    """The cards in their order; `width`: of the graphs."""
    now = lambda value, most: L(f'الآن {pc(value)}، والأعلى في آخر دقيقتين {pc(most)}', f'Now {value}%, at most {most}% in the last two minutes')
    net = L('المستلَم 54.6 كيلوبايت/ث (أعلى) · المُرسَل 146.4 كيلوبايت/ث (أسفل)', 'Received 54.6 KB/s (above) · sent 146.4 KB/s (below)')
    disk = L('قراءة 1.2 ميغابايت/ث (أعلى) · كتابة 0.0 كيلوبايت/ث (أسفل)', 'Read 1.2 MB/s (above) · written 0.0 KB/s (below)')
    return [
        meter(L('المعالج', 'Processor'), pc('6.9'), L('عدد المعالجات: 8', '8 processors'), graph(now('6.9', '62.0'), width, CPU), cores(['78.0', '41.0', '4.0', '64.0', '27.0', '87.0', '50.0', '13.0'])),
        meter(L('الذاكرة', 'Memory'), pc('43.7'), L('7.0 غيغابايت مستخدمة من 16.0 غيغابايت', '7.0 GB of 16.0 GB in use'), graph(now('43.7', '57.0'), width, MEM)),
        meter(L('الرسوميات', 'Graphics'), pc('2.3'), L('312.0 ميغابايت في مخازن الرسوميات للبرامج', '312.0 MB in the graphics buffers of the programs'), graph(now('2.3', '42.0'), width, GPU)),
        meter(L('الشبكة eth0', 'Network eth0'), '', net, graph(net, width, IN, OUT, L('2.0 ميغابايت/ث', '2.0 MB/s'))),
        meter(L('القرص nvme0', 'Disk nvme0'), L('مشغول بنسبة ', '') + pc('12.2') + L('', ' busy'), disk, graph(disk, width, READ, WROTE, L('500.0 ميغابايت/ث', '500.0 MB/s'))),
        meter(L('مساحة التخزين: هذا الجهاز', 'Storage: This device'), '', L('300.0 غيغابايت متاحة من 512.0 غيغابايت', '300.0 GB free of 512.0 GB'), progress(L('مساحة التخزين', 'Storage'), 41)),
    ]


def views():
    names = [L('العمليات', 'Processes'), L('الأداء', 'Performance'), L('الخدمات', 'Services'), L('بدء التشغيل', 'Startup')]
    return tablist(''.join(tab(n, i == 1) for i, n in enumerate(names)), L('العروض', 'Views'))


@board('11.22')
def TasksPerformance():
    begin_('TasksPerformance')
    cards = meters(416)
    rows = ''.join(f'<div style="display: flex; gap: {s3}">{a}{b}</div>' for a, b in zip(cards[::2], cards[1::2]))
    page = f'<div style="padding: {s3}; display: flex; flex-direction: column; gap: {s3}">{rows}{muted("يعمل منذ 3 س 12 د")}</div>'
    done_('المهام', MW, 200, appwindow('المهام', f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{views()}{page}</div>'),
          'Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe')


@board('11.22')
def TasksPerformancePhone():
    begin_('TasksPerformancePhone', 'light', False)
    page = f'<div style="padding: {s3}; display: flex; flex-direction: column; gap: {s3}">{"".join(f'<div style="flex: none">{m}</div>' for m in meters(296)[:4])}</div>'
    done_('Tasks', PW, PH, f'<div style="position: absolute; inset: 0; overflow: hidden; display: flex; flex-direction: column; background: {t.ground}">{views()}{page}</div>',
          'Aufgaben, Leistung am Handy · hell · Englisch: die Karten untereinander, die Prozessoren in drei Spalten')


# ---------- 7.35 (g): Startbildschirm eines niedrigen Telefons ----------
def close_tile(icon, name):
    """An app in a lower cell: 80 instead of 96 points, closer around the same symbol, the name in one line."""
    wide, close = f'min-height: {g(24)}; padding: {s2} {s1}', f'height: {g(20)}; padding: 0; justify-content: center'
    tile = app_tile(icon, name, 'mobile.app')
    assert wide in tile
    one_line = 'text-align: center; max-width: 100%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis'
    return tile.replace(wide, close).replace(f'gap: {s2}', f'gap: {s1}').replace('text-align: center', one_line)


def four(cells):
    return f'<div style="flex: 1; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); align-content: start; gap: {s2}">{"".join(cells)}</div>'


def device_line(name, load):
    return f'<div style="display: flex; align-items: center; gap: {s2}"><span style="width: {s7}; font-size: {f12}; color: {t.mute}">{tx(name)}</span><span style="flex: 1">{progress(name, load)}</span></div>'


def home_cards():
    box = lambda inner: card(f'<div style="display: flex; flex-direction: column; gap: {s1}">{inner}</div>', pad=s3, grow=True)
    soon = box(muted('القادم') + f'<span style="font-weight: {w6}">{tx("لا شيء مخطط")}</span>' + muted('التقويم'))
    device = box(muted('الجهاز') + device_line('المعالج', 12) + device_line('الذاكرة', 44) + device_line('البطارية', 87))
    return f'<div style="display: flex; gap: {s2}">{soon}{device}</div>'


def pages(count, shown):
    """The page dots; the area that is pressed is as high as a control."""
    one = lambda i: (f'<button{act("mobile.page", f"الصفحة {i}")} aria-label="الصفحة {i}" style="height: {tgt}; min-width: {tgt}; padding: 0; display: inline-flex; align-items: center; justify-content: center; background: transparent; border: 0">'
                     f'<span style="width: {s4 if i == shown else s1}; height: {s1}; border-radius: {r_round}; background: {t.text if i == shown else t.mute}"></span></button>')
    return f'<div style="flex: 1; display: flex; justify-content: center">{"".join(one(i) for i in range(1, count + 1))}</div>'


def nav():
    keys = [('التطبيقات الأخيرة', 'workspaces', 'mobile.recents'), ('الشاشة الرئيسية', 'home', 'mobile.home'), ('رجوع', 'back', 'mobile.back')]
    return f'<div style="position: absolute; inset-inline: 0; bottom: 0; height: {touch}; display: flex; justify-content: space-between; background: {t.bar}">{"".join(ibtn(n, i, a, small=False, big=True) for n, i, a in keys)}</div>'


@board('7.35')
def CompactHomeLow():
    begin_('CompactHomeLow')
    app = {icon: name for icon, name, _ in APPS9}
    grid = ['folder', 'gear', 'editor', 'terminal', 'bag', 'browser', 'firefox', 'spark', 'phone', 'folder', 'gear', 'editor']
    when = f'<div style="text-align: end"><div style="font-family: {FF_MONO}; font-size: {f32}">{ltr("16:52")}</div>{muted("الأحد 22 تشرين الثاني · 12 جمادى الآخرة 1448")}</div>'
    head = f'<div style="display: flex; justify-content: space-between; align-items: flex-start">{mark()}{when}</div>'
    every = f'<div style="display: flex; align-items: center">{pages(2, 1)}{ibtn("كل التطبيقات", "grid", "mobile.apps", small=False, big=True)}</div>'
    favourites = f'<nav aria-label="المفضّلة" style="padding: {s1}; border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}">{four(close_tile(i, app[i]) for i in ("browser", "bag", "spark", "phone"))}</nav>'
    body = sbox('ابحث عن تطبيقات وملفات', 'mobile.search') + head + home_cards() + four(close_tile(i, app[i]) for i in grid) + every + favourites
    done_('Ultar OS – الهاتف', PW, LOW, statusbar() + f'<main style="position: absolute; inset-inline: 0; top: {s6}; bottom: {touch}; padding: {s2} {s4}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s2}">{body}</main>' + nav(),
          'Handy 360 × 760 · dunkel · Arabisch: eine volle Seite steht enger (Zellen 80, Abstände 8), damit drei Reihen und die Favoritenzeile über der Navigationsleiste Platz haben')


# ---------- Anschluss an entwuerfe.py ----------
def begin_(name, theme='dark', rtl=True):
    _hook['draft'](name, theme, rtl)


def done_(title, w, h, body, text):
    name = cx.name[:-8]
    _hook['done'](title, w, h, body, BOARDS[name][0], text + f' ({STATUS})')


_hook = {}


def draw(draft, done):
    _hook.update(draft=draft, done=done)
    for name, (_, f) in BOARDS.items():
        f()
        assert cx.name == name + '.dc.html', name
