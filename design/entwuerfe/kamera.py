# Tafeln Welle 4, Kamera (9.11, Auftrag 24.12.2026): Zoom, Selbstauslöser, mehrere Kameras, die Anordnung am Telefon, und
# was ein Code öffnet – eine Webadresse nach Rückfrage, ein WLAN über die Einstellungen, ein Strichcode zum Kopieren. Jede
# Tafel ist gebaut; „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder. Grundlage sind die freigegebenen
# Tafeln CameraMic und CompactCameraMic (design/boards/b12.py); aufgerufen von entwuerfe.py.
from gen import *
from b8 import statusbar, screen, apptitle, gesturebar, PW, PH
from b9 import bottom_sheet, tall
from b3 import settings

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)
WIFI = 'wifi'         # der Bereich der Einstellungen

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'camera.shoot': ('Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer.', '9.11'),
    'camera.zoom': ('Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded.', '9.11'),
    'camera.timer': ('The photo is taken at once, after 3 or after 10 seconds.', '9.11'),
    'camera.next': ('Turns to the next camera. Shown only with more than one; where the other gives no picture, this one goes on.', '9.11'),
    'camera.gallery': ('Opens what the camera took, newest first.', '11.7'),
    'camera.open': ('Asks whether the web address of the code shall be opened.', '9.11'),
    'camera.open.yes': ('Opens the address in the browser.', '9.11'),
    'camera.open.no': ('Opens nothing (has the focus).', '9.11'),
    'camera.copy': ('Copies what the code says. Not offered where a password or a pairing stands in it.', '9.11'),
    'net.code.password': ('The password of the network. It comes with the code; without it the person types it.', '9.11'),
    'net.code.remember': ('Saves the network and connects by itself from now on.', '9.11'),
    'net.code.cancel': ('Joins nothing (has the focus for an open network).', '9.11'),
    'net.code.connect': ('Joins the network the code names.', '9.11'),
    'camera.net.join': ('Opens Settings at the question about this Wi-Fi network; nothing is joined before the yes there.', '9.11'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


MODES = (('photo', ('صورة', 'Photo')), ('video', ('فيديو', 'Video')), ('doc', ('مستند', 'Document')), ('code', ('رمز', 'Code')))


def pills(name, a, choices, active):
    """One of a few: the chosen one on the hover fill (board CameraMic)."""
    one = lambda k, n: (f'<button role="radio" aria-checked="{"true" if k == active else "false"}"{act(a, n)}{"" if k == active else " tabindex=\"-1\""} style="height: {tgt}; min-width: {tgt}; padding: 0 {s3}; border-radius: {r_round}; '
                        f'background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>')
    return radiogroup(name, ''.join(one(k, n) for k, n in choices))


def cam_modes(active):
    return pills(L('فيمَ تُستخدم الكاميرا', 'What the camera is used for'), 'camera.mode', [(k, L(*n)) for k, n in MODES], active)


def zoom(active='1×'):
    return pills(L('التكبير', 'Zoom'), 'camera.zoom', [(z, ltr(z)) for z in ('1×', '2×', '4×')], active)


def viewfinder(inner=None):
    return (f'<div role="img" aria-label="{L("صورة الكاميرا", "Camera picture")}" style="flex: 1; min-height: 0; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">'
            f'{inner or ic("video")}</div>')


def shutter(kind, name, a='camera.shoot'):
    """The round button: a ring, and in it a disc (photo), a red disc (film) or a red square (stop)."""
    size, corner, colour = dict(photo=(g(12), r_round, t.text), record=(g(10), r_round, t.danger), stop=(g(6), r_ctl, t.danger))[kind]
    return (f'<button{act(a, name)} aria-label="{plain(name)}" style="width: {g(16)}; height: {g(16)}; flex: none; border-radius: {r_round}; border: {RING} solid {t.text}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center">'
            f'<span style="width: {size}; height: {size}; border-radius: {corner}; background: {colour}"></span></button>')


def last():
    return f'<span role="img" aria-label="{L("آخر لقطة – تفتح المعرض", "Latest shot – opens the gallery")}" style="width: {g(10)}; height: {g(10)}; flex: none; border-radius: {r_ctl}; background: {t.hover}; display: inline-flex; align-items: center; justify-content: center; color: {t.mute}">{ic("shot", True)}</span>'


def next_camera(big=False):
    return ibtn(L('الكاميرا الأخرى', 'Other camera'), 'camera-switch', 'camera.next', big=big)


def line(before, middle, after):
    """The last line: both sides equally wide, the round button in the middle."""
    side = lambda inner: f'<div style="flex: 1; min-width: 0; display: flex; align-items: center; justify-content: space-between; gap: {s2}">{inner}</div>'
    return f'<div style="display: flex; align-items: center; gap: {s2}">{side(before)}{middle}{side(after)}</div>'


def said(s):
    return f'<div role="status" style="text-align: center">{tx(s)}</div>'


def centre(inner):
    return f'<div style="display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: {s2}">{inner}</div>'


def desk(inner):
    return f'<main style="flex: 1; min-width: 0; padding: {s4} {s6}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s2}">{inner}</main>'


def gallery():
    return f'<span style="display: inline-flex; align-items: center; gap: {s2}">{last()}{button(L("المعرض", "Gallery"), "camera.gallery", icon="grid")}</span>'


def timer(value):
    return select(value, L('المؤقّت الذاتي', 'Self-timer'), 'camera.timer')


# ---------- Foto: Zoom, Selbstauslöser, nächste Kamera ----------
@board('9.11')
def CameraPhoto():
    begin_('CameraPhoto', 'light', False)
    foot = line(gallery() + zoom(), shutter('photo', 'Take photo'), timer('Timer off') + next_camera())
    done_('Camera – photo', MW, MH, appwindow('Camera', desk(centre(cam_modes('photo')) + viewfinder() + said('Space or Enter takes a photo.') + foot)),
          'Kamera · hell · Englisch: Zoom und Selbstauslöser neben dem runden Knopf, davor das letzte Bild, dahinter die nächste Kamera (nur bei mehreren)')


@board('9.11')
def CompactCameraPhoto():
    begin_('CompactCameraPhoto')
    small = f'<span style="display: inline-flex; align-items: center; gap: {s2}">{last()}{ibtn("المعرض", "grid", "camera.gallery", big=True)}</span>'
    body = (centre(cam_modes('photo')) + viewfinder() + centre(zoom() + timer('بلا مؤقّت')) + said('انقر على الزر الدائري. إصبعان يكبّران الصورة.')
            + line(small, shutter('photo', 'التقاط صورة'), '<span></span>' + next_camera(True)))
    done_('الهاتف – الكاميرا', PW, PH, statusbar() + screen(apptitle('الكاميرا') + body) + gesturebar(),
          'Kamera am Telefon · dunkel · Arabisch: Zoom und Selbstauslöser haben eine eigene Zeile; zwei Finger ändern den Zoom')


@board('9.11')
def CameraTimer():
    begin_('CameraTimer')
    plate = f'<span style="width: {g(40)}; height: {g(40)}; border-radius: {r_round}; background: {t.raised}; border: {HAIR} solid {t.line}; display: inline-flex; align-items: center; justify-content: center; color: {t.text}; font-size: {f32}; font-weight: {w6}">3</span>'
    foot = line(gallery() + zoom(), shutter('stop', 'إيقاف المؤقّت'), timer('مؤقّت 3 ث') + next_camera())
    done_('الكاميرا – المؤقّت', MW, MH, appwindow('الكاميرا', desk(centre(cam_modes('photo')) + viewfinder(plate) + said('تُلتقط الصورة بعد 3 ثوانٍ. يوقفها مفتاح Esc أو الزر.') + foot)),
          'Kamera · dunkel · Arabisch: Die Sekunden stehen groß im Bild (gebaut: 40 % der Bildhöhe); der Knopf und Esc halten an')


# ---------- Codes ----------
def code_mark():
    return f'<span style="padding: {s4}; border: {RING} solid {t.acctext}; border-radius: {r_ctl}; display: inline-flex">{ic("grid")}</span>'


def code_page(words, orders):
    return desk(centre(cam_modes('code')) + viewfinder(code_mark()) + centre(zoom()) + said(words) + centre(orders))


@board('9.11')
def CameraCodeWeb():
    begin_('CameraCodeWeb', 'light', False)
    page = code_page(ltr('https://ultar.code-craft.tech/hilfe'), button('Copy text', 'camera.copy') + button('Open address', 'camera.open', 'primary'))
    host = f'<div style="font-size: {f20}; font-weight: {w6}">{ltr("ultar.code-craft.tech")}</div>{sub("https://ultar.code-craft.tech/hilfe")}'
    q = dialog('Open this address?', '', button('Cancel', 'camera.open.no') + button('Open', 'camera.open.yes', 'primary'), live=host)
    done_('Camera – code: open address', MW, MH, appwindow('Camera', page, overlay=q),
          'Kamera, Code · hell · Englisch: Vor dem Öffnen steht der Name der Seite groß und die ganze Adresse darunter; „Abbrechen“ hat die Tastatur')


@board('9.11')
def CompactCameraCodeWeb():
    begin_('CompactCameraCodeWeb')
    title = 'هل تريد فتح هذا العنوان؟'
    body = (centre(cam_modes('code')) + viewfinder(code_mark()) + centre(zoom()) + said(ltr('http://example.org/')) + centre(button('نسخ النص', 'camera.copy') + button('فتح العنوان', 'camera.open', 'primary')))
    ask = bottom_sheet(title, h2(title, f20) + f'<div style="font-size: {f20}; font-weight: {w6}">{ltr("example.org")}</div>' + sub(ltr('http://example.org/'))
                       + hint('warn', 'الاتصال بهذا الموقع غير مشفّر. لا تُدخل فيه كلمة مرور.') + tall('فتح', 'camera.open.yes', 'primary') + tall('إلغاء', 'camera.open.no'))
    done_('الهاتف – الكاميرا: فتح عنوان', PW, PH, statusbar() + screen(apptitle('الكاميرا') + body) + gesturebar() + ask,
          'Kamera am Telefon, Code · dunkel · Arabisch: dieselbe Frage im Blatt von unten, mit Warnung bei einer unverschlüsselten Seite')


@board('9.11')
def CameraCodeNet():
    begin_('CameraCodeNet')
    done_('الكاميرا – رمز شبكة', MW, MH, appwindow('الكاميرا', code_page('شبكة واي فاي: KM Gast', button('اتصال…', 'camera.net.join', 'primary'))),
          'Kamera, Code · dunkel · Arabisch: Ein WLAN-Code nennt das Netz, nie das Kennwort; „Verbinden …“ öffnet die Einstellungen')


@board('9.11')
def CameraCodeBar():
    begin_('CameraCodeBar', 'light', False)
    done_('Camera – bar code', MW, MH, appwindow('Camera', code_page('EAN-13: 4006381333931', button('Copy text', 'camera.copy', 'primary'))),
          'Kamera, Code · hell · Englisch: Ein Strichcode nennt seine Art und seine Nummer; sie lässt sich kopieren')


# ---------- Einstellungen: das Netz aus dem Code ----------
def net_question(open_):
    keep = checkrow(L('حفظ الشبكة والاتصال تلقائياً', 'Save this network and connect automatically'), 'net.code.remember', True)
    if open_:
        text = L('«Gast» شبكة مفتوحة بلا كلمة مرور، ويمكن لمن هو قريب قراءة ما يُرسل دون تشفير. هل تريد الاتصال بها؟', '“Gast” is an open network without a password. Anyone nearby can read what is sent unencrypted. Connect?')
        live = keep
    else:
        text = L('يذكر الرمز الشبكة «KM Gast» وكلمة مرورها. هل تريد الاتصال بها؟', 'The code names the network “KM Gast” and its password. Connect?')
        live = field(L('كلمة المرور', 'Password'), 'net.code.password', value='••••••••••••', kind='password') + keep
    return dialog(L('الاتصال بشبكة', 'Join network'), text, button(L('إلغاء', 'Cancel'), 'net.code.cancel') + button(L('اتصال', 'Connect'), 'net.code.connect', 'primary'), live=live)


@board('9.11')
def SettingsWifiCode():
    begin_('SettingsWifiCode', 'light', False)
    done_('Settings – Wi-Fi from a code', W, H, settings(WIFI, h1('Wi-Fi') + empty('wifi', 'Not connected', 'Choose a network, or scan its code with the camera.'), overlay=net_question(False)),
          'Einstellungen, WLAN · hell · Englisch: Das Netz aus einem gescannten Code; verbunden wird erst nach „Verbinden“')


@board('9.11')
def SettingsWifiOpen():
    begin_('SettingsWifiOpen')
    done_('الإعدادات – شبكة مفتوحة من رمز', W, H, settings(WIFI, h1('واي فاي') + empty('wifi', 'غير متصل', 'اختر شبكة، أو امسح رمزها بالكاميرا.'), overlay=net_question(True)),
          'Einstellungen, WLAN · dunkel · Arabisch: Ein offenes Netz aus einem Code ist eine Frage ohne Eingabe; „Abbrechen“ hat die Tastatur')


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
