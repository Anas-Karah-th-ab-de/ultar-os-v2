# Tafeln Welle 4, Bereich Fenster (OFFEN-PLAN 2.19, 2.20, 25.12.2026): Ein Fenster, um das gerade niemand gebeten hat, geht
# hinter dem benutzten auf; die Leiste sagt es. Beide Tafeln sind gebaut (platform/ultar-desktop/src/view/bar.rs,
# platform/ultar-mobile/src/view/bars.rs, Zeichen: ultar-ui style::call_mark); „Entwurf Welle 4, Freigabe des Inhabers steht
# aus“ steht in jeder. Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py); aufgerufen von entwuerfe.py.
from gen import *
from b1 import desk_icons
from b8 import statusbar, screen, home_body, PW, PH

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'mobile.nav.recents': ('Shows the recent apps. The gold point on it: an app opened a window behind the one in use; it goes as soon as somebody turns to that window or closes it.', '2.20'),
    'mobile.nav.home': ('The home screen.', '2.20'),
    'mobile.nav.back': ('One step back in the app in front.', '2.20'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


def point():
    """The mark: a round gold point on the sign's top corner at the end, set off by a ring in the colour of its bar."""
    return (f'<span aria-hidden="true" style="position: absolute; top: 0; inset-inline-end: 0; width: {s2}; height: {s2}; border-radius: {r_round}; '
            f'background: {t.acctext}; border: {RING} solid {t.bar}"></span>')


def called(control, sign):
    """`control` with the mark on its `sign`."""
    assert control.count(sign) == 1
    return control.replace(sign, f'<span style="position: relative; display: inline-flex">{sign}{point()}</span>')


@board('2.19, 2.20')
def DesktopWaiting():
    begin_('DesktopWaiting')
    lines = ''.join(f'<div>{tx(s)}</div>' for s in ('اجتماع الأحد', 'الميزانية: تُراجع قبل نهاية الشهر', 'الموعد التالي بعد أسبوعين'))
    text = f'<div style="flex: 1; padding: {s4}; display: flex; flex-direction: column; gap: {s2}">{lines}</div>'
    bar = bottombar(running=(('editor', 1), ('browser', 1)), active='editor')
    sign = app_symbol('browser', SYMBOL)
    said = 'المتصفح (يعمل، وتنتظر نافذة جديدة)'   # desk.bar.waiting
    bar = called(bar, sign).replace(f'aria-label="{AR["browser"]} (يعمل)"', f'aria-label="{said}"')
    assert said in bar
    done_('Ultar OS – سطح المكتب: نافذة تنتظر', W, H, window(76, 24, 208, 132, 'محرر النصوص – محضر.txt', text, z=2) + desk_icons(6) + bar,
          'Desktop · dunkel · Arabisch: der Browser hat von selbst ein Fenster geöffnet, während jemand schreibt – es liegt hinter dem Editor und nimmt ihm nichts; seine Kachel trägt den goldenen Punkt, ein Klick holt es nach vorn')


@board('2.20')
def PhoneWaiting():
    begin_('PhoneWaiting')
    recent = called(ibtn('التطبيقات الأخيرة، تنتظر نافذة جديدة', 'workspaces', 'mobile.nav.recents', small=False, big=True), ic('workspaces'))
    nav = (f'<nav aria-label="التنقّل" style="position: absolute; inset-inline: 0; bottom: 0; height: {touch}; background: {t.bar}; display: flex; align-items: center; justify-content: space-between; padding: 0 {s3}; z-index: 4">'
           + recent + ibtn('الشاشة الرئيسية', 'home', 'mobile.nav.home', small=False, big=True) + ibtn('رجوع', 'back', 'mobile.nav.back', small=False, big=True) + '</nav>')
    done_('Ultar OS – الهاتف: نافذة تنتظر', PW, PH, statusbar() + screen(home_body()) + nav,
          'Kompakt · dunkel · Arabisch: mit Tasten statt Gesten trägt „Zuletzt benutzt“ den Punkt; das neue Fenster steht in der Übersicht, die App davor bleibt')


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
