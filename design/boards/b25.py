# „Internet teilen“ unter Einstellungen › Netzwerk (8.1).
# Vom Inhaber freigegeben am 25.12.2026.
from gen import *
from b3 import settings

W, H = 360, 225       # weit (Desktop 1440 × 900)
board = boards_of(25)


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
