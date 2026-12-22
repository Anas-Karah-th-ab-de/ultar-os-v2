# Store versions and the update notice, Mesh settings with relay and reason, the clipboard from another device,
# pairing by QR code, the contacts of the phone (OFFEN-PLAN 2.13, 2.14, 6.3c, 6.10, 6.13a, 1.8 / B24).
# Drawn as drafts in design/entwuerfe (TAF-1), approved by the owner on 21.12.2026, moved here with the code (UI-6).
# Only bricks of gen.py, only tokens.
import gen
from gen import *
import b1, b9
from b2 import notif
from b3 import settings
from b5 import store_side
from b6 import phone, avatar
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, big, mtoast, mono, peer
W, H = 360, 225
ROW = 16

def main_(inner, pad=None):
    return f'<main style="flex: 1; min-width: 0; padding: {pad or (s5 + " " + s6)}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main>'
def popup_at(inner, top, start):
    """An open menu placed on the board (grid units from the top and the start side)."""
    return f'<div style="position: absolute; top: {g(top)}; inset-inline-start: {g(start)}; z-index: 6; display: flex; align-items: flex-start; gap: {s1}">{inner}</div>'
def mlabel(s):
    return f'<div role="presentation" style="height: {s6}; flex: none; padding: 0 {s2}; display: flex; align-items: center; font-size: {f12}; color: {t.mute}">{tx(s)}</div>'

# =====================================================================================================
# 2.13 – Store: Verlauf und Zurückrollen
# =====================================================================================================
begin('StoreVersions.dc.html', 'light', False)
def vrow(ver, when, state, ctl='', last=False):
    return row('Version ' + ver, when, state + ctl, last=last)
versions = card(cardhead('Versions', 'The version before the last update stays on this device, so you can go back.')
                + vrow('1.4.2', 'Installed 20 Dec 2026 · 38 MB', badge('Installed', 'ok', 'check'))
                + vrow('1.4.1', 'Kept on this device · 36 MB', '', button('Go back to 1.4.1', 'store.rollback', icon='reload'))
                + vrow('1.3.0', 'Not kept · 2 Nov 2026', badge('Removed', 'mute'), last=True))
news = card(cardhead('What is new in 1.4.2') + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s1}">{sub("Subtitles in the file are shown. The volume can be set in the app.")}{sub("Signed by KM Code Craft · checked on 20 Dec 2026")}</div>')
apphead = (f'<div style="display: flex; align-items: center; gap: {s4}">{ibtn("Back to Installed", "back", "store.back")}{app_symbol("media", SYMBOL)}'
           f'<div style="flex: 1">{h1("Media")}<div style="font-size: {f12}; color: {t.mute}; display: flex; align-items: center; gap: {s1}">{ic("check", True)}<span>KM Code Craft · verified</span></div></div>{button("Open", "store.launch", "primary", name="Open Media")}</div>')
rb = dialog('Go back to Media 1.4.1?', 'Version 1.4.2 is removed. Your music, lists and settings stay. Media is updated again only when a version newer than 1.4.2 arrives.',
            button('Cancel', 'store.rollback.cancel') + button('Go back', 'store.rollback.confirm', 'primary'))
out('Ultar Store – Media: versions', W, H, appwindow('Ultar Store', store_side('installed') + main_(apphead + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{versions}</div><div style="width: {g(110)}; flex: none">{news}</div></div>'), overlay=rb), 'Store · App-Seite · hell · Englisch: Verlauf der Versionen, Zurückrollen auf die aufgehobene Vorversion mit Rückfrage (Daten bleiben) (OFFEN-PLAN 2.13)', ROW)

# =====================================================================================================
# 2.14 – Handy: Knopf an der Update-Mitteilung
# =====================================================================================================
begin('CompactUpdateNotice.dc.html')
nl = (notif('bag', 'متجر Ultar', 'تحديث «الوسائط» جاهز', 'الإصدار 1.4.2 · 38 MB · يُغلق التطبيق قصيراً.', '16:40',
            button('تحديث', 'note.action', 'primary', name='الوسائط: تحديث') + button('لاحقاً', 'note.action', 'quiet', name='الوسائط: لاحقاً'))
      + notif('warning', 'متجر Ultar', 'لا توجد مساحة كافية لتحديث «المكتب»', 'المطلوب 210 MB · المتاح 90 MB.', '16:12',
              button('تحرير مساحة', 'note.action', name='المكتب: تحرير مساحة') + button('تخطّي هذا الإصدار', 'note.action', 'quiet', name='المكتب: تخطّي هذا الإصدار'))
      + notif('update', 'التحديثات', 'تحديث النظام جاهز', 'يُثبَّت عند إعادة التشغيل التالية.', '15:02', button('إعادة التشغيل الآن', 'note.action', name='تحديث النظام: إعادة التشغيل الآن')))
handle_lab = 'إغلاق الإشعارات'
handle = f'<button{act("sheet.close", handle_lab)} aria-label="{handle_lab}" style="height: {tgt}; display: flex; align-items: center; justify-content: center"><span style="width: {g(12)}; height: {s1}; border-radius: {r_round}; background: {t.mute}"></span></button>'
qsheet = (f'<section role="dialog" aria-modal="true" aria-label="الإشعارات" style="position: absolute; inset-inline: 0; top: 0; z-index: 5; border-radius: 0 0 {r_card} {r_card}; background: {t.surface}; border-bottom: {HAIR} solid {t.line}; box-shadow: {t.shadow}; padding: {s4} {s4} 0; box-sizing: border-box; display: flex; flex-direction: column; gap: {s3}">'
          f'<div style="display: flex; align-items: center; gap: {s2}">{h2("الإشعارات")}<span style="flex: 1"></span>{button("مسح الكل", "note.clear", "quiet")}</div><ul role="list" style="display: flex; flex-direction: column; gap: {s2}">{nl}</ul>'
          + note('الزر في الإشعار يعمل دون فتح المتجر. يُسأل قبل التحديث فقط إن كان التطبيق مفتوحاً وفيه عمل غير محفوظ.') + handle + '</section>')
behind = f'<div aria-hidden="true" style="position: absolute; inset: 0; z-index: 3; background: {t.scrim}"></div>'
out('الهاتف – إشعار التحديث', PW, PH, statusbar() + behind + qsheet + gesturebar(), 'Kompakt · dunkel · Arabisch: Update-Mitteilung mit Knöpfen „Aktualisieren“/„Später“, Platzmangel mit „Platz freigeben“, System-Update (OFFEN-PLAN 2.14)', ROW)


# =====================================================================================================
# 6.3c – Einstellungen Verbund: Relais-Zustand und Grund der Abweisung
# =====================================================================================================
begin('SettingsMeshReason.dc.html')
mon = row('الترابط', 'أجهزتك تجد بعضها وتتبادل العمل والملفات والحافظة. لا شيء يصل دون أن تُسأل.', switch(True, 'الترابط', 'mesh.toggle'), icon='mesh')
relay = row('الطريق عبر الإنترنت', 'وسيط relay.code-craft.tech · متصل · يرى الوسيط أن جهازين يتحادثان، ولا يرى المحتوى', badge('متصل عبر الوسيط', 'ok', 'cloud'), last=True, icon='cloud')
paired = card(cardhead('أجهزتي المقترنة', 'أُقرنت مرة واحدة برمز من ستة أرقام', button('إقران جهاز', 'mesh.pair', 'primary', icon='plus')) + '<ul role="list">'
              + peer('phone', 'KM One', 'هاتف · متصل الآن · في الشبكة المحلية', badge('متصل', 'ok', 'check') + ibtn('الصلاحيات: KM One', 'forward', 'mesh.device'))
              + peer('server', 'beelink', 'خادم · متصل عبر الوسيط · أبطأ من الشبكة المحلية', badge('عبر الوسيط', 'info', 'cloud') + ibtn('الصلاحيات: beelink', 'forward', 'mesh.device'))
              + peer('monitor', 'ultar-office', 'رُفض: انتهت شهادة الجهاز قبل 3 أيام (تصلح 90 يوماً). أعد الإقران برمز جديد.', badge('مرفوض', 'danger', 'block') + button('إعادة الإقران', 'mesh.near.pair', name='إعادة الإقران مع ultar-office'), True) + '</ul>')
reasons = card(cardhead('لماذا يُرفض جهاز؟', 'السبب يظهر في سطر الجهاز بدل «غير مقترن»') + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">'
               + ''.join(f'<div style="display: flex; gap: {s2}; font-size: {f12}">{ic("block", True, t.danger)}<span>{tx(x)}</span></div>' for x in ('انتهت شهادة الجهاز (90 يوماً)', 'أُلغي الإقران على الجهاز الآخر', 'تغيّر مفتاح الجهاز الآخر', 'الوسيط رفض الاتصال: لا اشتراك فعّال'))
               + '</div>')
out('Ultar OS – الترابط: الوسيط والسبب', W, H, settings('mesh', h1('الترابط') + card(mon + relay) + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{paired}</div><div style="width: {g(100)}; flex: none">{reasons}</div></div>'), 'Einstellungen › Verbund · dunkel · Arabisch: Relais-Zustand als Zeile, Gerät „über Relais“, abgewiesenes Gerät mit Grund und „Erneut koppeln“ statt „nicht gekoppelt“ (OFFEN-PLAN 6.3c)', ROW)

# =====================================================================================================
# 6.10 – Zwischenablage „von anderem Gerät“
# =====================================================================================================
begin('MeshClipboard.dc.html')
ed_lines = ''.join(f'<div style="height: {s2}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in (88, 70, 82, 46, 90))
editor_ = window(60, 22, 200, 120, 'notes.txt – محرر النصوص', f'<div aria-hidden="true" style="flex: 1; padding: {s5}; display: flex; flex-direction: column; gap: {s3}">{ed_lines}</div>')
cmenu = panel(mitem('قص', 'copy', 'Ctrl+X', disabled=True, chevrons=True) + mitem('نسخ', 'copy', 'Ctrl+C', disabled=True, chevrons=True)
              + mitem('لصق من KM One', 'clipboard', 'Ctrl+V', lit=True, chevrons=True) + mlabel('نص · 214 حرفاً · قبل 20 ثانية · من جهاز مقترن') + msep()
              + mitem('تحديد الكل', None, 'Ctrl+A', chevrons=True), 'قائمة المحرر', width=66)
ctoast = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s5}; z-index: 6">{mtoast("info", "clipboard", "وصل نصّ منسوخ من KM One. يلصق Ctrl+V هنا.", "تجاهل", "toast.action")}</div>'
cnote = f'<div style="position: absolute; top: {g(150)}; inset-inline-start: {g(60)}; width: {g(120)}; z-index: 6">' + note('ما وصل من جهاز آخر يحمل اسم الجهاز في قائمة اللصق وفي إشعار قصير. يُسحب العرض بعد دقيقتين؛ ما يصل والشاشة مقفلة ينتظر حتى فتح القفل. كلمات المرور لا تنتقل أبداً.') + '</div>'
out('Ultar OS – الحافظة من جهاز آخر', W, H, editor_ + popup_at(cmenu, 60, 120) + b1.desk_icons(6) + bottombar(running=(('editor', 1),), active='editor') + ctoast + cnote, 'Verbund · Zwischenablage · dunkel · Arabisch: Hinweis „von KM One“ als Toast und im Kontextmenü „Einfügen von KM One“ mit Art, Größe, Alter (OFFEN-PLAN 6.10)', ROW)

# =====================================================================================================
# 6.13 (a) – Kopplung über QR-Code
# =====================================================================================================
# 6.13 (a) – the QR code is a real one: the pairing link `PairJoin::link` (ultar-bus, messages/mesh.rs) of a
# device id and the code shown beside it, encoded with error correction M (as the toolkit's QrCode widget),
# version 4 = 33 modules, one hex row each (written once with an encoder; apps/ultar-camera tests/board_qr.rs
# reads this board back and decodes it).
QR_LINK = 'settings://mesh/pair?device=kmqr7xw4bnd2hz5te3pa&code=482913'
QR_ROWS = ['1fd517e7f', '10505c741', '1742b515d', '17580e15d', '1746ce55d', '104dc6c41', '1fd55557f', '001828700', '16ee5f84b', '1236deacf', '0ecf9dbf3', '02a9041b9', '11405c63a', '14a06edac', '1c5287580', '0802238df', '1ed956a55', '012ff5779', '07c771834', '160619130', '095948b0e', '12b9c334f', '026ed4e17', '0916902d2', '14f4487fb', '0012b2712', '1fd983750', '105b44d1e', '174411bfd', '17553d789', '175ba4a44', '104cae121', '1fd71ea84']
QR_N = len(QR_ROWS)
def qr(size_units):
    """The QR code of QR_LINK: dark modules on the lightest token of the theme, never mirrored."""
    bg, fg = (t.text, t.ground) if cx.theme.name == 'dark' else (t.surface, t.text)
    cells = []
    for y, hexrow in enumerate(QR_ROWS):
        bits = bin(int(hexrow, 16))[2:].zfill(QR_N)
        cells += [f'<rect x="{x}" y="{y}" width="1" height="1"></rect>' for x in range(QR_N) if bits[x] == '1']
    inner = size_units * BASE - 2 * gen._sp[2]
    return (f'<div role="img" aria-label="رمز QR للإقران" dir="ltr" style="width: {g(size_units)}; height: {g(size_units)}; padding: {s3}; box-sizing: border-box; border-radius: {r_card}; background: {bg}; color: {fg}">'
            f'<svg aria-hidden="true" data-illus="qr" viewBox="0 0 {QR_N} {QR_N}" width="{inner}" height="{inner}" fill="currentColor" stroke="none" stroke-width="{STROKE}" shape-rendering="crispEdges">{"".join(cells)}</svg></div>')
begin('MeshPairQR.dc.html')
qcode = (f'<div role="group" aria-label="رمز الإقران" style="display: flex; align-items: center; gap: {s5}; padding: {s2} 0">{qr(48)}'
         f'<div style="display: flex; flex-direction: column; gap: {s2}"><div style="font-size: {f12}; color: {t.mute}">{tx("أو اكتب الرقم:")}</div><div style="font-family: {FF_MONO}; font-size: {f32}; font-weight: {w7}">{ltr("482 913")}</div>'
         f'<div role="timer" style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div></div></div>')
show = dialog('إقران جهاز', 'امسح الرمز بكاميرا الجهاز الآخر، أو اكتب الرقم هناك: الإعدادات ← الترابط ← إقران جهاز. يُقرن الجهاز فقط بعد تأكيدك على الجهاز الآخر.', button('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'), width=150, live=qcode)
out('Ultar OS – الترابط: رمز QR', W, H, settings('mesh', b9.mesh_page(), overlay=show), 'Verbund · Koppeln · dunkel · Arabisch: der Dialog „Gerät koppeln“ zeigt QR-Code und Ziffern zusammen (heute nur Ziffern auf `main`) (OFFEN-PLAN 6.13 (a))', ROW)

begin('CompactMeshPairQR.dc.html', 'light')
cq = bottom_sheet('إقران جهاز', h2('إقران جهاز', f20) + sub('امسح الرمز بالجهاز الآخر، أو اكتب الرقم هناك.')
                  + f'<div style="display: flex; justify-content: center">{qr(52)}</div>'
                  + f'<div style="text-align: center; font-family: {FF_MONO}; font-size: {f24}; font-weight: {w7}">{ltr("482 913")}</div>'
                  + f'<div role="timer" style="display: flex; justify-content: center; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div>'
                  + big('مسح رمز جهاز آخر', 'mesh.pair.scan', icon='qr') + big('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'))
out('الهاتف – الترابط: رمز QR', PW, PH, statusbar() + screen(apptitle('الترابط', 'mesh.back')) + gesturebar() + cq, 'Verbund · Koppeln · kompakt · hell · Arabisch: QR + Ziffern, dazu „Code eines anderen Geräts scannen“ (öffnet die Kamera) (OFFEN-PLAN 6.13 (a))', ROW)

# =====================================================================================================
# 1.8 – Kontakte im Telefon
# =====================================================================================================
CONTACTS = [('ب', [('بشير الأحمد', 'UOS-2290-1184')]), ('س', [('سامر', 'UOS-7710-0042'), ('سلمى خوري', '+963 944 120 553')]), ('ل', [('ليلى حداد', 'UOS-4821-7730')]), ('م', [('مكتب KM Code Craft', '+963 11 555 0142')])]
def crow(name, num, sel=False, last=False):
    return (f'<li style="border-bottom: {"none" if last else HAIR + " solid " + t.line}"><button{act("phone.contacts.open", name)} aria-current="{"true" if sel else "false"}" style="width: 100%; min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; background: {t.hover if sel else "transparent"}; text-align: start">'
            f'{avatar()}<span style="flex: 1; min-width: 0; display: block"><span style="display: block; font-weight: {w5}">{tx(name)}</span><span style="display: block; font-family: {FF_MONO}; font-size: {f12}; color: {t.mute}">{ltr(num)}</span></span></button></li>')
def clist(selected=None):
    out_ = ''
    for letter, people in CONTACTS:
        out_ += f'<li role="presentation" style="padding: {s1} {s4}; font-size: {f12}; font-weight: {w6}; color: {t.mute}; background: {t.bar}">{tx(letter)}</li>'
        out_ += ''.join(crow(n, m, n == selected, last=(letter == CONTACTS[-1][0] and i == len(people) - 1)) for i, (n, m) in enumerate(people))
    return f'<ul role="list" aria-label="جهات الاتصال">{out_}</ul>'
def ptabs(active):
    return f'<div role="tablist" aria-label="صفحات الهاتف" style="display: flex; gap: {s1}">' + ''.join(f'<button role="tab" aria-selected="{"true" if k == active else "false"}"{act("phone.tab", n)} style="height: {tgt}; padding: 0 {s3}; border-radius: {r_ctl}; background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>' for k, n in (('dial', 'اتصال'), ('log', 'السجلّ'), ('contacts', 'جهات الاتصال'))) + '</div>'
begin('PhoneContacts.dc.html')
lpane = (f'<section aria-label="جهات الاتصال" style="width: {g(110)}; flex: none; padding: {s5}; box-sizing: border-box; border-inline-end: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s3}">'
         f'<div style="display: flex; align-items: center; gap: {s2}">{h1("جهات الاتصال")}<span style="flex: 1"></span>{ibtn("جهة اتصال جديدة", "plus", "phone.contacts.add")}</div>{searchbox("ابحث بالاسم أو الرقم", "phone.contacts.search")}{card(clist("ليلى حداد"))}</section>')
detail = (f'<section aria-label="ليلى حداد" style="flex: 1; min-width: 0; padding: {s5} {s6}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}"><div style="display: flex; align-items: center; gap: {s4}">{ptabs("contacts")}</div>'
          + card(f'<div style="padding: {s5}; display: flex; flex-direction: column; align-items: center; gap: {s3}">{avatar()}<div style="font-family: {FF_TITLE}; font-size: {f24}; font-weight: {w7}">ليلى حداد</div><div style="font-family: {FF_MONO}; font-size: {f16}">{ltr("UOS-4821-7730")}</div>{badge("رقم Ultar · مكالمات مشفّرة", "ok", "secure")}'
                 f'<div style="display: flex; gap: {s2}">{button("اتصال", "phone.contacts.call", "primary", icon="phone", name="اتصال بليلى حداد")}{button("مكالمة فيديو", "phone.call.video", icon="video", name="مكالمة فيديو مع ليلى حداد")}</div></div>'
                 + row('آخر مكالمة', 'فائتة · اليوم 16:20', '') + row('تعديل جهة الاتصال', 'الاسم والرقم', button('تعديل', 'phone.contacts.edit', name='تعديل ليلى حداد'))
                 + row('إزالة', 'تبقى المكالمات مع هذا الرقم في السجلّ', button('إزالة', 'phone.contacts.remove', 'danger', icon='trash', name='إزالة ليلى حداد'), last=True))
          + note('جهات الاتصال على هذا الجهاز فقط، لكل مستخدم على حدة. الاسم والرقم فقط في هذه المرحلة.') + '</section>')
out('الهاتف – جهات الاتصال', 320, 200, phone(lpane + detail), 'Telefon · Kontakte · dunkel · Arabisch: Reiter Wählen/Anrufe/Kontakte, Liste nach Buchstaben mit Suche, Karte mit Anrufen, Video, Ändern, Entfernen (gebaut, ohne Tafel) (OFFEN-PLAN 1.8 · B24)', ROW)

begin('CompactContacts.dc.html')
fab = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s4}; z-index: 4">{button("جهة اتصال جديدة", "phone.contacts.add", "primary", icon="plus")}</div>'
cct = apptitle('جهات الاتصال', None, '') + ptabs('contacts') + searchbox('ابحث بالاسم أو الرقم', 'phone.contacts.search', width='100%') + card(clist())
out('الهاتف – جهات الاتصال (هاتف)', PW, PH, statusbar() + screen(cct) + fab + gesturebar(), 'Telefon · Kontakte · kompakt · dunkel · Arabisch: Liste → Seite, neuer Kontakt als Knopf unten (OFFEN-PLAN 1.8 · B24)', ROW)

