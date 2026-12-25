# Tafeln Welle 4, zweiter Teil des Bereichs Hülle (ober.py): Browser – Bibliothek und Tresor (11.8), Adresse im Heimnetz (2.10b), Kalender (11.14, 11.23a),
# Verlauf der Zwischenablage (11.14), eine App, die von selbst endet, die Leiste „Sichern unter“ (11.18). Jede Tafel ist gebaut, die Texte sind die der
# gebauten Oberfläche (ober.said). Die Tafeln stehen in ober.BOARDS; aufgerufen von entwuerfe.py.
import b14
import ober
from gen import *
from b3 import settings
from b7 import panel
from b8 import banner
from ober import begin_, board, done_, said, stack, value, W, H

ober.NEW.update({
    'browser.library.tab': ('Bookmarks or history (Ctrl+Shift+O, Ctrl+H).', '11.8'),
    'browser.library.search': ('Shows only pages with this in their name or address, while typing.', '11.8'),
    'browser.library.open': ('Opens the page here; with the middle button or Ctrl in a new tab.', '11.8'),
    'browser.library.more': ('Open in a new tab, copy address, rename (bookmark), delete; deleting can be undone.', '11.8'),
    'browser.library.span': ('The period “Delete” is about: the last hour, today, everything.', '11.8'),
    'browser.library.forget': ('Deletes the history of the chosen period.', '11.8'),
    'browser.library.close': ('Closes the library; the page is there again.', '11.8'),
    'browser.vault.user': ('The user name of the login for this page.', '11.8'),
    'browser.vault.password': ('The password; the eye shows it.', '11.8'),
    'browser.vault.make': ('Fills in a password of 20 characters.', '11.8'),
    'browser.vault.save': ('Writes the login into the vault (KeePass, KDBX 4); a file another program changed is not overwritten.', '11.8'),
    'browser.vault.cancel': ('Nothing is written.', '11.8'),
    'browser.vault.master': ('The master password of the new vault, twice; at least 12 characters.', '11.8'),
    'browser.vault.create': ('Makes the vault, a KeePass file kept by the browser.', '11.8'),
    'calendar.month': ('The month before or after.', '11.14'),
    'calendar.day': ('Shows this day and what comes after it; the arrow keys go from day to day.', '11.14'),
    'calendar.today': ('Back to today.', '11.14'),
    'calendar.new': ('Opens the form for a new event on the chosen day.', '11.14'),
    'calendar.files': ('Open a calendar file, or save all events as one (.ics).', '11.23a'),
    'calendar.event': ('Opens the event.', '11.14'),
    'calendar.event.edit': ('Opens the form; a repeating event first asks which ones are meant.', '11.14'),
    'calendar.event.remove': ('Deletes the event; “Undo” brings it back.', '11.14'),
    'calendar.event.export': ('Saves this event as a file (.ics).', '11.23a'),
    'calendar.event.close': ('Closes the event.', '11.14'),
    'calendar.which.one': ('Only this event of the series.', '11.14'),
    'calendar.which.all': ('All events of the series.', '11.14'),
    'calendar.which.cancel': ('Nothing is changed.', '11.14'),
    'calendar.form.field': ('Title, start, end, place, note; a wrong time says so below the field.', '11.14'),
    'calendar.form.all_day': ('The event has no times.', '11.14'),
    'calendar.form.repeat': ('Never, every day, week, two weeks, month, year; one from a file stays as it was.', '11.14'),
    'calendar.form.reminder': ('When the notification comes.', '11.14'),
    'calendar.form.save': ('Saves the event.', '11.14'),
    'calendar.form.cancel': ('Closes the form; what was typed asks first.', '11.14'),
    'calendar.file.take': ('Adds the events of the file, changes those that are there already, deletes those that were called off.', '11.23a'),
    'calendar.file.cancel': ('Nothing is added.', '11.23a'),
    'clipboard.entry': ('Puts this entry back into the clipboard and pastes it into the window behind.', '11.14'),
    'clipboard.pin': ('Keeps the entry when the history is cleared and over a restart of the session; again: lets it go.', '11.14'),
    'clipboard.forget': ('Deletes this entry.', '11.14'),
    'clipboard.clear': ('Deletes every entry that is not pinned.', '11.14'),
    'win.beside': ('This window fills the free half beside the docked one and has the keys; Escape or a click elsewhere leaves the half free.', '11.12'),
    'note.again': ('Opens the app again; the notice goes.', '11.12'),
    'files.pick.name': ('The name of the file to be saved; the end of the name is not marked.', '11.18'),
    'files.pick.save': ('Saves here; a file of this name asks “Replace?”.', '11.18'),
})


ober.NEW.update({
    'browser.settings.search': ('The search engine for words typed into the address field.', '2.10b'),
    'browser.settings.protection': ('Blocks ads and trackers on every page. Without a filter list it is off and locked, and the row says why.', '2.10b'),
    'browser.settings.tor': ('Pages go through Tor from the next start of the browser on.', '2.10b'),
    'browser.settings.clear': ('Clears the history.', '2.10b'),
    'browser.settings.close': ('Closes the settings.', '2.10b'),
    'browser.local.open': ('The system dialog asks once per address; then the page opens in this tab, through a way of its own that leads to this device alone.', '2.10b'),
    'browser.local.outside': ('Opens the address in a new tab, apart from the home network.', '2.10b'),
    'browser.refused.back': ('Back to the page before; without one, to the start page. There is no button that opens the page all the same.', '2.25'),
    'browser.local.address': ('Opens the device in the home network at its address, where the browser takes the certificate the device made itself.', '2.25'),
    'browser.page.protection': ('Blocks ads and trackers on this site; the page loads again.', '2.10b'),
    'browser.page.close': ('Closes the sheet of the page.', '2.10b'),
    'browser.local.keep': ('Whether this address of the home network opens without a question; off: it asks again after the browser was closed.', '2.10b'),
    'perm.once': ('System question: allows it this time. An address in the home network: until the browser is closed.', '2.10b'),
})


# ---------- Browser ----------
def browser(title, address, overlay='', instead='', shield='on', lock='secure', typing=True):
    """The browser's window with one tab and what lies over the page, or what stands instead of the page; shield: what the
    button of the tracking protection says (web.shield.…); lock: the icon before the address of a page; typing: the address
    has the keyboard while something stands instead of the page."""
    tab = (f'<div style="height: {tgt}; display: flex; align-items: center; border-radius: {r_ctl}; background: {t.surface}; border: {HAIR} solid {t.ctl}; box-sizing: border-box">'
           f'<button role="tab" aria-selected="true"{act("browser.tab", title)} style="height: 100%; padding: 0 {s3}; font-weight: {w6}">{tx(title)}</button>{ibtn(L("إغلاق علامة التبويب", "Close tab"), "close", "browser.tabclose")}</div>')
    tabs = f'<div role="tablist" aria-label="{L("علامات التبويب", "Tabs")}" style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s1}; padding: 0 {s2}; background: {t.raised}; border-bottom: {HAIR} solid {t.line}">{tab}{ibtn(L("علامة تبويب جديدة", "New tab"), "plus", "browser.newtab")}</div>'
    says, at_work = web('shield.' + shield), shield == 'on'
    protect = (f'<button{act("browser.shield", says)} aria-label="{says}" aria-haspopup="dialog" style="height: {tgt}; padding: 0 {s2}; border-radius: {r_ctl}; display: inline-flex; align-items: center; gap: {s1}; color: {t.ok if at_work else t.mute}">'
               f'{ic("block", True)}{ic("check" if at_work else "close", True)}</button>')
    bar = (f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s3}; border-bottom: {HAIR} solid {t.line}">'
           + ibtn(L('رجوع', 'Back'), 'back', 'browser.back') + ibtn(L('تقدّم', 'Forward'), 'forward', 'browser.forward', state='disabled') + ibtn(L('إعادة التحميل', 'Reload'), 'reload', 'browser.reload')
           + field(L('ابحث أو اكتب عنواناً', 'Search or enter address'), 'browser.address', value=address, icon=lock if not instead else 'search', show_label=False, direction='ltr', state='focus' if instead and typing else '')
           + protect + ibtn(L('التنزيلات', 'Downloads'), 'download', 'browser.downloads') + ibtn(L('قائمة المتصفح', 'Browser menu'), 'more', 'browser.menu') + '</div>')
    page = instead or f'<div aria-hidden="true" style="flex: 1; padding: {s6}; display: flex; flex-direction: column; gap: {s3}">' + ''.join(f'<div style="height: {s3}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in (40, 86, 78, 90, 52)) + '</div>'
    return appwindow('Ultar Browser', f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{tabs}{bar}{page}</div>', overlay=overlay)


def at_end(label, inner, width, full):
    """What the browser lays over its page at the end side: the library over the whole height, the vault below its button."""
    place = 'inset-block: 0; inset-inline-end: 0' if full else f'top: {g(26)}; inset-inline-end: {g(24)}'
    return (f'<section role="dialog" aria-label="{plain(label)}" style="position: absolute; {place}; z-index: 3; width: {g(width)}; padding: {s5}; box-sizing: border-box; border-radius: {r_card}; background: {t.surface}; '
            f'border: {HAIR} solid {t.line}; box-shadow: {t.shadow}; display: flex; flex-direction: column; gap: {s3}">{h2(label)}{inner}</section>')


def page_row(name, address):
    return (f'<div style="min-height: {ROW_MIN}; display: flex; align-items: center; gap: {s2}"><button{act("browser.library.open", name)} style="flex: 1; min-width: 0; padding: {s1} {s2}; text-align: start; border-radius: {r_ctl}">'
            f'<span style="display: block; font-weight: {w6}">{tx(name)}</span><span style="display: block; font-size: {f12}; color: {t.mute}">{ltr(address)}</span></button>{ibtn(web("library.row", name=name), "more", "browser.library.more")}</div>')


def web(key, **values):
    return said('web', 'web.' + key, **values)


@board('11.8')
def BrowserLibrary():
    begin_('BrowserLibrary')
    tab = lambda label, on: (f'<button role="tab" aria-selected="{"true" if on else "false"}"{act("browser.library.tab", label)} style="height: {tgt}; padding: 0 {s3}; border-bottom: {RING} solid {t.acctext if on else "transparent"}; '  # noqa: E731
                             f'font-weight: {w6 if on else w4}; color: {t.text if on else t.mute}">{label}</button>')
    tabs = f'<div role="tablist" aria-label="{web("library.title")}" style="display: flex; border-bottom: {HAIR} solid {t.line}">{tab("الإشارات", False)}{tab("السجل", True)}</div>'
    body = (tabs + f'<div>{searchbox(web("library.search"), "browser.library.search")}</div>' + sub(web('library.today')) + page_row('مكتبة المدينة', 'https://bibliothek.example/') + page_row('Ultar OS', 'https://code-craft.tech/ultar')
            + sub(web('library.yesterday')) + page_row('الطقس في حلب', 'https://wetter.example/aleppo') + sub(web('library.earlier')) + page_row('وصفات الشتاء', 'https://rezepte.example/winter') + '<div style="flex: 1"></div>'
            + ober.ends(select(web('library.span.hour'), web('library.span'), 'browser.library.span'), button(web('library.forget'), 'browser.library.forget', 'danger'), '<span style="flex: 1"></span>', button(L('إغلاق', 'Close'), 'browser.library.close')))
    done_('Ultar OS – ' + web('library.title'), browser('code-craft.tech', 'code-craft.tech', at_end(web('library.title'), body, 110, True)),
          'Browser, Bibliothek (Strg+H, Strg+Umschalt+O) · dunkel · Arabisch: Lesezeichen und Verlauf in einem Blatt am Ende des Fensters, Suche, Menü je Zeile, der Verlauf eines Zeitraums löschbar')


@board('11.8')
def BrowserVaultSave():
    begin_('BrowserVaultSave', 'light', False)
    inner = (sub('bank.example') + field(web('vault.user'), 'browser.vault.user', value='mona@post.example', direction='ltr', width='100%') + field(web('vault.password'), 'browser.vault.password', value='••••••••••••••••••••', kind='password', direction='ltr', width='100%')
             + button(web('vault.make'), 'browser.vault.make', height=tgt) + sub(web('vault.made')) + ober.ends(button(web('vault.cancel'), 'browser.vault.cancel', 'quiet'), button(web('vault.save'), 'browser.vault.save', 'primary')))
    done_('Ultar OS – save a login', browser('bank.example', 'https://bank.example/', at_end(web('vault.title'), inner, 100, False)),
          'Browser, Kennwörter: eine Anmeldung für diese Seite sichern · hell · Englisch: Name, Kennwort (auch erzeugt), geschrieben in den Tresor (KeePass); nur auf verschlüsselten Seiten')


@board('11.8')
def BrowserVaultNew():
    begin_('BrowserVaultNew')
    inner = (sub(web('vault.new.text')) + field(web('vault.master'), 'browser.vault.master', kind='password', direction='ltr', width='100%', state='focus') + field(web('vault.again'), 'browser.vault.master', kind='password', direction='ltr', width='100%', state='error', error=web('vault.err.differ'))
             + ober.ends(button(web('vault.cancel'), 'browser.vault.cancel', 'quiet'), button(web('vault.create'), 'browser.vault.create', 'primary')))
    done_('Ultar OS – ' + web('vault.new.title'), browser('bank.example', 'https://bank.example/', at_end(web('vault.new.title'), inner, 100, False)),
          'Browser, Kennwörter: neuer Tresor · dunkel · Arabisch: Hauptkennwort zweimal, was es bedeutet steht darüber, ein Fehler steht unter seinem Feld')


def start_page(line):
    """The browser's start page with what it says below the search field."""
    small = f'<div role="status" style="font-size: {f12}; color: {t.mute}; display: flex; align-items: center; gap: {s1}">{ic("block", True)}<span>{line}</span></div>'
    return (f'<div style="flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: {s5}"><div style="display: flex; align-items: center; gap: {s3}">{mark()}<span style="font-family: {FF_TITLE}; font-size: {f24}; font-weight: {w7}">{tx(web("title"))}</span></div>'
            f'{field(web("start.search"), "browser.address", hint=web("start.search"), icon="search", show_label=False, width=g(120))}{small}</div>')


@board('2.10b')
def BrowserNoFilter():
    begin_('BrowserNoFilter')
    done_('Ultar OS – ' + web('shield.missing'), browser(web('tab.new'), '', instead=start_page(web('start.missing')), shield='missing'),
          'Browser ohne Filterliste, Startseite · dunkel · Arabisch: Startseite und Schild sagen es, nichts verspricht einen Schutz; dasselbe Bild mit anderen Worten, solange eine neue Liste übersetzt wird oder der Schutz ausgeschaltet ist')


@board('2.10b')
def BrowserNoFilterSetting():
    begin_('BrowserNoFilterSetting', 'light', False)
    protection = web('settings.protection')
    rows = (row(web('settings.search'), '', select('DuckDuckGo', web('settings.search'), 'browser.settings.search'))
            + row(protection, web('protection.missing'), switch(False, protection, 'browser.settings.protection', state='disabled'))
            + row(web('settings.tor'), '', switch(False, web('settings.tor'), 'browser.settings.tor'), True))
    dlg = dialog(web('settings.title'), '', button(web('settings.clear'), 'browser.settings.clear') + button(web('settings.close'), 'browser.settings.close', 'primary'), live=card(rows), width=140)
    done_('Ultar OS – ' + web('protection.missing'), browser(web('tab.new'), '', dlg, instead=start_page(web('start.missing')), shield='missing'),
          'Browser ohne Filterliste, Einstellungen · hell · Englisch: der Schalter ist aus und gesperrt, darunter steht, warum; im Blatt einer Seite ebenso')


def not_opened(icon, why, actions=''):
    """What stands in place of a page that was not opened, and what can be done about it."""
    return f'<div role="status" style="flex: 1; display: flex; align-items: center; justify-content: center">{empty(icon, web("reader.failed"), web(why), actions)}</div>'


@board('2.10b')
def BrowserUnreachable():
    begin_('BrowserUnreachable')
    done_('Ultar OS – ' + web('reader.failed'), browser('gibtsnicht.example', 'https://gibtsnicht.example/', instead=not_opened('warning', 'refused.unreachable')),
          'Browser: eine Seite antwortet nicht oder ihr Name ist unbekannt · dunkel · Arabisch: das Fenster sagt es an ihrer Stelle, „Neu laden“ in der Leiste versucht es noch einmal')


@board('2.10b')
def BrowserRefused():
    begin_('BrowserRefused', 'light', False)
    says = not_opened('block', 'refused.device')
    done_('Ultar OS – ' + web('reader.failed'), browser('localhost', 'http://localhost:8096/', instead=says),
          'Browser: eine Adresse dieses Geräts (getippt, angeklickt oder als Weiterleitung) wird nie geöffnet · hell · Englisch: statt einer leeren Seite steht da, warum; die Adresse bleibt stehen und hat den Fokus')


@board('2.10b')
def BrowserLocalOffer():
    begin_('BrowserLocalOffer')
    says = not_opened('block', 'refused.home', button(web('refused.home.open'), 'browser.local.open'))
    done_('Ultar OS – ' + web('reader.failed'), browser('192.168.0.1', 'http://192.168.0.1/', instead=says),
          'Browser: eine Adresse im Heimnetz · dunkel · Arabisch: von selbst öffnet er sie nicht, der Knopf fragt im Systemdialog; hat eine Seite oder App die Adresse genannt, steht das da, und geöffnet wird nur die Startseite des Geräts')


def not_proven(title, why, actions=''):
    """What stands in place of a site whose certificate is not taken: why, and the way back as the first button."""
    says = empty('warning', title, why, button(web('back'), 'browser.refused.back', 'primary', state='focus') + actions)
    return f'<div role="status" style="flex: 1; display: flex; align-items: center; justify-content: center"><div style="width: {g(140)}; display: flex">{says}</div></div>'


@board('2.25')
def BrowserCertificate():
    begin_('BrowserCertificate')
    says = not_proven(web('cert.title'), web('cert.expired', until='01/12/2026', host='bank.example', today='25/12/2026'))
    done_('Ultar OS – ' + web('cert.title'), browser('bank.example', 'https://bank.example/', instead=says, typing=False),
          'Browser: das Zertifikat einer Seite wird nicht angenommen · dunkel · Arabisch: der Grund in Alltagssprache (abgelaufen, falscher Name, unbekannter Aussteller, zurückgezogen, fälschbar), „Zurück“ hat den Fokus; einen Weg an der Warnung vorbei gibt es nicht')


@board('2.25')
def BrowserCertificateClock():
    begin_('BrowserCertificateClock', 'light', False)
    says = not_proven(web('cert.clock.title'), web('cert.clock', today='01/01/1970', host='bank.example', **{'from': '01/12/2026'}))
    done_('Ultar OS – ' + web('cert.clock.title'), browser('bank.example', 'https://bank.example/', instead=says, typing=False),
          'Browser: die Uhr des Geräts steht vor dem Beginn des Zertifikats · hell · Englisch: nicht die Seite ist schuld; genannt sind beide Tage und wo man die Uhr stellt')


@board('2.25')
def BrowserCertificateHome():
    begin_('BrowserCertificateHome')
    says = not_proven(web('cert.title'), web('cert.device', address='192.168.0.1'), button(web('cert.address'), 'browser.local.address'))
    done_('Ultar OS – ' + web('cert.title'), browser('router.lan', 'https://router.lan/', instead=says, typing=False),
          'Browser: ein Gerät im Heimnetz, unter seinem Namen geöffnet · dunkel · Arabisch: sein selbst ausgestelltes Zertifikat gilt nur unter seiner Adresse, der zweite Knopf führt dorthin; zeigt es dort später ein anderes, steht das da und der Knopf fehlt')


@board('2.10b')
def BrowserLocalAsk():
    begin_('BrowserLocalAsk', 'light', False)
    title = said('desk', 'dialog.permission.title', app='Ultar Browser', what=said('desk', 'dialog.permission.local_network'))
    ask = dialog(title, said('desk', 'dialog.permission.local_site', arg0='192.168.0.1'),
                 button(said('desk', 'dialog.deny'), 'perm.deny') + button(said('desk', 'dialog.allow_once'), 'perm.once') + button(said('desk', 'dialog.allow_always'), 'perm.allow', 'primary'), width=140)
    says = not_opened('block', 'refused.home', button(web('refused.home.open'), 'browser.local.open', state='disabled'))
    done_('Ultar OS – home network', browser('192.168.0.1', 'http://192.168.0.1/', ask, instead=says),
          'Systemdialog · hell · Englisch: einmal je Adresse; nennt sie, sagt, wie weit die Antwort reicht und dass Seiten aus dem Internet auch danach nicht ins Heimnetz kommen; „Ablehnen“ hat den Fokus')


@board('2.10b')
def BrowserLocalPage():
    begin_('BrowserLocalPage')
    rows = (row(web('panel.site'), '', switch(True, web('panel.site'), 'browser.page.protection')) + row(web('panel.home'), '', switch(True, web('panel.home'), 'browser.local.keep'), True))
    line = f'<div style="display: flex; align-items: center; gap: {s1}">{ic("warning", True)}{sub(web("panel.insecure"))}</div>'
    sheet = at_end(web('panel.title'), sub('192.168.0.1') + rows + line + button(web('panel.close'), 'browser.page.close', 'quiet'), 88, False)
    done_('Ultar OS – ' + web('panel.title'), browser('192.168.0.1', 'http://192.168.0.1/', sheet, lock='search'),
          'Browser, Blatt einer Seite im Heimnetz · dunkel · Arabisch: „ohne Nachfrage öffnen“ lässt sich hier zurücknehmen; die Rechte der Seite wie bei jeder anderen (hier weggelassen)')


@board('2.10b')
def BrowserLocalOutside():
    begin_('BrowserLocalOutside', 'light', False)
    says = not_opened('block', 'refused.outside', button(web('library.new_tab'), 'browser.local.outside'))
    done_('Ultar OS – ' + web('reader.failed'), browser('hersteller.example', 'https://hersteller.example/', instead=says),
          'Browser: eine Seite aus dem Heimnetz führt hinaus · hell · Englisch: ihr Weg endet am Gerät; die Adresse öffnet sich in einem eigenen Tab, getrennt vom Heimnetz')


# ---------- Einstellungen › Datenschutz und Sicherheit: Anbieter von Zeitstempeln ohne TLS (Tafel SettingsTimeStamp: medien.py) ----------
@board('11.3')
def SettingsTimeStampPlain():
    begin_('SettingsTimeStampPlain', 'light', False)
    label = said('keys', 'settings.privacy.time_stamp.label')
    entry = f'<div style="width: {g(64)}">{field(label, "privacy.time_stamp", value="http://stamp.example/tsr", show_label=False, direction="ltr")}</div>'
    warns = f'<div style="padding: 0 {s4} {s3}">{hint("warn", said("settings", "app.settings.time_stamp.plain"), said("settings", "app.settings.time_stamp.plain.sub"))}</div>'
    done_('Ultar OS – ' + label, settings('shield', h1('Privacy and security') + card(row(label, said('keys', 'settings.privacy.time_stamp.desc'), entry, True) + warns)),
          'Einstellungen › Datenschutz und Sicherheit · hell · Englisch: eine Adresse mit http:// wird angenommen, darunter steht, was dann geschehen kann; mit https:// verschwindet der Hinweis')


# ---------- Kalender ----------
def cal(key, **values):
    return said('calendar', 'calendar.' + key, **values)


def month(chosen=22):
    """The month: November 2026, the week from Saturday (Arabic) or Monday."""
    name = L('تشرين الثاني 2026', 'November 2026')
    heads = ('س', 'ح', 'ن', 'ث', 'ر', 'خ', 'ج') if cx.rtl else ('Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun')
    first = 1 if cx.rtl else 6     # days of October before the first of November
    cells = ''.join(f'<div role="columnheader" style="height: {tgt}; display: flex; align-items: center; justify-content: center; font-size: {f12}; color: {t.mute}">{h}</div>' for h in heads)
    for i in range(35):
        n = i - first + 1
        now, day = 1 <= n <= 30, (n if 1 <= n <= 30 else (31 + n if n < 1 else n - 30))
        on, dot = now and n == chosen, now and n in (3, 12, 22, 24, 26)
        mark = f'<span style="position: absolute; bottom: {s1}; width: {s1}; height: {s1}; border-radius: {r_round}; background: {t.onacc if on else t.acctext}"></span>' if dot else ''
        cells += (f'<button role="gridcell"{act("calendar.day", str(day))} aria-label="{day}" aria-selected="{"true" if on else "false"}" style="position: relative; height: {touch}; border-radius: {r_ctl}; display: flex; align-items: center; justify-content: center; '
                  f'background: {t.acc if on else "transparent"}; color: {t.onacc if on else (t.text if now else t.mute)}; font-weight: {w7 if on else w4}">{day}{mark}</button>')
    head = (f'<div style="display: flex; align-items: center; gap: {s1}"><div style="flex: 1">{h2(name, f16)}{sub("جمادى الآخرة 1448 هـ") if cx.rtl else ""}</div>{ibtn(cal("prev"), "back", "calendar.month")}{ibtn(cal("next"), "forward", "calendar.month")}</div>')
    return f'<div style="width: {g(80)}; flex: none; display: flex; flex-direction: column; gap: {s3}">{head}<div role="grid" aria-label="{name}" style="display: grid; grid-template-columns: repeat(7, 1fr); gap: {s1}">{cells}</div><div>{button(cal("today"), "calendar.today", "quiet")}</div></div>'


def event(when, title, more=''):
    return (f'<button{act("calendar.event", title)} style="width: 100%; min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s4}; text-align: start; border-top: {HAIR} solid {t.line}">'
            f'<span style="width: {g(26)}; flex: none; color: {t.mute}">{tx(when)}</span><span style="flex: 1"><span style="display: block; font-weight: {w5}">{tx(title)}</span>{sub(more) if more else ""}</span></button>')


def day(title, *events):
    return card(f'<div style="padding: {s3} {s4}; font-weight: {w6}">{tx(title)}</div>' + ''.join(events))


def agenda():
    team, dentist = L('اجتماع فريق التصميم', 'Design team meeting'), L('موعد طبيب الأسنان', 'Dentist')
    span = lambda a, b: cal('from_to', **{'from': a, 'to': b})  # noqa: E731
    return (day(cal('today_is', date=L('الأحد 22 تشرين الثاني', 'Sunday, 22 November')), event(span('10:00', '11:00'), team, L('قاعة 2', 'Room 2')), event(span('17:30', '18:00'), dentist))
            + day(L('الثلاثاء 24 تشرين الثاني', 'Tuesday, 24 November'), event(cal('all_day'), L('عيد ميلاد منى', "Mona's birthday"))) + day(L('الخميس 26 تشرين الثاني', 'Thursday, 26 November'), event(span('9:30', '12:00'), L('ورشة', 'Workshop'))))


def calendar(overlay=''):
    head = f'<div style="display: flex; align-items: center; gap: {s2}"><div style="flex: 1">{h1(L("الأحد 22 تشرين الثاني", "Sunday, 22 November"))}</div>{button(cal("new"), "calendar.new", "primary", icon="plus")}{ibtn(cal("more"), "more", "calendar.files")}</div>'
    body = f'<main style="flex: 1; display: flex; gap: {s5}; padding: {s5}; box-sizing: border-box">{month()}<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: {s3}">{head}{agenda()}</div></main>'
    return appwindow(said('calendar', 'app.calendar.name'), body, overlay=overlay)


@board('11.14')
def Calendar():
    begin_('Calendar')
    done_('Ultar OS – ' + said('calendar', 'app.calendar.name'), calendar(), 'Kalender · dunkel · Arabisch: Monat (mit Hidschra-Monat und Woche nach der Region), daneben der gewählte Tag und was danach kommt; am Handy untereinander')


@board('11.14')
def CalendarEvent():
    begin_('CalendarEvent', 'light', False)
    live = stack(value(cal('repeats_until', how=cal('repeat.weekly'), day='18 December 2026')), f'<div>{cal("field.reminder")}: {cal("remind.minutes", count=15)}</div>', f'<div>{cal("field.place")}: Room 2</div>', gap=s2)
    dlg = dialog('Design team meeting', cal('span.day', **{'day': 'Sunday, 22 November', 'from': '10:00', 'to': '11:00'}),
                 button(cal('export'), 'calendar.event.export', 'quiet') + button(cal('remove'), 'calendar.event.remove', 'danger') + button(cal('edit'), 'calendar.event.edit') + button(cal('close'), 'calendar.event.close', 'primary'), live=live, width=140)
    done_('Ultar OS – Calendar: an event', calendar(dlg), 'Kalender, ein Termin · hell · Englisch: wann, wie oft, Erinnerung, Ort, Notiz; ändern, löschen (mit „Rückgängig“), als Datei sichern')


@board('11.14')
def CalendarSeries():
    begin_('CalendarSeries')
    title = 'اجتماع فريق التصميم'
    dlg = dialog(cal('which.remove'), cal('which.text', name=title, day='الأحد 22 تشرين الثاني'),
                 button(cal('cancel'), 'calendar.which.cancel') + button(cal('which.all'), 'calendar.which.all', 'danger') + button(cal('which.one'), 'calendar.which.one', 'danger'))
    done_('Ultar OS – ' + cal('which.remove'), calendar(dlg), 'Kalender, Serie löschen · dunkel · Arabisch: nur dieser Termin oder alle; dieselbe Frage beim Ändern')


@board('11.14')
def CalendarForm():
    begin_('CalendarForm', 'light', False)
    wide = lambda label, v='', **more: field(label, 'calendar.form.field', value=v, width='100%', **more)  # noqa: E731
    pair = lambda *parts: f'<div style="display: flex; gap: {s3}">' + ''.join(f'<div style="flex: 1">{p}</div>' for p in parts) + '</div>'  # noqa: E731
    named = lambda key, chosen, a: f'<div style="display: flex; flex-direction: column; gap: {s1}"><span style="font-size: {f12}; font-weight: {w5}">{cal(key)}</span>{select(chosen, cal(key), a)}</div>'  # noqa: E731
    live = stack(wide(cal('field.title'), 'Workshop', state='focus'), checkrow(cal('field.all_day'), 'calendar.form.all_day', False), pair(wide(cal('field.from'), '26.11.2026'), wide(cal('field.from_time'), '9:30')),
                 pair(wide(cal('field.to'), '26.11.2026'), wide(cal('field.to_time'), '8:00', state='error', error=cal('fault.end'))), pair(named('field.repeat', cal('repeat.never'), 'calendar.form.repeat'), named('field.reminder', cal('remind.hours', count=1), 'calendar.form.reminder')),
                 wide(cal('field.place')), wide(cal('field.note')), gap=s3)
    dlg = dialog(cal('form.new'), '', button(cal('cancel'), 'calendar.form.cancel') + button(cal('keep'), 'calendar.form.save', 'primary'), live=live, width=140)
    done_('Ultar OS – Calendar: new event', calendar(dlg), 'Kalender, neuer Termin · hell · Englisch: Titel, ganztägig, Beginn und Ende, Wiederholung, Erinnerung, Ort, Notiz; ein Ende vor dem Beginn sagt es unter dem Feld')


@board('11.23a')
def CalendarFile():
    begin_('CalendarFile')
    rows = ''.join(row(name, when, '', last) for name, when, last in (('ورشة', 'الخميس 26 تشرين الثاني، 9:30–12:00', False), ('عشاء الفريق', 'الجمعة 27 تشرين الثاني، 20:00', True)))
    live = stack(value(cal('file.from', name='leila@firma.example')), card(rows, label=cal('file.events')), hint('info', cal('file.cancelled', count=1)), gap=s3)
    dlg = dialog(cal('file.title', name='einladung.ics'), '', button(cal('cancel'), 'calendar.file.cancel') + button(cal('file.apply'), 'calendar.file.take', 'primary'), live=live, width=140)
    done_('Ultar OS – ' + cal('read'), calendar(dlg), 'Kalender, Datei .ics öffnen (auch eine Einladung aus „Dateien“ oder dem Browser) · dunkel · Arabisch: wer sie schickt, was darin steht, was abgesagt ist; erst „Übernehmen“ ändert den Kalender')


# ---------- 11.14: Verlauf der Zwischenablage ----------
def clip(icon, name, line, pinned=False):
    desk = lambda key, **v: said('desk', 'desk.clips.' + key, **v)  # noqa: E731
    pin = ibtn(desk('unpin' if pinned else 'pin', name=name), 'pin' if 'pin' in ICONS else 'star', 'clipboard.pin', active=pinned)
    return (f'<li style="min-height: {ROW_MIN}; display: flex; align-items: center; gap: {s2}"><button{act("clipboard.entry", name)} style="flex: 1; min-width: 0; padding: {s2}; text-align: start; border-radius: {r_ctl}; display: flex; align-items: center; gap: {s3}">'
            f'<span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span><span style="flex: 1; min-width: 0"><span style="display: block; font-weight: {w5}">{tx(name)}</span>{sub(line)}</span></button>{pin}{ibtn(desk("forget", name=name), "trash", "clipboard.forget")}</li>')


@board('11.14')
def ClipboardHistory():
    begin_('ClipboardHistory')
    desk = lambda key, **v: said('desk', 'desk.clips.' + key, **v)  # noqa: E731
    head = f'<div style="display: flex; align-items: center; gap: {s3}"><div style="flex: 1">{h2(desk("title"))}</div>{button(desk("clear"), "clipboard.clear", "quiet")}</div>'
    entries = clip('kind-text', 'العنوان: شارع النيل 12، حلب', '14:07') + clip('kind-image', desk('picture', width=1280, height=800), '13:52') + clip('kind-text', 'mona@post.example', desk('pinned_at', time='أمس'), True)
    window_ = window(40, 20, 200, 130, S()['editor'], f'<div style="flex: 1; padding: {s4}">{tx("رسالة إلى المكتب")}</div>')
    done_('Ultar OS – ' + desk('title'), window_ + sheet(desk('title'), head + f'<ul role="list" style="display: flex; flex-direction: column">{entries}</ul>', 96) + bottombar(running=(('editor', 1),), active='editor'),
          'Hülle, Verlauf der Zwischenablage (Super+V) · dunkel · Arabisch: was zuletzt kopiert wurde, Kennwörter nie; ein Eintrag wird ins Fenster dahinter eingefügt; anheften, löschen, leeren; in den Einstellungen abschaltbar')


# ---------- 11.12: die freie Hälfte neben einem angedockten Fenster ----------
@board('11.12')
def WindowBeside():
    begin_('WindowBeside', 'light', False)
    item = lambda icon, name, app: (f'<li><button{act("win.beside", name)} style="width: 100%; min-height: {ROW_MIN}; padding: {s1} {s2}; box-sizing: border-box; text-align: start; border-radius: {r_ctl}; display: flex; align-items: center; gap: {s3}">'  # noqa: E731
                                    f'<span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span><span style="flex: 1"><span style="display: block; font-weight: {w5}">{name}</span>{sub(app)}</span></button></li>')
    title = said('desk', 'desk.beside.title')
    rows = item('folder', 'Documents', 'Files') + item('browser', 'code-craft.tech', 'Browser') + item('gear', 'Appearance', 'Settings')
    ask = (f'<section role="dialog" aria-label="{title}" style="position: absolute; inset-inline-start: {g(222)}; top: {g(74)}; z-index: 3; width: {g(96)}; padding: {s4}; box-sizing: border-box; border-radius: {r_card}; background: {t.raised}; '
           f'border: {HAIR} solid {t.line}; box-shadow: {t.shadow}; display: flex; flex-direction: column; gap: {s4}">{h2(title)}<ul role="list" style="display: flex; flex-direction: column">{rows}</ul></section>')
    docked = window(0, 0, 180, 211, 'Letter to the office.txt', f'<div style="flex: 1; padding: {s4}">Dear Mona,</div>')
    done_('Ultar OS – ' + title, docked + ask + bottombar(running=(('editor', 1), ('files', 1), ('browser', 1), ('settings', 1)), active='editor'),
          'Hülle: ein Fenster ist an eine Hälfte angedockt (an den Rand gezogen oder Super+Pfeil), in der freien Hälfte stehen die anderen Fenster · hell · Englisch: ein Klick oder Eingabe füllt die Hälfte, Escape lässt sie frei; in den Einstellungen abschaltbar')


# ---------- eine App endet von selbst ----------
@board('11.12')
def AppFell():
    begin_('AppFell')
    says = lambda key, **v: said('launcher', 'launcher.fell.' + key, **v)  # noqa: E731
    now = L('الآن', 'now')

    def card(icon, app, title, why, again):
        name = says(title, arg0=app)
        return banner(icon, app, now, name, says(why + '.why'), button(says(again), 'note.again', 'primary', name=f'{name}: {says(again)}'))
    cards = card('browser', S()['browser'], 'crashed', 'crashed', 'again') + card('editor', S()['editor'], 'not_opened', 'ended', 'retry')
    stack_ = f'<ul role="list" aria-label="{L("إشعارات جديدة", "New notifications")}" style="position: absolute; top: {s4}; inset-inline-end: {s4}; z-index: 6; display: flex; flex-direction: column; gap: {s2}">{cards}</ul>'
    done_('Ultar OS – ' + says('crashed', arg0=S()['browser']), stack_ + bottombar(running=(('files', 1),)),
          'Hülle, Mitteilungen des Starters · dunkel · Arabisch: eine App ist abgestürzt, eine andere hat sich beendet, bevor ihr Fenster erschien; der Knopf öffnet sie wieder. Höchstens eine je App und Minute, keine bei gewolltem Ende')


# ---------- 11.18: „Sichern unter“ ----------
@board('11.18')
def FilesPickSave():
    begin_('FilesPickSave', 'light', False)
    pick = lambda key, **v: said('files', 'files.pick.' + key, **v)  # noqa: E731
    names = [('kind-folder', 'Contracts'), ('kind-text', 'Letter.docx'), ('kind-sheet', 'Budget.xlsx')]
    grid = ''.join(f'<div style="width: {g(28)}; padding: {s3}; display: flex; flex-direction: column; align-items: center; gap: {s2}; color: {t.mute}">{ic(i)}<span style="color: {t.text}">{n}</span></div>' for i, n in names)
    foot = (f'<div role="group" aria-label="{pick("title.save")}" style="padding: {s3} {s4}; background: {t.raised}; border-top: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s2}">'
            f'<div style="font-weight: {w6}">{pick("save", place="Documents")}</div>{sub(pick("for_save", app="Text editor"))}'
            f'<div style="display: flex; align-items: center; gap: {s2}">{field(pick("name"), "files.pick.name", value="Letter to the office.txt", show_label=False, state="focus")}{button(pick("cancel"), "files.pick.cancel")}{button(pick("save_here"), "files.pick.save", "primary")}</div></div>')
    body = f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column"><div style="flex: 1; padding: {s4}; display: flex; flex-wrap: wrap; align-content: flex-start; gap: {s2}">{grid}</div>{foot}</div>'
    done_('Ultar OS – ' + pick('title.save'), appwindow('Documents', body), 'Dateien als Dialog „Sichern unter“ · hell · Englisch: das Feld für den Namen und beide Knöpfe stehen in jeder Fensterbreite in einer Reihe unter dem Ordner')
