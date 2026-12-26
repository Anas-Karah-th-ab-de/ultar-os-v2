# Tafeln Welle 4, dritter Teil des Bereichs Hülle (ober.py): der Browser in einem schmalen Fenster – am Handy oder angedockt (Größenklasse
# „kompakt“, bis 599 Punkte; 2.10b). Jede Tafel ist gebaut, die Texte sind die der gebauten Oberfläche (ober.said). Die Tafeln stehen in
# ober.BOARDS; aufgerufen von entwuerfe.py.
import b14
import ober
from gen import *
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, PW, PH
from b9 import bottom_sheet
from ober import begin_, board, done_
from ober_apps import web

ober.NEW.update({
    'browser.tabs': ('Lists all tabs, when they do not all have room: a click shows one, the button at its end closes it, and the list stays.', '2.10b'),
    'browser.tabs.close': ('Closes the list; the page is there again.', '2.10b'),
})

SKELETON = (40, 86, 78, 90, 52, 84, 70, 60)


def sign(label, icon, a, state=''):
    """A button of the bars as large as a finger needs it."""
    return ibtn(label, icon, a, big=True, state=state)


def chip(name, shown, private=False):
    """A tab: a few letters of its name at least, its „Close“ in full."""
    label = web('tab.close', name=name)
    eye = f'<span style="display: inline-flex; flex: none">{ic("eye", True)}</span>' if private else ''
    return (f'<div style="height: {touch}; min-width: 0; display: flex; align-items: center; border-radius: {r_ctl}; background: {t.surface if shown else "transparent"}; border: {HAIR} solid {t.ctl if shown else "transparent"}; box-sizing: border-box">'
            f'<button role="tab" aria-selected="{"true" if shown else "false"}"{act("browser.tab", name)} style="height: 100%; min-width: 0; padding: 0 {s3}; display: inline-flex; align-items: center; gap: {s2}; font-weight: {w6 if shown else w4}">'
            f'{eye}<span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{tx(name)}</span></button>{sign(label, "close", "browser.tabclose")}</div>')


def strip(chips, count=0):
    """The tab strip; count: how many tabs there are when they do not all have room."""
    all_tabs = sign(web('tab.all', count=count), 'chevron-down', 'browser.tabs') if count else ''
    return (f'<div role="tablist" aria-label="{web("tabs")}" style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s1}; padding: 0 {s2}; background: {t.raised}; border-bottom: {HAIR} solid {t.line}">'
            f'{chips}{all_tabs}{sign(web("tab.new"), "plus", "browser.newtab")}</div>')


def address(value, marked=''):
    """The address field, as high as a finger needs it; marked: the person types in it, and the whole address, so wide, is marked."""
    one = field(web('address'), 'browser.address', value=value, hint=web('address'), icon='search', show_label=False, direction='ltr', state='focus' if marked else '', fit=True)
    if marked:
        one = one.replace('style="flex: 1; height: 100%"', f'style="flex: none; width: {marked}; height: {s5}; background: color-mix(in srgb, {t.acc} 33%, transparent)"')
    return one.replace(f'height: {tgt}; padding: 0 {s3}', f'height: {touch}; box-sizing: border-box; padding: 0 {s3}')


def toolbar(*parts):
    return f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s2}; border-bottom: {HAIR} solid {t.line}">{"".join(parts)}</div>'


def resting(site):
    """While nobody types: „Back“, the site alone, the menu."""
    return toolbar(sign(web('back'), 'back', 'browser.back'), address(site), sign(web('menu'), 'more', 'browser.menu'))


def page():
    lines = ''.join(f'<div style="height: {s3}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in SKELETON)
    return f'<div aria-hidden="true" style="flex: 1; padding: {s5} {s4}; display: flex; flex-direction: column; gap: {s3}">{lines}</div>'


def phone(bars, below, over=''):
    """The browser on a phone: its two bars and what stands below them."""
    body = f'<main style="position: absolute; inset-inline: 0; top: {s6}; bottom: {touch}; display: flex; flex-direction: column; overflow: hidden">{bars}{below}</main>'
    return statusbar() + body + gesturebar() + over


@board('2.10b')
def BrowserCompact():
    begin_('BrowserCompact')
    bars = strip(chip('مكتبة المدينة', True) + chip('الطقس في حلب', False)) + resting('bibliothek.example')
    done_('الهاتف – المتصفّح', phone(bars, page()),
          'Browser in einem schmalen Fenster (Handy, angedockt) · dunkel · Arabisch: das Adressfeld hat mindestens die halbe Breite und zeigt den Namen der Website; daneben nur „Zurück“ und das Menü, jedes Ziel 44 Punkte groß', w=PW, h=PH)


@board('2.10b')
def BrowserCompactTyping():
    begin_('BrowserCompactTyping', 'light', False)
    bars = strip(chip('City library', True) + chip('Weather in Aleppo', False)) + toolbar(address('https://library.example/opening-hours', g(68)))
    done_('Phone – type an address', phone(bars, page()),
          'Browser in einem schmalen Fenster · hell · Englisch: getippt wird in der ganzen Breite, die Adresse steht vollständig da und ist markiert; Eingabe, Esc, „Zurück“ oder ein Druck daneben, und die Knöpfe sind wieder da', w=PW, h=PH)


@board('2.10b')
def BrowserCompactMenu():
    begin_('BrowserCompactMenu')
    rows = (mitem(web('forward'), 'forward', disabled=True, chevrons=True, a='browser.forward') + mitem(web('reload'), 'reload', 'F5', chevrons=True, a='browser.reload') + msep()
            + mitem(web('menu.newtab'), 'plus', chevrons=True, a='browser.newtab') + mitem(web('menu.private'), 'eye', chevrons=True) + msep()
            + mitem(web('menu.history'), 'clock', sub=True, chevrons=True) + mitem(web('menu.bookmarks'), 'place-documents', sub=True, chevrons=True) + mitem(web('menu.downloads'), 'download', 'Ctrl+J', chevrons=True, a='browser.downloads') + msep()
            + mitem(web('menu.site'), 'shield', chevrons=True, a='browser.shield') + mitem(web('menu.passwords'), 'lock', chevrons=True) + mitem(web('menu.settings'), 'gear', chevrons=True))
    rows = rows.replace(f'height: {tgt}', f'height: {touch}')
    bars = strip(chip('مكتبة المدينة', True) + chip('الطقس في حلب', False)) + resting('bibliothek.example')
    done_('الهاتف – قائمة المتصفّح', phone(bars, page(), b14.popup_at(panel(rows, web('menu'), width=68), 32, 20)),
          'Browser in einem schmalen Fenster, Menü · dunkel · Arabisch: „Vorwärts“ und „Neu laden“ (während des Ladens „Laden abbrechen“) stehen oben im Menü, Downloads und der Schutz der Seite wie immer darin (hier ohne die Zeile „Zoom“)', w=PW, h=PH)


@board('2.10b')
def BrowserTabs():
    begin_('BrowserTabs', 'light', False)
    names = (('City library', False), ('Weather in Aleppo', False), ('Winter recipes for a small kitchen', True), ('Ultar OS', False), ('Bus timetable', False), ('Private tab', False))
    row_ = lambda n, name, shown: (f'<div style="min-height: {ROW_MIN}; display: flex; align-items: center; gap: {s2}; border-radius: {r_ctl}; background: {t.hover if shown else "transparent"}"><button{act("browser.tab", name)}{" aria-current=true" if shown else ""} style="flex: 1; min-width: 0; height: {touch}; '  # noqa: E731
                                   f'padding: 0 {s3}; display: flex; align-items: center; gap: {s2}; text-align: start; font-weight: {w6 if shown else w5}">{ic("eye", True) if n == 5 else ""}<span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{tx(name)}</span></button>{sign(web("tab.close", name=name), "close", "browser.tabclose")}</div>')
    rows = ''.join(row_(n, name, shown) for n, (name, shown) in enumerate(names))
    end = f'<div style="display: flex; justify-content: flex-end">{button(web("settings.close"), "browser.tabs.close", height=touch)}</div>'
    sheet = bottom_sheet(web('tab.all', count=6), h2(web('tab.all', count=6)) + f'<div>{rows}</div>' + end)
    bars = strip(chip('Winter recipes', True) + chip('Ultar OS', False), 6) + resting('recipes.example')
    done_('Phone – all tabs', phone(bars, page(), sheet),
          'Browser, alle Tabs (Knopf neben den Tabs, sobald nicht alle Platz haben) · hell · Englisch: ein Tipp zeigt den Tab, der Knopf am Ende der Zeile schließt ihn, die Liste bleibt offen; „Neuer Tab“ bleibt immer im Fenster', w=PW, h=PH)
