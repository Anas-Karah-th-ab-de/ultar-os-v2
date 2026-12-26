# Entwürfe: der Browser. Ein Zertifikat, das nicht angenommen wird (2.25), und der Browser in einem schmalen Fenster – am Handy oder
# angedockt (Größenklasse „kompakt“, bis 599 Punkte; 2.10b). Die Texte sind die der gebauten Oberfläche (words.py).
from actions import ACTIONS
from gen import *
import b14
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, PW, PH
from b9 import bottom_sheet
from b28 import W, H
from b29 import browser, web

board = boards_of(7)
ACTIONS.update({
    'browser.refused.back': ('Back to the page before; without one, to the start page. There is no button that opens the page all the same.', 'OFFEN-PLAN 2.25'),
    'browser.local.address': ('Opens the device in the home network at its address, where the browser takes the certificate the device made itself.', 'OFFEN-PLAN 2.25'),
    'browser.tabs': ('Lists all tabs, when they do not all have room: a click shows one, the button at its end closes it, and the list stays.', 'OFFEN-PLAN 2.10b'),
    'browser.tabs.close': ('Closes the list; the page is there again.', 'OFFEN-PLAN 2.10b'),
})


# ---------- 2.25: ein Zertifikat, das nicht angenommen wird ----------
def not_proven(title, why, actions=''):
    """What stands in place of a site whose certificate is not taken: why, and the way back as the first button."""
    says = empty('warning', title, why, button(web('back'), 'browser.refused.back', 'primary', state='focus') + actions)
    return f'<div role="status" style="flex: 1; display: flex; align-items: center; justify-content: center"><div style="width: {g(140)}; display: flex">{says}</div></div>'


@board('2.25')
def BrowserCertificate():
    begin_('BrowserCertificate')
    says = not_proven(web('cert.title'), web('cert.expired', until='01/12/2026', host='bank.example', today='25/12/2026'))
    done_('Ultar OS – ' + web('cert.title'), W, H, browser('bank.example', 'https://bank.example/', instead=says, typing=False),
          'Browser: das Zertifikat einer Seite wird nicht angenommen · dunkel · Arabisch: der Grund in Alltagssprache (abgelaufen, falscher Name, unbekannter Aussteller, zurückgezogen, fälschbar), „Zurück“ hat den Fokus; einen Weg an der Warnung vorbei gibt es nicht')


@board('2.25')
def BrowserCertificateClock():
    begin_('BrowserCertificateClock', 'light', False)
    says = not_proven(web('cert.clock.title'), web('cert.clock', today='01/01/1970', host='bank.example', **{'from': '01/12/2026'}))
    done_('Ultar OS – ' + web('cert.clock.title'), W, H, browser('bank.example', 'https://bank.example/', instead=says, typing=False),
          'Browser: die Uhr des Geräts steht vor dem Beginn des Zertifikats · hell · Englisch: nicht die Seite ist schuld; genannt sind beide Tage und wo man die Uhr stellt')


@board('2.25')
def BrowserCertificateHome():
    begin_('BrowserCertificateHome')
    says = not_proven(web('cert.title'), web('cert.device', address='192.168.0.1'), button(web('cert.address'), 'browser.local.address'))
    done_('Ultar OS – ' + web('cert.title'), W, H, browser('router.lan', 'https://router.lan/', instead=says, typing=False),
          'Browser: ein Gerät im Heimnetz, unter seinem Namen geöffnet · dunkel · Arabisch: sein selbst ausgestelltes Zertifikat gilt nur unter seiner Adresse, der zweite Knopf führt dorthin; zeigt es dort später ein anderes, steht das da und der Knopf fehlt')


# ---------- 2.10b: ein schmales Fenster ----------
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
    done_('الهاتف – المتصفّح', PW, PH, phone(bars, page()),
          'Browser in einem schmalen Fenster (Handy, angedockt) · dunkel · Arabisch: das Adressfeld hat mindestens die halbe Breite und zeigt den Namen der Website; daneben nur „Zurück“ und das Menü, jedes Ziel 44 Punkte groß')


@board('2.10b')
def BrowserCompactTyping():
    begin_('BrowserCompactTyping', 'light', False)
    bars = strip(chip('City library', True) + chip('Weather in Aleppo', False)) + toolbar(address('https://library.example/opening-hours', g(68)))
    done_('Phone – type an address', PW, PH, phone(bars, page()),
          'Browser in einem schmalen Fenster · hell · Englisch: getippt wird in der ganzen Breite, die Adresse steht vollständig da und ist markiert; Eingabe, Esc, „Zurück“ oder ein Druck daneben, und die Knöpfe sind wieder da')


@board('2.10b')
def BrowserCompactMenu():
    begin_('BrowserCompactMenu')
    rows = (mitem(web('forward'), 'forward', disabled=True, chevrons=True, a='browser.forward') + mitem(web('reload'), 'reload', 'F5', chevrons=True, a='browser.reload') + msep()
            + mitem(web('menu.newtab'), 'plus', chevrons=True, a='browser.newtab') + mitem(web('menu.private'), 'eye', chevrons=True) + msep()
            + mitem(web('menu.history'), 'clock', sub=True, chevrons=True) + mitem(web('menu.bookmarks'), 'place-documents', sub=True, chevrons=True) + mitem(web('menu.downloads'), 'download', 'Ctrl+J', chevrons=True, a='browser.downloads') + msep()
            + mitem(web('menu.site'), 'shield', chevrons=True, a='browser.shield') + mitem(web('menu.passwords'), 'lock', chevrons=True) + mitem(web('menu.settings'), 'gear', chevrons=True))
    rows = rows.replace(f'height: {tgt}', f'height: {touch}')
    bars = strip(chip('مكتبة المدينة', True) + chip('الطقس في حلب', False)) + resting('bibliothek.example')
    done_('الهاتف – قائمة المتصفّح', PW, PH, phone(bars, page(), b14.popup_at(panel(rows, web('menu'), width=68), 32, 20)),
          'Browser in einem schmalen Fenster, Menü · dunkel · Arabisch: „Vorwärts“ und „Neu laden“ (während des Ladens „Laden abbrechen“) stehen oben im Menü, Downloads und der Schutz der Seite wie immer darin (hier ohne die Zeile „Zoom“)')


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
    done_('Phone – all tabs', PW, PH, phone(bars, page(), sheet),
          'Browser, alle Tabs (Knopf neben den Tabs, sobald nicht alle Platz haben) · hell · Englisch: ein Tipp zeigt den Tab, der Knopf am Ende der Zeile schließt ihn, die Liste bleibt offen; „Neuer Tab“ bleibt immer im Fenster')
