# Tafeln Welle 4, Bereich Netz (OFFEN-PLAN 8.1, 25.12.2026): „Internet teilen“ unter Einstellungen › Netzwerk. Beide Tafeln sind
# gebaut (apps/ultar-settings/src/view/net_share.rs); „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder.
# Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py, Einstellungen b3.py); aufgerufen von entwuerfe.py.
from gen import *
from b3 import settings

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'network.share': ('Shares this device\'s internet at the chosen port, or ends it. The row says how it stands, or what is in the way (a router at that cable, no cable, Wi-Fi off, the port carries this device\'s own internet) – it goes on by itself once that is over.', '8.1'),
    'network.share.port': ('The port the guests are at: every wired port but the one with the internet, and Wi-Fi cards that can be an access point.', '8.1'),
    'network.share.lan': ('Guests may also reach the networks this device is in (the printer at home). Off: only the internet. This device itself they never reach.', '8.1'),
    'network.share.start': ('Sharing starts with the device. Off: it ends when the device goes off.', '8.1'),
    'network.share.password': ('Shows the password a guest types, or hides it again. It is never shown unasked.', '8.1'),
    'network.share.wifi': ('Asks for another name and password of the guests\' Wi-Fi; what is left empty stays as it is.', '8.1'),
    'network.share.band': ('Automatic, 2.4 GHz or 5 GHz.', '8.1'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


def value(s):
    return f'<span style="color: {t.mute}">{tx(s)}</span>'


def toggle(label, text, a, on, last=False):
    return row(label, text, switch(on, label, a), last)


def share(said, port, wifi='', lan=False, guests=()):
    """The section: how it stands, the port, the Wi-Fi if it is one, the person's network, who is there."""
    title = L('منفذ الضيوف', 'Port for the guests')
    rows = [toggle(L('المشاركة', 'Sharing'), said, 'network.share', True),
            row(title, L('صِل به الجهاز الآخر، أو يتصل هو عبر الواي فاي.', 'Plug the other device in there, or it joins over Wi-Fi.'), select(port, title, 'network.share.port')), wifi,
            toggle(L('افتح شبكتك أيضًا', 'Open your network as well'), L('يصل الضيوف عندئذٍ إلى الطابعة والأجهزة الأخرى لديك.', 'Guests then reach the printer and other devices at your place.'), 'network.share.lan', lan),
            toggle(L('التشغيل عند بدء الجهاز', 'Turn on at start'), L('وإلا تنتهي المشاركة عند إيقاف الجهاز.', 'Otherwise sharing ends when the device goes off.'), 'network.share.start', False, not guests)]
    rows += [row(name, mac, value(ip), i + 1 == len(guests)) for i, (name, mac, ip) in enumerate(guests)]
    return card(cardhead(L('مشاركة الإنترنت', 'Share the internet'), L('تستخدم أجهزة أخرى اتصال هذا الجهاز.', "Other devices use this device's connection.")) + ''.join(rows))


def page(section):
    top = card(row(L('الإنترنت', 'Internet'), '', value(L('متصل', 'Connected'))) + row(L('اتصال محدود', 'Metered connection'), '', value(L('لا', 'No')), True))
    return settings('network', h1(L('الشبكة', 'Network')) + top + section)


@board('8.1')
def SettingsNetworkShare():
    begin_('SettingsNetworkShare')
    guests = (('Laptop', '02:00:00:00:02:11', '10.42.0.17'), ('جهاز بلا اسم', '02:00:00:00:02:12', '10.42.0.18'))
    done_('Ultar OS – الشبكة: مشاركة الإنترنت', W, H, page(share('تعمل. يصل الضيوف إلى الإنترنت وإلى شبكتك، لا إلى هذا الجهاز.', 'كابل (eth1)', lan=True, guests=guests)),
          'Desktop · dunkel · Arabisch: ein zweites Kabel ist geteilt, zwei Geräte sind verbunden; was im Weg steht, sagt die Zeile des Schalters')


@board('8.1')
def SettingsNetworkShareWifi():
    begin_('SettingsNetworkShareWifi', 'light', False)
    wifi = row('Wi-Fi for guests', 'Ultar ABCD', f'<div style="display: flex; gap: {s2}">{button("Hide password", "network.share.password", "quiet")}{button("Change…", "network.share.wifi")}</div>')
    wifi += row('Password', '', value('k7mp-9xza-qwer')) + row('Frequency band', '', select('Automatic', 'Frequency band', 'network.share.band'))
    done_('Ultar OS – Network: share the internet over Wi-Fi', W, H, page(share('On. Guests reach the internet, but not your network and not this device.', 'Wi-Fi (wlan0)', wifi)),
          'Desktop · hell · Englisch: dieselbe Karte mit WLAN – Name, Kennwort auf Wunsch, Frequenzband; nur wo die Karte Zugangspunkt sein darf')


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
