# Tafeln Welle 4, Bereich Geräteverbund und Anrufe (Auftrag 24.12.2026): Fernansicht (6.7), Weitermachen mit einem
# Entwurf (6.4), Anrufe des Telefons am Rechner (6.8), abgewiesene Geräte entfernen (6.3c). Jede Tafel ist gebaut; „Entwurf Welle 4, Freigabe des Inhabers
# steht aus“ steht in jeder. Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py); aufgerufen von
# entwuerfe.py.
from gen import *
from b3 import settings
from b8 import statusbar, screen, apptitle, gesturebar, PW, PH
from b9 import what, system_line, bottom_sheet, tall, peer

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'view.stop': ('Ends the remote view at once; the other device is told (mesh.view_stop). The pill stands above every window as long as somebody watches.', '6.7'),
    'view.what': ('What the other device will see: the whole screen, or one window – then nothing beside it, and typing and clicking reach that window only.', '6.7'),
    'view.allow': ('Allows the view of what is chosen. Nothing is shown before.', '6.7'),
    'view.deny': ('Nothing is shown (has the focus; no answer within a minute counts as this).', '6.7'),
    'remote.keys': ('Sends a combination of keys this device would keep for itself (Ctrl+Alt+Delete, Alt+Tab, the Super key …).', '6.7'),
    'remote.quality': ('Smooth picture or sharp pixels.', '6.7'),
    'remote.keyboard': ('Shows or hides the on-screen keyboard. Only where a finger touched the window; what it writes – Arabic, composed letters – goes over as text, not as keys.', '6.7'),
    'remote.fullscreen': ('The picture over the whole screen, and back.', '6.7'),
    'remote.stop': ('Ends the view; the window offers to look again.', '6.7'),
    'call.output': ('The next output for the sound of the call on this computer (loudspeaker, headset); the line above names the one in use. Shown only where there is more than one.', '6.8'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


def desk(over):
    """The empty desktop behind: what is new here stands above every window."""
    return bottombar() + over


def wide(name, theme, rtl, title, over, text):
    begin_(name, theme, rtl)
    done_(title, W, H, desk(over()), text)


# ---------- 6.7 Fernansicht: jemand sieht zu ----------
def pill(who, part):
    """The pill below the upper edge while another device sees this one."""
    return (f'<div style="position: absolute; top: {s2}; inset-inline: 0; z-index: 7; display: flex; justify-content: center"><div role="status" style="display: flex; align-items: center; gap: {s3}; padding: {s1} {s3}; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; box-shadow: {t.shadow}">'
            f'<span style="display: inline-flex; color: {t.info}">{ic("screen-share")}</span><span style="font-weight: {w6}">{tx(who)}</span>'
            + (f'<span style="font-size: {f12}; color: {t.mute}">{tx(part)}</span>' if part else '') + button(L('إيقاف', 'Stop'), 'view.stop') + '</div></div>')


@board('6.7')
def ViewWatched():
    wide('ViewWatched', 'dark', True, 'Ultar OS – العرض عن بعد', lambda: pill('يشاهد KM One الآن', 'الشاشة كاملة'),
         'Fernansicht · dunkel · Arabisch: Solange ein anderes Gerät diesen Bildschirm sieht, steht oben über jedem Fenster, wer es ist und was es sieht, mit „Beenden“')


@board('6.7')
def CompactViewWatched():
    begin_('CompactViewWatched', 'light', False)
    done_('Ultar OS – phone', PW, PH, statusbar() + screen(apptitle('Notes')) + gesturebar() + f'<div style="position: absolute; top: {s6}; inset-inline: 0; z-index: 7">{pill("ultar-pc is watching", "")}</div>',
          'Fernansicht am Telefon · hell · Englisch: dieselbe Pille unter der Statusleiste')


# ---------- 6.7 Fernansicht: die Frage, mit Wahl ----------
def ask_view(name, choices):
    text = L(f'سيرى من يجلس عند {name}، جهازك المقترن، ما تختاره هنا ويمكنه الكتابة والنقر فيه. يمكنك إيقاف ذلك في أي وقت. لا يُعرض شيء قبل أن تسمح.',
             f'The person at {name}, your paired device, will see what you choose here and can type and click there. You can stop it at any time. Nothing is shown before you allow it.')
    live = (choices + f'<div style="display: flex; gap: {s2}">{badge(L("جهاز مقترن", "Paired device"), "ok", "check")}{badge(L("مشفّر من طرف إلى طرف", "End-to-end encrypted"), "ok", "secure")}</div>'
            + system_line(L('سؤال من النظام · يُرفض تلقائياً إن لم تُجب خلال دقيقة', 'Question of the system · declined when unanswered for a minute')))
    return dialog(L(f'يريد {name} رؤية هذه الشاشة والتحكم بها', f'{name} wants to see and control this screen'), text,
                  button(L('رفض', 'Deny'), 'view.deny') + button(L('سماح', 'Allow'), 'view.allow', 'primary', icon='check'), live=live)


def line_choice(label_, on):
    """A choice in one line: with many windows the buttons stay on a low screen."""
    ring = f'<span style="width: {BOX}; height: {BOX}; flex: none; border-radius: {r_round}; border: {RING if on else HAIR} solid {t.acctext if on else t.ctl}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center">' + (f'<span style="width: {s2}; height: {s2}; border-radius: {r_round}; background: {t.acc}"></span>' if on else '') + '</span>'
    return f'<button role="radio" aria-checked="{"true" if on else "false"}"{act("view.what", plain(label_))} aria-label="{plain(label_)}" style="width: 100%; min-height: {tgt}; display: flex; align-items: center; gap: {s3}">{ring}<span>{tx(label_)}</span></button>'


@board('6.7')
def ViewIncoming():
    def over():
        cards_ = radiogroup('What is shown', radiocard('Whole screen', 'Everything that can be seen here', False, 'view.what', False) + radiocard('Einkaufsliste.txt', 'Text editor', True, 'view.what', False)
                            + radiocard('Files', 'Files', False, 'view.what', False), True)
        return ask_view('Laptop', cards_)
    wide('ViewIncoming', 'light', False, 'Ultar OS – remote view', over,
         'Fernansicht · hell · Englisch: Die Frage im Systemdialog bietet den ganzen Bildschirm oder eines der offenen Fenster an')


@board('6.7')
def ViewIncomingMany():
    def over():
        rows_ = [('الشاشة كاملة', False), ('محرر النصوص · Einkaufsliste.txt', False), ('الملفات', False), ('Ultar OS · Web', False), ('الطرفية · anas@ultar', True), ('المستند · عقد الإيجار.docx', False)]
        return ask_view('Laptop', radiogroup('ما الذي يُعرض', ''.join(line_choice(*r) for r in rows_), True))
    wide('ViewIncomingMany', 'dark', True, 'Ultar OS – العرض عن بعد', over,
         'Fernansicht · dunkel · Arabisch: ab vier offenen Fenstern je Fenster eine Zeile, damit die Knöpfe auch auf niedrigen Bildschirmen zu sehen sind')


# ---------- 6.7 Fernansicht: das Fenster des Betrachters ----------
@board('6.7')
def RemoteRunning():
    begin_('RemoteRunning')
    tools = (f'<div role="toolbar" style="flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: {s2}; padding: {s2}"><span style="flex: 1">{tx("عرض KM One")}</span>'
             + select('إرسال مفاتيح...', 'إرسال مفاتيح', 'remote.keys') + select('ناعمة', 'جودة الصورة', 'remote.quality') + button('لوحة المفاتيح', 'remote.keyboard') + button('ملء الشاشة', 'remote.fullscreen') + button('إيقاف', 'remote.stop', 'danger') + '</div>')
    picture = f'<div role="img" aria-label="شاشة الجهاز الآخر" style="flex: 1; display: flex; align-items: center; justify-content: center; background: {t.ground}; color: {t.mute}">{ic("monitor")}</div>'
    done_('العرض عن بعد', MW, MH, appwindow('العرض عن بعد', f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{tools}{picture}</div>'),
          'Betrachter · dunkel · Arabisch: Leiste mit Tastenfolgen, Bildgüte, Bildschirmtastatur (nur nach einer Berührung), Vollbild und Beenden; Getipptes geht als Text hinüber, auch Arabisch')


# ---------- 6.4 Weitermachen: ein Entwurf ----------
def draft_question(name):
    text = L(f'يريد جهازك {name} أن تكمل هنا ما كنت تعمل عليه هناك. لا يُحفظ ولا يُفتح شيء قبل قبولك.', f'Your device {name} wants you to continue here what you were doing there. Nothing is stored or opened before you accept.')
    unsaved = L(f'مسودة: لم تُحفظ التغييرات على {name} بعد.', f'Draft: the changes are not saved on {name} yet.')
    offered = what('kind-text', L('عقد الإيجار.docx', 'Lease.docx'), L('المستند · 48 KB · يُفتح في الموضع نفسه', 'Document · 48 KB · opens at the same place'))
    assert offered.endswith('</div></div>')
    body = (offered[:-len('</div></div>')] + f'<div style="font-size: {f12}">{tx(unsaved)}</div></div></div>'
            + f'<div style="display: flex; flex-wrap: wrap; gap: {s2}">{badge(L("جهاز مقترن", "Paired device"), "ok", "check")}{badge(L("مشفّر من طرف إلى طرف", "End-to-end encrypted"), "ok", "secure")}</div>'
            + system_line(L('سؤال من النظام · يُرفض تلقائياً إن لم تُجب خلال دقيقة', 'Question of the system · declined when unanswered for a minute')))
    return L(f'متابعة من {name}؟', f'Continue from {name}?'), text, body


@board('6.4')
def MeshIncomingDraft():
    def over():
        title, text, body = draft_question('KM One')
        return dialog(title, text, button('رفض', 'mesh.decline') + button('قبول', 'mesh.accept', 'primary', icon='check'), live=body)
    wide('MeshIncomingDraft', 'dark', True, 'Ultar OS – الترابط: مسودة', over,
         'Weitermachen · dunkel · Arabisch: Reist Ungespeichertes mit, sagt die Frage „Entwurf“; gespeichert wird hier erst nach „Annehmen“')


@board('6.4')
def CompactMeshIncomingDraft():
    begin_('CompactMeshIncomingDraft', 'light', False)
    title, text, body = draft_question('ultar-pc')
    sheet_ = bottom_sheet(title, h2(title, f20) + sub(text) + body + tall('Accept', 'mesh.accept', 'primary', icon='check') + tall('Decline', 'mesh.decline'))
    done_('Ultar OS – phone', PW, PH, statusbar() + screen(apptitle('Home screen')) + gesturebar() + sheet_,
          'Weitermachen am Telefon · hell · Englisch: dieselbe Zeile im Blatt von unten')


# ---------- 6.3c Abgewiesene Geräte ----------
@board('6.3c')
def SettingsMeshRefused():
    begin_('SettingsMeshRefused', 'light', False)
    on = row('Mesh', 'Your devices find each other and hand over work, files and the clipboard. Nothing arrives unasked.', switch(True, 'Mesh', 'mesh.toggle'), icon='mesh')
    relay = row('Route over the internet', 'Nobody is signed in to the Ultar account on this device.', badge('No account', 'warn'), last=True, icon='cloud')
    refused = badge('Refused', 'danger', 'block')
    near = button('Pair again', 'mesh.near.pair', name='Pair again with KM One') + button('Remove', 'mesh.unpair', 'quiet', name='Remove KM One')
    away = sub('Not in reach now · pair again when it is near') + button('Remove', 'mesh.unpair', 'quiet', name='Remove beelink')
    paired = card(cardhead('My paired devices', 'Paired once with a six-digit code', button('Pair a device', 'mesh.pair', 'primary', icon='plus')) + '<ul role="list">'
                  + peer('phone', 'KM One', 'Refused: the pairing was removed on the other device, or its certificate was withdrawn. Pair again with a new code.', refused + near)
                  + peer('server', 'beelink', "Refused: the device's certificate expired 3 days ago (it holds 90 days). Pair again with a new code.", refused + away, True) + '</ul>')
    done_('Ultar OS – mesh: refused devices', W, H, settings('mesh', h1('Mesh') + card(on + relay) + paired),
          'Einstellungen › Verbund · hell · Englisch: Sind nur noch abgewiesene Geräte gekoppelt, stehen sie mit ihrem Grund da; „Erneut koppeln“, solange eines in Reichweite ist, und „Entfernen“, das fragt wie die Seite des Geräts')


# ---------- 6.8 Anrufe des Telefons am Rechner ----------
def call_note(title, text, actions):
    """The notification of a call: it stays while the call lasts."""
    head = f'<div style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}"><span style="flex: 1">{tx(L("Ultar OS · الآن", "Ultar OS · now"))}</span>{badge(L("مهم", "Important"), "warn")}</div>'
    return (f'<div role="alert" style="position: absolute; top: {s4}; inset-inline-end: {s4}; z-index: 7; width: {g(100)}; box-sizing: border-box; padding: {s4}; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; box-shadow: {t.shadow}; display: flex; align-items: flex-start; gap: {s3}">'
            f'{mark(True)}<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: {s2}">{head}<div style="font-weight: {w6}">{tx(title)}</div>{sub(text)}<div style="display: flex; flex-wrap: wrap; gap: {s2}">{actions}</div></div>{ibtn(L("إخفاء الإشعار", "Hide the notification"), "close", "note.dismiss")}</div>')


@board('6.8')
def CallHereOutput():
    wide('CallHereOutput', 'dark', True, 'Ultar OS – مكالمة', lambda: call_note('في مكالمة مع سامر', 'الميكروفون مغلق. الصوت عبر الهاتف ويُسمع هنا من «Jabra Evolve2 65».',
         button('إلغاء الكتم', 'phone.mute', 'primary') + button('إنهاء المكالمة', 'phone.hangup') + button('تبديل جهاز الإخراج', 'call.output')),
         'Anruf am Rechner · dunkel · Arabisch: Die Mitteilung des laufenden Anrufs nennt den Lautsprecher und wechselt ihn, wenn es mehrere gibt')


@board('6.8')
def CallHereVideo():
    wide('CallHereVideo', 'light', False, 'Ultar OS – call', lambda: call_note('Video call from Samer', 'On KM One. Answer here to talk through this computer – sound only, the camera stays off.',
         button('Answer', 'phone.accept', 'primary') + button('Decline', 'phone.decline')),
         'Anruf am Rechner · hell · Englisch: Ein Videoanruf klingelt als solcher; hier wird nur gesprochen, die Kamera des Telefons bleibt aus')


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
