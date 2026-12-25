# Tafeln Welle 4, Bereich Hülle, Einstellungen, Browser und Kalender (Auftrag 24.12.2026). Jede Tafel ist gebaut; „Entwurf
# Welle 4, Freigabe des Inhabers steht aus“ steht in jeder. Die Texte kommen aus den Sprachdateien der gebauten Oberfläche
# (`said`), damit Tafel und Programm dasselbe sagen. Bausteine und Werte wie die freigegebenen Tafeln (design/boards);
# aufgerufen von entwuerfe.py. Der zweite Teil (Browser, Kalender, Zwischenablage, Sichern) steht in ober_apps.py.
import os
import re
from gen import *
from b3 import settings
from b12h import crumbhead

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'settings.page.back': ('Back from a page inside an area to the area.', '7.6a'),
    'sharing.developer': ('Opens Sharing › Developer access.', '7.6a'),
    'sharing.key.add': ('Asks for a public key (one line); an administrator confirms its name and fingerprint in the system dialog.', '7.6a'),
    'sharing.key.remove': ('Removes this key after an administrator confirmed it; open sessions of the key end.', '7.6a'),
    'assistant.cloud.requests': ('The most requests a day with the person\'s own key; beyond it the service refuses.', '5.8'),
    'assistant.cloud.tokens': ('The most tokens a month with the person\'s own key; beyond it the service refuses.', '5.8'),
    'sound.app.output': ('Where this app is heard; an output that is unplugged stays in the list and the app plays at the chosen one meanwhile.', '8.2c'),
    'sound.call.output': ('Where calls are heard, apart from everything else.', '8.2c'),
    'sound.call.input': ('The microphone of calls; “Automatic” takes the one of the output for calls when it has one.', '8.2c'),
    'network.ipv6.fixed': ('Asks for a fixed IPv6 address, router and name servers of this wired interface.', '3.18'),
    'network.ipv6.auto': ('Back to the address the network gives.', '3.18'),
    'notifications.app': ('Opens the page of this app\'s notifications.', '11.12'),
    'notifications.app.set': ('Switches this one way of the app\'s notifications; “On” off switches the others off as well.', '11.12'),
    'network.rules': ('Opens Network › Rules per network.', '8.2b'),
    'network.rule.of': ('The network the rules below are for: what is connected or saved, the cable, VPN tunnels.', '8.2b'),
    'network.rule.role': ('Decided by the device, internet, only its own network, or a spare one.', '8.2b'),
    'network.rule.trust': ('Decided by the device, the person\'s own network, or a public one.', '8.2b'),
    'network.rule.metered': ('The network has a data limit: updates and large downloads wait.', '8.2b'),
    'network.rule.more': ('Asks for the rank among the networks and the names that are asked only here.', '8.2b'),
    'network.signin.cable': ('Opens the sign-in for the cable (802.1X).', '8.2b'),
    'network.signin.cable.remove': ('Forgets the sign-in for the cable.', '8.2b'),
    'network.signin.method': ('How the network checks the person; the fields below follow it.', '8.2b'),
    'network.signin.field': ('Name, password, name of the sign-in server, anonymous name; a wrong one says so below it.', '8.2b'),
    'network.signin.file': ('Opens Files to choose the certificate or the key.', '8.2b'),
    'network.signin.remember': ('Signs in again by itself at this Wi-Fi.', '8.2b'),
    'network.signin.ok': ('Connects, or saves the sign-in of the cable.', '8.2b'),
    'network.signin.cancel': ('Closes the dialog; nothing is kept.', '8.2b'),
    'network.vpn': ('Opens Network › VPN.', '8.2b'),
    'network.vpn.import': ('Opens Files to choose the tunnel\'s file (.conf); its key goes into the store of the VPN service.', '8.2b'),
    'network.vpn.switch': ('Switches this tunnel on (and another one off), or off.', '8.2b'),
    'network.vpn.remove': ('Asks “Remove the tunnel?” and deletes it together with its key.', '8.2b'),
    'apps.permission': ('Takes this permission back, or gives a permission back that was taken here.', '8.2b'),
    'apps.networks': ('On which networks the app may be: every one, only without a data limit, chosen ones, none.', '8.2b'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


# ---------- the texts of the built surface ----------
HOMES = {'settings': 'apps/ultar-settings', 'keys': 'system/core/ultar-settingsd', 'web': 'apps/ultar-web',
         'calendar': 'apps/ultar-calendar', 'desk': 'platform/ultar-desktop', 'files': 'apps/ultar-files',
         'launcher': 'system/core/ultar-bus/locales/launcher/'}  # (with a “/” at the end: the folder of the files itself)
_texts = {}


def texts(home, lang):
    """key -> text (or form -> text, for a number) of a language file."""
    if (home, lang) not in _texts:
        out_, forms = {}, None
        folder = HOMES[home] if HOMES[home].endswith('/') else HOMES[home] + '/locales'
        for line in open(os.path.join(REPO, folder, lang + '.ftl'), encoding='utf-8'):
            if forms is not None and (m := re.match(r'\s+\*?\[(\w+)\] (.*)', line)):
                forms[m.group(1)] = m.group(2).strip()
            elif m := re.match(r'([a-z][\w.-]*) = (.*)', line):
                forms = {} if m.group(2).endswith('->') else None
                out_[m.group(1)] = m.group(2).strip() if forms is None else forms
        _texts[home, lang] = out_
    return _texts[home, lang]


def form(forms, n):
    """The form of the number n (the numbers of the boards: 0 to 99)."""
    if cx.rtl:
        word = {0: 'zero', 1: 'one', 2: 'two'}.get(n) or ('few' if 3 <= n <= 10 else 'many')
    else:
        word = 'one' if n == 1 else 'other'
    return forms.get(str(n)) or forms.get(word) or forms['other']


def said(home, key, **values):
    """What the built surface says at `key`, in the language of the board."""
    text = texts(home, 'ar' if cx.rtl else 'en')[key]
    if isinstance(text, dict):
        text = form(text, values['count'])
    for name, value in values.items():
        text = re.sub(r'\{\s*\$?' + name + r'\s*\}', lambda _, value=value: str(value), text)
    assert '{' not in text, (key, text)
    return text


def st(key, **values):
    return said('settings', 'app.settings.' + key, **values)


# ---------- pieces ----------
def value(s):
    return f'<span style="color: {t.mute}">{tx(s)}</span>'


def ends(*parts):
    return f'<div style="display: flex; align-items: center; gap: {s2}">{"".join(parts)}</div>'


def stack(*parts, gap=None):
    return f'<div style="display: flex; flex-direction: column; gap: {gap or s4}">{"".join(parts)}</div>'


def head(title, text):
    return crumbhead(st('page.back'), 'settings.page.back', title, text)


def area(icon, *parts):
    return settings(icon, ''.join(parts))


def pick(title, text, chosen, a, last=False):
    return row(title, text, select(chosen, title, a), last)


def switch_of(key, a, on, last=False):
    """A row of the settings registry: its own label and description."""
    label = said('keys', f'settings.{key}.label')
    return row(label, said('keys', f'settings.{key}.desc'), switch(on, label, a), last)


# ---------- 7.6a: Freigaben › Entwicklerzugang ----------
KEYS = (('Laptop', 'SHA256:p1Yk0f0Qm7c8Yd3vTqk2Zr5sWl9nB4hXe6uJ0aGtRz8', False),
        ('ultar-image', 'SHA256:3hV9sKq0Lw2Xe7Rt5Yu8Io1Pa4Sd6Fg9Hj2Kl5Zx8Cv', True))


@board('7.6a')
def SettingsDeveloper():
    begin_('SettingsDeveloper')
    access = card(cardhead(st('developer.access'), st('developer.state.on', count=2))
                  + switch_of('sharing.ssh', 'sharing.developer', True) + switch_of('sharing.remote_control', 'sharing.developer', False, True))
    rows = ''
    for i, (name, print_, fixed) in enumerate(KEYS):
        end = badge(st('developer.key.fixed'), 'info', 'lock') if fixed else button(st('developer.key.remove'), 'sharing.key.remove', 'danger', name=st('developer.key.remove') + ': ' + name)
        rows += row(name, print_, end, i + 1 == len(KEYS))
    keys = card(cardhead(st('developer.keys'), st('developer.keys.sub'), button(st('developer.add'), 'sharing.key.add', 'primary', icon='plus')) + rows)
    done_('Ultar OS – ' + st('developer.title'), area('sharing', head(st('developer.title'), st('developer.sub')), access, keys, sub(st('developer.note'))),
          'Einstellungen › Freigaben › Entwicklerzugang · dunkel · Arabisch: Schalter, erlaubte Schlüssel mit Fingerabdruck; Hinzufügen und Entfernen bestätigt ein Verwalter im Systemdialog; der Sperrbildschirm zeigt den offenen Zugang')


# ---------- 5.8: Grenzen des Cloud-Modells ----------
@board('5.8')
def AssistantCloudLimits():
    begin_('AssistantCloudLimits', 'light', False)
    of = lambda used, most: st('cloud.limit.of', used=used, most=most)  # noqa: E731
    title = st('cloud.limit.choose')
    rows = (row(st('cloud.limit.requests'), of('500', '500'), select('500', st('cloud.limit.requests') + ', ' + title, 'assistant.cloud.requests'))
            + row(st('cloud.limit.tokens'), of('1,204,310', '5,000,000'), select('5,000,000', st('cloud.limit.tokens') + ', ' + title, 'assistant.cloud.tokens'))
            + row(st('cloud.limit.helper'), '', value('12'), True))
    done_('Ultar OS – cloud model: limits', area('spark', h1(said('keys', 'settings.panel.assistant') if 'settings.panel.assistant' in texts('keys', 'en') else 'Assistant'),
          hint('warn', st('cloud.limit.reached'), st('cloud.limit.reached.day')), card(cardhead('Cloud model') + rows)),
          'Einstellungen › Assistent, Karte „Cloud-Modell“ · hell · Englisch: Anfragen des Tages und Tokens des Monats mit eigener Grenze; darüber der Hinweis, wenn eine erreicht ist; der gekaufte Helfer-Schlüssel zählt für sich')


# ---------- 8.2c T2: Gerät je App und für Anrufe ----------
@board('8.2c')
def SettingsSoundRoutes():
    begin_('SettingsSoundRoutes')
    speakers, headset = L('مكبّرات الصوت', 'Speakers'), L('سمّاعة USB', 'USB headset')
    apps = ''
    for i, (icon, key, output, level) in enumerate((('media', 'media', speakers, 70), ('browser', 'browser', headset, 45))):
        name = st('app.' + key)
        apps += row(name, '', ends(slider(st('sound.apps.volume', app=name), level, 'sound.app.output', width=g(56)), select(output, st('sound.apps.output', app=name), 'sound.app.output')), i == 1, icon)
    calls = pick(st('sound.calls.output'), '', headset, 'sound.call.output') + pick(st('sound.calls.input'), st('sound.calls.input.sub'), st('sound.mic.auto'), 'sound.call.input', True)
    done_('Ultar OS – ' + st('sound.calls'), area('volume', h1(L('الصوت', 'Sound')), card(cardhead(st('sound.apps'), st('sound.apps.sub')) + apps), card(cardhead(st('sound.calls'), st('sound.calls.sub')) + calls)),
          'Einstellungen › Ton · dunkel · Arabisch: je App, die spielt, Lautstärke und Ausgang; für Anrufe eigener Ausgang und eigenes Mikrofon. Nur mit mehr als einem Gerät')


# ---------- 3.18: IPv6 ----------
@board('3.18')
def SettingsNetworkIpv6():
    begin_('SettingsNetworkIpv6', 'light', False)
    line = lambda name, text, right: row(name, text, value(right))  # noqa: E731
    body = (switch_of('network.ipv6', 'network.ipv6.auto', True) + line('eth0', st('net.ipv6.origin.auto'), '2001:db8:4:1:9c2e:51ff:fe0a:77b1')
            + line('eth0', st('net.ipv6.origin.link'), 'fe80::9c2e:51ff:fe0a:77b1') + line(st('status.net.gateway'), '', 'fe80::1') + line(st('status.net.dns'), '', '2001:db8:4::53')
            + row(st('net.ipv6.fixed', interface='eth0'), st('net.ipv6.fixed.off'), button(st('net.ipv4.edit'), 'network.ipv6.fixed'), True))
    done_('Ultar OS – Network: IPv6', area('network', h1('Network'), card(cardhead(st('net.ipv6'), st('net.ipv6.sub')) + body)),
          'Einstellungen › Netzwerk, Abschnitt IPv6 · hell · Englisch: Schalter (ab Werk aus), jede Adresse mit ihrer Herkunft, Router und Namensserver; je Kabelanschluss eine feste Adresse oder zurück auf automatisch')


# ---------- 1.5: Bildschirmleser ----------
READER = (('next', '↓ ↑'), ('ends', 'Home · End'), ('letter', '→ ←'), ('press', 'Enter'), ('read_on', 'A'), ('where', 'W'), ('again', 'R · B'), ('speed', 'Page ↑ · Page ↓'), ('help', 'H'), ('switch', 'Super + Alt + S'))


@board('1.5')
def SettingsScreenReader():
    begin_('SettingsScreenReader')
    rows = ''.join(row(st('reader.key.' + k), '', key(shown), i + 1 == len(READER)) for i, (k, shown) in enumerate(READER))
    top = card(cardhead(L('قارئ الشاشة', 'Screen reader')) + switch_of('accessibility.screen_reader', 'settings.area', True, True))
    done_('Ultar OS – ' + st('reader.keys'), area('access', h1(L('تسهيلات الاستخدام', 'Accessibility')), top, card(cardhead(st('reader.keys'), st('reader.keys.sub')) + rows)),
          'Einstellungen › Bedienungshilfen · dunkel · Arabisch: der Schalter und, solange er an ist, die Tasten des Bildschirmlesers; ohne Sprachausgabe steht darüber, dass nichts zu hören ist')


# ---------- 11.12: Benachrichtigungen je App ----------
@board('11.12')
def SettingsNotifyApps():
    begin_('SettingsNotifyApps', 'light', False)
    list_ = (('browser', 'on'), ('calendar', 'important'), ('files', 'list'), ('media', 'off'), ('store', 'silent'), ('phone', 'important'))
    rows = ''
    for i, (app, state) in enumerate(list_):
        name = st('app.' + app)
        rows += row(name, st('notify.state.' + state), ibtn(st('notify.open', app=name), 'forward', 'notifications.app'), i + 1 == len(list_))
    done_('Ultar OS – Notifications: apps', area('bell', h1('Notifications'), card(cardhead(st('notify.apps'), st('notify.apps.sub')) + rows)),
          'Einstellungen › Benachrichtigungen, Abschnitt „Apps“ · hell · Englisch: jede App mit einem Satz, wie ihre Benachrichtigungen ankommen')


@board('11.12')
def SettingsNotifyApp():
    begin_('SettingsNotifyApp')
    names = ('enabled', 'banner', 'sound', 'lock_screen', 'important')
    rows = ''
    for i, name in enumerate(names):
        label = said('keys', f'settings.notifications.app.{name}.label')
        off = name == 'lock_screen'
        text = st('notify.lock_off') if off else said('keys', f'settings.notifications.app.{name}.desc')
        rows += row(label, text, switch(name != 'important' and not off, label, 'notifications.app.set', 'disabled' if off else ''), i + 1 == len(names))
    done_('Ultar OS – ' + st('app.calendar'), area('bell', head(st('app.calendar'), st('notify.app.sub')), card(rows)),
          'Benachrichtigungen einer App · dunkel · Arabisch: erlaubt, sichtbar, mit Ton, am Sperrbildschirm, wichtig; was der Sperrbildschirm insgesamt nicht zeigt, ist hier gesperrt und sagt warum')


# ---------- 8.2b: Regeln je Netz, Anmeldung, VPN ----------
@board('8.2b')
def SettingsNetworkRules():
    begin_('SettingsNetworkRules')
    cable = st('net.name.cable', name='eth0')
    metered = st('net.rule.metered')
    rows = (pick(st('net.rules.of'), st('net.rules.of.sub'), cable, 'network.rule.of')
            + pick(st('net.role'), st('net.role.local.sub'), st('net.role.local'), 'network.rule.role') + pick(st('net.trust'), st('net.trust.home.sub'), st('net.trust.home'), 'network.rule.trust')
            + row(metered, st('net.rule.metered.sub'), switch(False, metered, 'network.rule.metered'))
            + row(st('net.more'), st('net.more.both', rank='100', names='firma.example'), button(st('net.change'), 'network.rule.more', name=st('net.more')), True))
    sign = row(st('signin.cable.state'), st('signin.cable.done', name='mona'), ends(button(st('signin.cable.remove'), 'network.signin.cable.remove', 'quiet'), button(st('net.change'), 'network.signin.cable', name=st('signin.cable'))), True)
    done_('Ultar OS – ' + st('net.rules'), area('network', head(st('net.rules'), st('net.rules.sub')), card(cardhead(cable) + rows), card(cardhead(st('signin.cable'), st('signin.cable.sub')) + sign)),
          'Einstellungen › Netzwerk › Regeln je Netz · dunkel · Arabisch: Aufgabe, Vertrauen, begrenztes Datenvolumen, Rang und Namen eines Netzes; bei einem Kabel die Anmeldung (802.1X)')


@board('8.2b')
def SettingsSignIn():
    begin_('SettingsSignIn', 'light', False)
    fields = ''.join(field(label, 'network.signin.field', value=v, kind=kind, direction='ltr', width='100%') for label, v, kind in (
        (st('signin.identity'), 'mona@firma.example', 'text'), (st('wifi.join.password'), '••••••••••••', 'password'), (st('signin.domain'), 'radius.firma.example', 'text'), (st('signin.outer'), '', 'text')))
    file = st('signin.authority')
    live = stack(select(st('signin.method.peap'), st('signin.method'), 'network.signin.method'), fields,
                 row(file, 'firma-ca.pem', button(st('signin.choose'), 'network.signin.file', name=st('signin.choose.name', what=file)), True),
                 checkrow(st('wifi.join.remember'), 'network.signin.remember', True, st('wifi.join.remember.sub')), gap=s3)
    dlg = dialog(st('signin.title'), st('signin.text', name='Firma'), button(st('cancel'), 'network.signin.cancel') + button(st('wifi.connect'), 'network.signin.ok', 'primary'), live=live)
    done_('Ultar OS – ' + st('signin.title'), settings('wifi', h1('Wi-Fi'), dlg),
          'Anmeldung an einem Firmennetz (802.1X) · hell · Englisch: Art der Anmeldung, die Felder dazu, das Zertifikat der Firma aus „Dateien“; dieselbe Frage für ein Kabel')


@board('8.2b')
def SettingsNetworkVpn():
    begin_('SettingsNetworkVpn')
    rows = ''
    tunnels = (('firma', st('net.vpn.up', name='firma'), True), ('zuhause', st('net.vpn.all', server='vpn.example:51820'), False))
    for i, (name, text, on) in enumerate(tunnels):
        rows += row(name, text, ends(switch(on, st('net.vpn.switch', name=name), 'network.vpn.switch'), button(st('net.vpn.remove'), 'network.vpn.remove', 'danger', name=st('net.vpn.remove.name', name=name))), i == 1)
    top = cardhead(st('net.vpn.tunnels'), st('net.vpn.tunnels.sub'), button(st('net.vpn.import'), 'network.vpn.import', 'primary', icon='plus'))
    done_('Ultar OS – VPN', area('network', head(st('net.vpn'), st('net.vpn.sub')), card(top + rows)),
          'Einstellungen › Netzwerk › VPN · dunkel · Arabisch: gespeicherte Tunnel (WireGuard) mit Zustand, einer zugleich; ein neuer kommt aus der Datei des Betreibers')


@board('8.2b')
def SettingsAppNetworks():
    begin_('SettingsAppNetworks', 'light', False)
    def app(name, line, chosen):
        control = ends(select(chosen, st('apps.networks.name', app=name), 'apps.networks'), switch(True, st('apps.permission.name', permission='network', app=name), 'apps.permission'))
        return card(cardhead(name) + row(said_permission('network'), line, control, True))
    done_('Ultar OS – Apps: networks', area('apps', h1('Apps'), app(st('app.browser'), '', st('apps.networks.any')), app(st('app.media'), st('apps.networks.line', names='Home'), st('apps.networks.only')), app(st('app.store'), '', st('apps.networks.unmetered'))),
          'Einstellungen › Apps, Zeile „Netz“ je App · hell · Englisch: jedes Netz, nur ohne Datengrenze, nur gewählte, keines; der Schalter daneben nimmt das Recht ganz')


@board('8.2b')
def SettingsNetworkMore():
    begin_('SettingsNetworkMore')
    entry = lambda title, text, state, a: card(cardhead(title, text) + row(state, '', ibtn(title, 'forward', a), True))  # noqa: E731
    done_('Ultar OS – ' + L('الشبكة', 'Network'), area('network', h1(L('الشبكة', 'Network')), entry(st('net.rules'), st('net.rules.entry.sub'), st('net.rules.count', count=2), 'network.rules'), entry(st('net.vpn'), st('net.vpn.entry.sub'), st('net.vpn.up', name='firma'), 'network.vpn')),
          'Einstellungen › Netzwerk, die beiden Einstiege · dunkel · Arabisch: „Regeln je Netz“ und „VPN“, jeder mit seinem Stand')


def said_permission(name):
    """The permission as the page of the apps names it."""
    all_ = texts('settings', 'ar' if cx.rtl else 'en')
    found = [k for k in all_ if k.startswith('app.settings.apps.') and k.endswith('.' + name)]
    return all_[found[0]] if found else L('الشبكة', 'Network')


# ---------- 3.2c: Apps im Hintergrund ----------
@board('3.2c')
def SettingsAppsRest():
    begin_('SettingsAppsRest')
    rows = (row(st('app.media'), st('apps.rest.throttled', times=14, count=14), badge(st('apps.rest.badge'), 'warn', 'warning')) + row(st('app.browser'), st('apps.rest.asleep'), '')
            + row(st('app.editor'), st('apps.rest.asleep'), '', True))
    done_('Ultar OS – ' + st('apps.rest'), area('apps', h1(L('التطبيقات', 'Apps')), card(cardhead(st('apps.rest'), st('apps.rest.sub')) + rows)),
          'Einstellungen › Apps, Abschnitt „Apps im Hintergrund“ · dunkel · Arabisch: wer still steht und wer zu oft aufwacht und deshalb Strom kostet')


# ---------- 1.6 (c): nicht gesichert ----------
@board('1.6')
def SettingsNotSaved():
    begin_('SettingsNotSaved', 'light', False)
    label = lambda key: said('keys', f'settings.appearance.{key}.label')  # noqa: E731
    rows = row(label('theme'), '', select('Light', label('theme'), 'settings.area')) + row(label('font_size'), '', select('Normal', label('font_size'), 'settings.area'), True)
    done_('Ultar OS – settings not saved', area('palette', hint('danger', st('unsaved'), st('unsaved.sub')), h1('Appearance'), card(rows)),
          'Jede Seite der Einstellungen, solange der Dienst eine Änderung nicht auf die Platte bringt · hell · Englisch: die Änderung gilt, geht aber beim Neustart verloren')


# ---------- Anschluss an entwuerfe.py ----------
def begin_(name, theme='dark', rtl=True):
    _hook['draft'](name, theme, rtl)


def done_(title, body, text, w=W, h=H):
    name = cx.name[:-8]
    _hook['done'](title, w, h, body, BOARDS[name][0], text + f' ({STATUS})')


_hook = {}


def draw(draft, done):
    _hook.update(draft=draft, done=done)
    for name, (_, f) in BOARDS.items():
        f()
        assert cx.name == name + '.dc.html', name
