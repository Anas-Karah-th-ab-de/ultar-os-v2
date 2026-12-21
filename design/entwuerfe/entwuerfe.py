# Tafeln – freigegeben vom Inhaber 21.12.2026 („Freigabe alle entwurf“), Umsetzung offen.
# Tafel-Entwürfe für Zeilen von docs/OFFEN-PLAN.md, die auf eine Tafel warten (Auftrag des Inhabers 21.12.2026:
# „Du entwirfst Tafeln, ich gebe frei“). Gleiche Bausteine und Werte wie die freigegebenen Tafeln
# (design/boards/gen.py, design/tokens.toml, Stil „Ultar Klar“), aber getrennt abgelegt, bis sie umgesetzt sind.
# Ablauf der Umsetzung je Tafel: die Sitzung, die den Code baut, zieht die Tafel im selben Zweig nach design/boards
# (b12.py …), nimmt ihre Klicks in actions.py, docs/ui/CLICKS.md und design/conformance/coverage.toml auf und nimmt
# sie hier heraus – so bleibt die Konformanz-CI grün.
#
# Aufruf:  python3 design/entwuerfe/entwuerfe.py      -> project/*.dc.html, boards-layout.json, KLICKS.md, index.html
#          python3 design/entwuerfe/vorschau.py       -> vorschau/*.png (Headless-Chrome, Schriften aus assets/fonts)
import json, os, re, sys, tempfile, glob
sys.dont_write_bytecode = True
DRAFTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(DRAFTS))
BOARDS = os.path.join(REPO, 'design', 'boards')
os.environ['ULTAR_TOKENS'] = os.path.join(REPO, 'design', 'tokens.toml')
sys.path.insert(0, BOARDS)
import gen
import actions as _actions
from icons import I as _ICONS
# The approved board scripts write their boards when imported: send that output to a throw-away folder.
gen.ROOT = tempfile.mkdtemp(prefix='ultar-entwurf-')
import b1, b3, b4, b5, b6, b7, b8, b9, b11
from b2 import notif
OUT = os.path.join(DRAFTS, 'project')
gen.ROOT = OUT
os.makedirs(OUT, exist_ok=True)
for f in glob.glob(os.path.join(OUT, '*.dc.html')):
    os.remove(f)
from gen import *
from b3 import settings
from b5 import store_side
from b4 import frame
from b6 import phone, avatar
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, big, what, system_line, mtoast, mono, lead, peer
from b11 import helper, said
from b1 import item

APPROVED = set(_actions.ACTIONS)
FIRST = len(gen.order)
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# ---------- new actions of the drafts: name -> (what it does, row of OFFEN-PLAN) ----------
NEW = {
    # Store (2.13)
    'store.rollback': ('Asks "Go back to <version>?" (data stays) and then installs the kept previous package. Only the one previous version is kept.', '2.13'),
    'store.rollback.confirm': ('Goes back to the previous version; the newer one is removed and offered again only when a still newer one arrives.', '2.13'),
    'store.rollback.cancel': ('Closes the question; nothing changes.', '2.13'),
    # Helper (5.3a, 5.10, 5.14b)
    'assistant.back': ('Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right).', '5.3a'),
    'assistant.memory.edit': ('Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line).', '5.3a'),
    'assistant.memory.field': ('The text of the note or task, one line, at most 500 characters.', '5.3a'),
    'assistant.memory.save': ('Saves the changed line; the list shows it at once.', '5.3a'),
    'assistant.memory.cancel': ('Leaves the line unchanged.', '5.3a'),
    'assistant.memory.forget': ('Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget).', '5.3a'),
    'assistant.memory.forget_all': ('Asks in the system dialog "Forget all notes and tasks?" and then removes them all.', '5.3a'),
    'assistant.flow.new': ('Opens "New routine": first the trigger, then the steps in the person\'s words.', '5.10'),
    'assistant.flow.open': ('Opens the routine: trigger, steps, last runs, Delete.', '5.10'),
    'assistant.flow.toggle': ('Switches the routine on or off; off it never runs by itself.', '5.10'),
    'assistant.flow.trigger': ('Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message.', '5.10'),
    'assistant.flow.folder': ('Opens the system folder dialog; the routine watches only this folder (no path is typed).', '5.10'),
    'assistant.flow.next': ('Goes on to the steps of the routine.', '5.10'),
    'assistant.flow.cancel': ('Closes the dialog; nothing is saved.', '5.10'),
    'model.tier': ('Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason.', '5.14b'),
    'model.install': ('Asks in the system dialog (model.confirm.install) and then loads, checks and sets up the package.', '5.14b'),
    'model.remove': ('Asks in the system dialog (model.confirm.remove) and then removes the model; shared files stay.', '5.14b'),
    'model.later': ('Closes the card; the helper answers from the handbook without a model.', '5.14b'),
    'installer.model.tier': ('Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space.', '5.14c'),
    'installer.model.voice': ('Switch: voice control "Hey KM" (adds the voice model).', '5.14c'),
    'installer.model.source': ('Chooses where the model comes from: the installation stick (folder ultar-models, no network), the Ultar server, or later.', '5.14c'),
    # Handbook (5.13)
    'manual.section': ('Opens the section; the list marks the open one.', '5.13'),
    'manual.search': ('Searches titles and text of the handbook in the chosen language; Arabic tolerant as the helper.', '5.13'),
    'manual.ask': ('Opens the helper with this section as the topic ("Ask about this").', '5.13'),
    'manual.language': ('Chooses the language of the handbook: العربية, English, Deutsch.', '5.13'),
    # Mesh (6.13a)
    'mesh.pair.scan': ('Opens the camera to read the QR code of the other device; the code field is filled and pairing still waits for "Pair".', '6.13'),
    # Phone contacts (1.8)
    'phone.tab': ('Shows the page: Dial, Calls or Contacts.', '1.8'),
    'phone.contacts.search': ('Filters the contacts by name or number while typing.', '1.8'),
    'phone.contacts.add': ('Opens the empty form "New contact" (name and number).', '1.8'),
    'phone.contacts.open': ('Selects the contact; its card shows at the end side (on a phone: a page).', '1.8'),
    'phone.contacts.call': ('Calls the number of the contact on the chosen way.', '1.8'),
    'phone.contacts.edit': ('Opens the form "Edit contact" with name and number.', '1.8'),
    'phone.contacts.remove': ('Asks "Remove <name>?" (calls stay in the list) and then removes the contact.', '1.8'),
    # Camera and the system question (4.1c)
    'camera.mode': ('Chooses what the camera is used for: photo, video, document.', '4.1c'),
    'camera.record': ('Starts or stops the video. The first time, the system asks whether the camera may use the microphone.', '4.1c'),
    'perm.allow': ('System question: allows the app this right; it can be taken back in Settings › Privacy and security.', '4.1c'),
    'perm.deny': ('System question: refuses; the video is recorded without sound and the app says so.', '4.1c'),
}
assert not set(NEW) & APPROVED, 'draft action already approved: %s' % sorted(set(NEW) & APPROVED)
for k, (text, rowno) in NEW.items():
    _actions.ACTIONS[k] = (text, 'TAF-1 %s' % rowno)

# ---------- new icons of the drafts (same 24 grid and stroke; not yet in ultar-ui) ----------
NEW_ICONS = {
    'book': ('M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM5 17a3 3 0 0 1 3-3h11M9 8h6', 'handbook'),
    'clipboard': ('M9 3h6v4H9zM7 5H5v16h14V5h-2', 'clipboard'),
}
for k, (d, meaning) in NEW_ICONS.items():
    assert k not in _ICONS, k
    _ICONS[k] = dict(d=d, meaning=meaning, mirror=False)

META = {}   # board -> (OFFEN-PLAN rows, German description)
def draft(name, theme='dark', rtl=True):
    begin(name + '.dc.html', theme, rtl)
def done(title, w, h, body, rows, text):
    META[cx.name] = (rows, text)
    out(title, w, h, body, 'FREIGEGEBEN (Inhaber 21.12.2026) · ' + text, len({m[0] for m in META.values()}))

def muted(s):
    return f'<span style="font-size: {f12}; color: {t.mute}">{tx(s)}</span>'
def label(s):
    """Small heading inside a side bar or a list."""
    return f'<div style="padding: {s2} {s3} {s1}; font-size: {f12}; font-weight: {w6}; color: {t.mute}">{tx(s)}</div>'
def hr():
    return f'<div aria-hidden="true" style="height: {HAIR}; flex: none; background: {t.line}; margin: {s1} 0"></div>'
def main_(inner, pad=None):
    return f'<main style="flex: 1; min-width: 0; padding: {pad or (s5 + " " + s6)}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main>'
def crumbhead(back_label, back_act, title, subtext='', end=''):
    return f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn(back_label, "back", back_act)}<div style="flex: 1">{h1(title)}{sub(subtext) if subtext else ""}</div>{end}</div>'
def kind_box(icon):
    return f'<span style="width: {tgt}; height: {tgt}; flex: none; border-radius: {r_ctl}; background: {t.raised}; border: {HAIR} solid {t.line}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center; color: {t.mute}">{ic(icon, True)}</span>'
def popup_at(inner, top, start):
    """An open menu or list placed on the board (grid units from the top and the start side)."""
    return f'<div style="position: absolute; top: {g(top)}; inset-inline-start: {g(start)}; z-index: 6; display: flex; align-items: flex-start; gap: {s1}">{inner}</div>'
def mlabel(s):
    return f'<div role="presentation" style="height: {s6}; flex: none; padding: 0 {s2}; display: flex; align-items: center; font-size: {f12}; color: {t.mute}">{tx(s)}</div>'

# =====================================================================================================
# 2.13 – Store: Verlauf und Zurückrollen
# =====================================================================================================
draft('StoreVersions', 'light', False)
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
done('Ultar Store – Media: versions', W, H, appwindow('Ultar Store', store_side('installed') + main_(apphead + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{versions}</div><div style="width: {g(110)}; flex: none">{news}</div></div>'), overlay=rb),
     '2.13', 'Store · App-Seite · hell · Englisch: Verlauf der Versionen, Zurückrollen auf die aufgehobene Vorversion mit Rückfrage (Daten bleiben)')

# =====================================================================================================
# 2.14 – Handy: Knopf an der Update-Mitteilung
# =====================================================================================================
draft('CompactUpdateNotice')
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
done('الهاتف – إشعار التحديث', PW, PH, statusbar() + behind + qsheet + gesturebar(),
     '2.14', 'Kompakt · dunkel · Arabisch: Update-Mitteilung mit Knöpfen „Aktualisieren“/„Später“, Platzmangel mit „Platz freigeben“, System-Update')

# =====================================================================================================
# 5.3a – „Was der Helfer weiß“ (Einstellungen › Assistent)
# =====================================================================================================
def mem_row(text, meta, state=None, editing=False, last=False):
    if editing:
        ctl = f'<div style="display: flex; align-items: flex-end; gap: {s2}; flex: 1">{field("نص الملاحظة", "assistant.memory.field", value=text, show_label=False)}{button("إلغاء", "assistant.memory.cancel")}{button("حفظ", "assistant.memory.save", "primary")}</div>'
        return f'<div style="min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s4}; border-bottom: {"none" if last else HAIR + " solid " + t.line}; background: {t.hover}">{ctl}</div>'
    end = (state or '') + button('تعديل', 'assistant.memory.edit', 'quiet', name='تعديل: ' + text) + button('نسيان', 'assistant.memory.forget', 'quiet', name='نسيان: ' + text)
    return row(text, meta, f'<div style="display: flex; align-items: center; gap: {s2}">{end}</div>', last=last)
draft('HelperMemory')
notes_ = card(cardhead('الملاحظات', 'حفظها المساعد لأنك طلبت «تذكّر …»')
              + mem_row('رمز باب المكتب يتغيّر كل شهر', 'حُفظت 18 كانون الأول')
              + mem_row('سامر يفضّل الاتصال بعد الساعة 17:00', 'حُفظت 12 كانون الأول', editing=True)
              + mem_row('مقاس ورق الطابعة في المكتب A4', 'حُفظت 2 كانون الأول', last=True))
tasks_ = card(cardhead('المهامّ والتذكيرات', 'التذكير يظهر مرة واحدة، لا والشاشة مقفلة ولا في وضع التخفّي')
              + mem_row('الاتصال بالبنك', 'مستحقّة اليوم 17:30 · سيُذكّرك المساعد', badge('مفتوحة', 'info', 'clock'))
              + mem_row('إرسال تقرير الربع الرابع', 'أُنجزت أمس', badge('منجزة', 'ok', 'check'), last=True))
mem = (crumbhead('رجوع إلى المساعد', 'assistant.back', 'ما يعرفه المساعد', 'لا يحفظ المساعد شيئاً من تلقاء نفسه. كل شيء هنا يبقى على هذا الجهاز.', button('نسيان الكل', 'assistant.memory.forget_all', 'danger', icon='trash'))
       + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: {s4}">{notes_}{tasks_}</div><div style="width: {g(96)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
       + hint('info', 'النسيان يسأل في نافذة النظام', 'لا يستطيع المساعد نفسه أن يغيّر هذه القائمة أو يحذفها دون طلبك.')
       + hint('warn', 'القائمة مشتركة على هذا الجهاز', 'لا يفرّق المساعد بعد بين الأشخاص الذين يستعملون الجهاز.') + '</div></div>')
done('Ultar OS – ما يعرفه المساعد', W, H, settings('spark', mem), '5.3a', 'Einstellungen › Assistent › „Was der Helfer weiß“ · dunkel · Arabisch: Notizen und Aufgaben lesen, eine Zeile ändern (offen), einzeln/alle vergessen (Systemdialog)')

draft('CompactHelperMemory', 'light')
cmem = (apptitle('ما يعرفه المساعد', 'assistant.back') + sub('لا يحفظ المساعد شيئاً من تلقاء نفسه.')
        + card(cardhead('الملاحظات') + mem_row('رمز باب المكتب يتغيّر كل شهر', '18 كانون الأول') + mem_row('مقاس ورق الطابعة A4', '2 كانون الأول', last=True))
        + card(cardhead('المهامّ') + mem_row('الاتصال بالبنك', 'اليوم 17:30', last=True)) + '<div style="flex: 1"></div>' + big('نسيان الكل', 'assistant.memory.forget_all', 'danger', icon='trash'))
done('الهاتف – ما يعرفه المساعد', PW, PH, statusbar() + screen(cmem) + gesturebar(), '5.3a', 'Kompakt · hell · Arabisch: „Was der Helfer weiß“ als Seite mit Zurück')

# =====================================================================================================
# 5.10 – Auslöser-Seite (Abläufe des Helfers)
# =====================================================================================================
draft('HelperFlows')
flows = card(cardhead('الإجراءات', 'ما تطلبه مراراً يحفظه المساعد كإجراء. الخطوات الخطرة تسأل في كل تشغيل.', button('إجراء جديد', 'assistant.flow.new', 'primary', icon='plus'))
             + row('صباح المكتب', 'كل يوم 7:30 · الصوت 20، الواي فاي مفعَّل · آخر تشغيل اليوم', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "صباح المكتب", "assistant.flow.toggle")}{ibtn("فتح: صباح المكتب", "forward", "assistant.flow.open")}</div>', icon='clock')
             + row('فواتير جديدة', 'ملف جديد في المستندات › فواتير · يرتّبها حسب الشهر', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "فواتير جديدة", "assistant.flow.toggle")}{ibtn("فتح: فواتير جديدة", "forward", "assistant.flow.open")}</div>', icon='folder', last=True))
def trig(icon, title, text, on, body='', warn=False):
    extra = (f'<span style="display: flex; align-items: center; gap: {s1}; padding-top: {s1}; font-size: {f12}; color: {t.warn}">{ic("warning", True)}<span>{tx(text)}</span></span>' if warn else '') + body
    return radiocard(title, '' if warn else text, on, 'assistant.flow.trigger', grow=False, body=extra)
folder_pick = f'<div style="display: flex; align-items: center; gap: {s2}">{kind_box("folder")}<span style="flex: 1">{tx("المجلد المراقَب: المستندات › فواتير")}</span>{button("اختيار…", "assistant.flow.folder", name="اختيار المجلد المراقَب")}</div>'
choice = radiogroup('المشغّل', trig('clock', 'في وقت محدَّد', 'يومياً، أو كل عدد من الدقائق أو الساعات (5 دقائق على الأقل)', False)
                    + trig('folder', 'ملف جديد في مجلد', 'يرى المساعد اسم الملف ونوعه فقط، ولا يفتحه إلا بخطوة تسمح بها', True)
                    + trig('usb', 'توصيل جهاز', 'ذاكرة USB، أو جهاز بلوتوث، أو جهاز مقترن في الترابط', False)
                    + trig('message', 'رسالة جديدة', 'نصّ الرسالة لا يصبح أمراً أبداً: يقرأه المساعد كمعلومة، وكل خطوة بعده تسألك أولاً', False, warn=True), column=True)
dlg = dialog('إجراء جديد: متى يعمل؟', 'اختر ما يبدأ الإجراء. في الخطوة التالية تكتب بكلماتك ما يفعله.', button('إلغاء', 'assistant.flow.cancel') + button('التالي', 'assistant.flow.next', 'primary'), width=150, live=choice + folder_pick)
done('Ultar OS – إجراءات المساعد', W, H, settings('spark', crumbhead('رجوع إلى المساعد', 'assistant.back', 'إجراءات المساعد') + flows, dlg),
     '5.10', 'Einstellungen › Assistent › Abläufe · dunkel · Arabisch: Liste mit An/Aus, „Neuer Ablauf“ mit den vier erlaubten Auslösern (Entscheidung 21.12.: Zeit, Datei im Ordner, Gerät, Nachricht – Nachricht mit Warnung)')

# =====================================================================================================
# 5.13 – Leseansicht des Handbuchs
# =====================================================================================================
SECTIONS = [('about', 'ما هو Ultar OS؟'), ('desktop', 'سطح المكتب في لمحة'), ('shortcuts', 'اختصارات لوحة المفاتيح'), ('app-files', 'الملفات'), ('app-store', 'متجر Ultar'),
            ('mesh', 'الترابط: إقران الأجهزة'), ('helper', 'المساعد'), ('helper-flows', 'إجراءات المساعد وملاحظاته ومهامه'), ('updates', 'تحديث النظام'), ('fix-wifi', 'لا يوجد إنترنت أو الواي فاي لا يتصل')]
draft('ManualReader')
mside = sidebar('أقسام الدليل', searchbox('ابحث في الدليل', 'manual.search') + label('البداية') + ''.join(navitem('book', n, 'manual.section', k == 'helper-flows') for k, n in SECTIONS[:3])
                + label('التطبيقات') + ''.join(navitem('book', n, 'manual.section', False) for k, n in SECTIONS[3:5]) + label('المساعد والترابط') + ''.join(navitem('book', n, 'manual.section', k == 'helper-flows') for k, n in SECTIONS[5:8])
                + label('حين لا يعمل شيء') + ''.join(navitem('book', n, 'manual.section', False) for k, n in SECTIONS[8:]), 76)
para = lambda s: f'<p style="max-width: {g(150)}">{tx(s)}</p>'
planned = f'<div style="border-radius: {r_card}; border: {HAIR} solid {t.info}; padding: {s3} {s4}; display: flex; gap: {s3}; background: {t.surface}"><span style="display: inline-flex; color: {t.info}">{ic("info")}</span><div style="flex: 1"><div style="font-weight: {w6}">مخطَّط، لم يُبنَ بعد</div><div>{tx("إجراءات تستجيب لملف أو رسالة أو جهاز، وصفحة في الإعدادات تقرأ فيها الملاحظات والمهام وتغيّرها وتحذفها.")}</div></div></div>'
article = (f'<article style="display: flex; flex-direction: column; gap: {s4}"><div style="display: flex; align-items: center; gap: {s3}">{h1("إجراءات المساعد وملاحظاته ومهامه")}<span style="flex: 1"></span>{button("اسأل المساعد عن هذا", "manual.ask", icon="spark")}</div>'
           + para('ما تحتاجه مراراً يحفظه المساعد كإجراء، مثلاً «كل يوم الساعة 7:30 الصوت 20 وشغّل الواي فاي». المشغّلات: يدوياً، أو كل عدد من الدقائق أو الساعات (5 دقائق على الأقل)، أو يومياً في وقت محدد.')
           + h2('الملاحظات والمهام') + para('«تذكّر …» يحفظ ملاحظة قصيرة، و«ملاحظاتي» و«مهامي» تعرضها. لا يتذكر شيئاً من تلقاء نفسه. الحذف تؤكده في نافذة النظام.')
           + h2('التذكير') + para('«ذكّرني بعد 30 دقيقة بالاتصال بالبنك» يضيف مهمة لها موعد، ويظهر التذكير مرة واحدة.') + planned
           + f'<div style="display: flex; gap: {s2}; padding-top: {s2}">{button("السابق: سؤال المساعد عمّا على الشاشة", "manual.section", icon="back")}{button("التالي: الورشة", "manual.section", icon="forward")}</div></article>')
mhead = f'<div style="display: flex; align-items: center; gap: {s2}">{muted("لغة الدليل")}{select("العربية", "لغة الدليل", "manual.language")}</div>'
done('دليل الاستخدام', W, H, appwindow('دليل الاستخدام', mside + main_(f'<div style="display: flex; justify-content: flex-end">{mhead}</div>' + article), ibtn('رجوع', 'back', 'files.back')),
     '5.13', 'Handbuch · Leseansicht · dunkel · Arabisch: Abschnitte nach Gruppen, Suche, Sprache, „Frag den Helfer“, Geplantes sichtbar als „geplant“')

draft('CompactManual', 'light')
cman = (apptitle('دليل الاستخدام', None, ibtn('اسأل المساعد عن هذا', 'spark', 'manual.ask', small=False, big=True)) + searchbox('ابحث في الدليل', 'manual.search', width='100%')
        + card(''.join(f'<button{act("manual.section", n)} style="width: 100%; min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; border-bottom: {HAIR} solid {t.line}; text-align: start"><span style="display: inline-flex; color: {t.mute}">{ic("book", True)}</span><span style="flex: 1">{tx(n)}</span>{ic("forward", True)}</button>' for _, n in SECTIONS[:7]))
        + f'<div style="display: flex; align-items: center; gap: {s2}">{muted("لغة الدليل")}{select("العربية", "لغة الدليل", "manual.language")}</div>')
done('الهاتف – دليل الاستخدام', PW, PH, statusbar() + screen(cman) + gesturebar(), '5.13', 'Handbuch · kompakt · hell · Arabisch: Liste der Abschnitte → Seite, Suche, Sprache')

# =====================================================================================================
# 5.14b – Modellkarte im Helfer-Blatt (mit „Entfernen“)
# =====================================================================================================
def tier(title, text, on, fit, role='ok', state='', a='model.tier'):
    b = f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge(fit, role, {"ok": "check", "warn": "warning", "danger": "block", "info": "info"}[role])}</span>'
    if state == 'disabled':
        return f'<span style="display: block; {DIM}">{radiocard(title, text, on, a, grow=False, body=b)}</span>'
    return radiocard(title, text, on, a, grow=False, body=b)
draft('HelperModelSheet')
tiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب')
                   + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★')
                   + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي (16 GB من 32 GB)', 'danger', 'disabled'), column=True)
installed_card = card(row('مثبَّت الآن: قياسي', '5.8 GB في /data/ultar/models · موقَّع من KM Code Craft', button('إزالة', 'model.remove', 'danger', icon='trash', name='إزالة النموذج القياسي'), last=True, icon='chip'))
msheet = sheet('المساعد', f'<div style="display: flex; align-items: center; gap: {s2}"><span style="display: inline-flex; color: {t.acctext}">{ic("spark")}</span><div style="flex: 1">{h2("المساعد يفكّر على هذا الجهاز")}{sub("16 GB ذاكرة · Intel Arc · 412 GB متاحة")}</div>{ibtn("ما يصل إليه المساعد", "gear", "helper.settings")}</div>'
               + tiers + installed_card + system_line('التثبيت والإزالة يسألان في نافذة النظام · الحزم موقَّعة وتُفحص قبل الاستعمال')
               + f'<div style="display: flex; gap: {s2}; justify-content: flex-end">{button("لاحقاً", "model.later", "quiet")}{button("تثبيت قياسي", "model.install", "primary", icon="download")}</div>', 128)
done('Ultar OS – المساعد: النموذج', W, H, b1.files_window(40, 30) + b1.desk_icons(6) + bottombar(running=(('files', 1),), active='files') + msheet,
     '5.14b', 'Helfer-Blatt (Super+H) · dunkel · Arabisch: dieselbe Modellkarte wie in Einstellungen › Assistent – Stufen mit Passung, nicht passende deaktiviert mit Grund, installiertes Modell mit „Entfernen“')

draft('CompactHelperModel')
cms = bottom_sheet('المساعد: النموذج', h2('المساعد يفكّر على هذا الجهاز', f20) + sub('8 GB ذاكرة · 41 GB متاحة')
                   + radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', True, 'الأنسب لهذا الهاتف ★') + tier('قياسي · 5.8 GB', 'محادثة وتلخيص', False, 'بطيء على هذا الهاتف', 'warn'), column=True)
                   + system_line('يسأل النظام قبل التثبيت · يُحمَّل عبر الواي فاي فقط') + big('تثبيت صغير', 'model.install', 'primary', icon='download') + big('لاحقاً', 'model.later'))
done('الهاتف – المساعد: النموذج', PW, PH, statusbar() + screen(apptitle('المساعد')) + gesturebar() + cms, '5.14b', 'Helfer · kompakt · dunkel · Arabisch: Modellkarte im Blatt von unten')

# =====================================================================================================
# 5.14c – Installer: Stufe und Quelle der Modellpakete
# =====================================================================================================
draft('InstallerModelTier')
I_T = 'installer.model.tier'
itiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب', a=I_T) + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★', a=I_T)
                    + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي', 'danger', 'disabled', a=I_T) + tier('ممتاز · 48 GB', 'للأجهزة ذات بطاقة رسوميات كبيرة', False, 'لا توجد بطاقة رسوميات مناسبة', 'danger', 'disabled', a=I_T), column=True)
icontent = (f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{itiers}</div><div style="width: {g(90)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
            + card(row('هذا الجهاز', '16 GB ذاكرة · Intel Arc · 412 GB متاحة على القرص', '', last=True, icon='device'))
            + card(row('التحكّم الصوتي «Hey KM»', 'يضيف نموذج الصوت · 0.4 GB', switch(True, 'التحكّم الصوتي', 'installer.model.voice'), last=True, icon='mic'))
            + note('يُقترح الحجم من الذاكرة والرسوميات والمساحة. يمكن تغييره لاحقاً في الإعدادات › المساعد.') + '</div></div>')
done('تثبيت Ultar OS – المساعد: الحجم', 320, 200, frame(7, 'المساعد: حجم النموذج', 'اختر حجم النموذج اللغوي الذي يعمل على هذا الجهاز دون إنترنت.', icontent, foot_info=sub('المجموع مع المكوّنات: 9.4 GB')),
     '5.14c', 'Installer · Schritt Komponenten › Assistent: Stufe wählen (Empfehlung nach Speicher/Grafik/Platz, nicht passende deaktiviert mit Grund), Sprachsteuerung „Hey KM“')

draft('InstallerModelSource')
src = radiogroup('مصدر النموذج', radiocard('من ذاكرة التثبيت', 'وُجد المجلد ultar-models على KINGSTON · قياسي 5.8 GB · لا حاجة إلى الإنترنت', True, 'installer.model.source', grow=False,
                                           body=f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge("موقَّع من KM Code Craft", "ok", "secure")}{badge("الأسرع", "info", "info")}</span>')
                 + radiocard('من خادم Ultar', 'يُحمَّل بعد التثبيت عند أول اتصال بالإنترنت · يُستأنف إذا انقطع', False, 'installer.model.source', grow=False)
                 + radiocard('لاحقاً', 'يعمل المساعد من دليل الاستخدام دون نموذج حتى تختار في الإعدادات › المساعد', False, 'installer.model.source', grow=False), column=True)
done('تثبيت Ultar OS – المساعد: المصدر', 320, 200, frame(7, 'المساعد: من أين يأتي النموذج؟', 'كل حزمة موقَّعة وتُفحص قبل النسخ، مهما كان المصدر.', src + hint('info', 'لا شيء يُرسل عن جهازك', 'يُطلب من الخادم الحزمة المختارة فقط.')),
     '5.14c', 'Installer · Schritt Komponenten › Assistent: Quelle wählen (Installations-Stick mit `ultar-models/` ohne Netz, Ultar-Server, später)')

# =====================================================================================================
# 6.3c – Einstellungen Verbund: Relais-Zustand und Grund der Abweisung
# =====================================================================================================
draft('SettingsMeshReason')
mon = row('الترابط', 'أجهزتك تجد بعضها وتتبادل العمل والملفات والحافظة. لا شيء يصل دون أن تُسأل.', switch(True, 'الترابط', 'mesh.toggle'), icon='mesh')
relay = row('الطريق عبر الإنترنت', 'وسيط relay.code-craft.tech · متصل · يرى الوسيط أن جهازين يتحادثان، ولا يرى المحتوى', badge('متصل عبر الوسيط', 'ok', 'cloud'), last=True, icon='cloud')
paired = card(cardhead('أجهزتي المقترنة', 'أُقرنت مرة واحدة برمز من ستة أرقام', button('إقران جهاز', 'mesh.pair', 'primary', icon='plus')) + '<ul role="list">'
              + peer('phone', 'KM One', 'هاتف · متصل الآن · في الشبكة المحلية', badge('متصل', 'ok', 'check') + ibtn('الصلاحيات: KM One', 'forward', 'mesh.device'))
              + peer('server', 'beelink', 'خادم · متصل عبر الوسيط · أبطأ من الشبكة المحلية', badge('عبر الوسيط', 'info', 'cloud') + ibtn('الصلاحيات: beelink', 'forward', 'mesh.device'))
              + peer('monitor', 'ultar-office', 'رُفض: انتهت شهادة الجهاز قبل 3 أيام (تصلح 90 يوماً). أعد الإقران برمز جديد.', badge('مرفوض', 'danger', 'block') + button('إعادة الإقران', 'mesh.near.pair', name='إعادة الإقران مع ultar-office'), True) + '</ul>')
reasons = card(cardhead('لماذا يُرفض جهاز؟', 'السبب يظهر في سطر الجهاز بدل «غير مقترن»') + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">'
               + ''.join(f'<div style="display: flex; gap: {s2}; font-size: {f12}">{ic("block", True, t.danger)}<span>{tx(x)}</span></div>' for x in ('انتهت شهادة الجهاز (90 يوماً)', 'أُلغي الإقران على الجهاز الآخر', 'تغيّر مفتاح الجهاز الآخر', 'الوسيط رفض الاتصال: لا اشتراك فعّال'))
               + '</div>')
done('Ultar OS – الترابط: الوسيط والسبب', W, H, settings('mesh', h1('الترابط') + card(mon + relay) + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{paired}</div><div style="width: {g(100)}; flex: none">{reasons}</div></div>'),
     '6.3c', 'Einstellungen › Verbund · dunkel · Arabisch: Relais-Zustand als Zeile, Gerät „über Relais“, abgewiesenes Gerät mit Grund und „Erneut koppeln“ statt „nicht gekoppelt“')

# =====================================================================================================
# 6.10 – Zwischenablage „von anderem Gerät“
# =====================================================================================================
draft('MeshClipboard')
ed_lines = ''.join(f'<div style="height: {s2}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in (88, 70, 82, 46, 90))
editor_ = window(60, 22, 200, 120, 'notes.txt – محرر النصوص', f'<div aria-hidden="true" style="flex: 1; padding: {s5}; display: flex; flex-direction: column; gap: {s3}">{ed_lines}</div>')
cmenu = panel(mitem('قص', 'copy', 'Ctrl+X', disabled=True, chevrons=True) + mitem('نسخ', 'copy', 'Ctrl+C', disabled=True, chevrons=True)
              + mitem('لصق من KM One', 'clipboard', 'Ctrl+V', lit=True, chevrons=True) + mlabel('نص · 214 حرفاً · قبل 20 ثانية · من جهاز مقترن') + msep()
              + mitem('تحديد الكل', None, 'Ctrl+A', chevrons=True), 'قائمة المحرر', width=66)
ctoast = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s5}; z-index: 6">{mtoast("info", "clipboard", "وصل نصّ منسوخ من KM One. يلصق Ctrl+V هنا.", "تجاهل", "toast.action")}</div>'
cnote = f'<div style="position: absolute; top: {g(150)}; inset-inline-start: {g(60)}; width: {g(120)}; z-index: 6">' + note('ما وصل من جهاز آخر يحمل اسم الجهاز في قائمة اللصق وفي إشعار قصير. يُسحب العرض بعد دقيقتين؛ ما يصل والشاشة مقفلة ينتظر حتى فتح القفل. كلمات المرور لا تنتقل أبداً.') + '</div>'
done('Ultar OS – الحافظة من جهاز آخر', W, H, editor_ + popup_at(cmenu, 60, 120) + b1.desk_icons(6) + bottombar(running=(('editor', 1),), active='editor') + ctoast + cnote,
     '6.10', 'Verbund · Zwischenablage · dunkel · Arabisch: Hinweis „von KM One“ als Toast und im Kontextmenü „Einfügen von KM One“ mit Art, Größe, Alter')

# =====================================================================================================
# 6.13 (a) – Kopplung über QR-Code
# =====================================================================================================
QR_N = 21
def qr(size_units):
    """A sample QR picture (not a real code): dark modules on the lightest token of the theme, never mirrored."""
    bg, fg = (t.text, t.ground) if cx.theme.name == 'dark' else (t.surface, t.text)
    cells = []
    for y in range(QR_N):
        for x in range(QR_N):
            if any(x0 <= x < x0 + 7 and y0 <= y < y0 + 7 for x0, y0 in ((0, 0), (QR_N - 7, 0), (0, QR_N - 7))):
                fx = x if x < 7 else x - (QR_N - 7); fy = y if y < 7 else y - (QR_N - 7)
                on = fx in (0, 6) or fy in (0, 6) or (2 <= fx <= 4 and 2 <= fy <= 4)
            else:
                on = ((x * 7 + y * 13 + x * y) % 5) < 2
            if on:
                cells.append(f'<rect x="{x}" y="{y}" width="1" height="1"></rect>')
    inner = size_units * BASE - 2 * gen._sp[2]
    return (f'<div role="img" aria-label="رمز QR للإقران" dir="ltr" style="width: {g(size_units)}; height: {g(size_units)}; padding: {s3}; box-sizing: border-box; border-radius: {r_card}; background: {bg}; color: {fg}">'
            f'<svg aria-hidden="true" data-illus="qr-sample" viewBox="0 0 {QR_N} {QR_N}" width="{inner}" height="{inner}" fill="currentColor" stroke="none" stroke-width="{STROKE}" shape-rendering="crispEdges">{"".join(cells)}</svg></div>')
draft('MeshPairQR')
qcode = (f'<div role="group" aria-label="رمز الإقران" style="display: flex; align-items: center; gap: {s5}; padding: {s2} 0">{qr(48)}'
         f'<div style="display: flex; flex-direction: column; gap: {s2}"><div style="font-size: {f12}; color: {t.mute}">{tx("أو اكتب الرقم:")}</div><div style="font-family: {FF_MONO}; font-size: {f32}; font-weight: {w7}">{ltr("482 913")}</div>'
         f'<div role="timer" style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div></div></div>')
show = dialog('إقران جهاز', 'امسح الرمز بكاميرا الجهاز الآخر، أو اكتب الرقم هناك: الإعدادات ← الترابط ← إقران جهاز. يُقرن الجهاز فقط بعد تأكيدك على الجهاز الآخر.', button('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'), width=150, live=qcode)
done('Ultar OS – الترابط: رمز QR', W, H, settings('mesh', b9.mesh_page(), overlay=show), '6.13 (a)', 'Verbund · Koppeln · dunkel · Arabisch: der Dialog „Gerät koppeln“ zeigt QR-Code und Ziffern zusammen (heute nur Ziffern auf `main`)')

draft('CompactMeshPairQR', 'light')
cq = bottom_sheet('إقران جهاز', h2('إقران جهاز', f20) + sub('امسح الرمز بالجهاز الآخر، أو اكتب الرقم هناك.')
                  + f'<div style="display: flex; justify-content: center">{qr(52)}</div>'
                  + f'<div style="text-align: center; font-family: {FF_MONO}; font-size: {f24}; font-weight: {w7}">{ltr("482 913")}</div>'
                  + f'<div role="timer" style="display: flex; justify-content: center; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div>'
                  + big('مسح رمز جهاز آخر', 'mesh.pair.scan', icon='qr') + big('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'))
done('الهاتف – الترابط: رمز QR', PW, PH, statusbar() + screen(apptitle('الترابط', 'mesh.back')) + gesturebar() + cq, '6.13 (a)', 'Verbund · Koppeln · kompakt · hell · Arabisch: QR + Ziffern, dazu „Code eines anderen Geräts scannen“ (öffnet die Kamera)')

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
draft('PhoneContacts')
lpane = (f'<section aria-label="جهات الاتصال" style="width: {g(110)}; flex: none; padding: {s5}; box-sizing: border-box; border-inline-end: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s3}">'
         f'<div style="display: flex; align-items: center; gap: {s2}">{h1("جهات الاتصال")}<span style="flex: 1"></span>{ibtn("جهة اتصال جديدة", "plus", "phone.contacts.add")}</div>{searchbox("ابحث بالاسم أو الرقم", "phone.contacts.search")}{card(clist("ليلى حداد"))}</section>')
detail = (f'<section aria-label="ليلى حداد" style="flex: 1; min-width: 0; padding: {s5} {s6}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}"><div style="display: flex; align-items: center; gap: {s4}">{ptabs("contacts")}</div>'
          + card(f'<div style="padding: {s5}; display: flex; flex-direction: column; align-items: center; gap: {s3}">{avatar()}<div style="font-family: {FF_TITLE}; font-size: {f24}; font-weight: {w7}">ليلى حداد</div><div style="font-family: {FF_MONO}; font-size: {f16}">{ltr("UOS-4821-7730")}</div>{badge("رقم Ultar · مشفّرة", "ok", "secure")}'
                 f'<div style="display: flex; gap: {s2}">{button("اتصال", "phone.contacts.call", "primary", icon="phone", name="اتصال بليلى حداد")}{button("مكالمة فيديو", "phone.call.video", icon="video", name="مكالمة فيديو مع ليلى حداد")}</div></div>'
                 + row('آخر مكالمة', 'فائتة · اليوم 16:20', '') + row('تعديل جهة الاتصال', 'الاسم والرقم', button('تعديل', 'phone.contacts.edit', name='تعديل ليلى حداد'))
                 + row('إزالة', 'تبقى المكالمات مع هذا الرقم في السجلّ', button('إزالة', 'phone.contacts.remove', 'danger', icon='trash', name='إزالة ليلى حداد'), last=True))
          + note('جهات الاتصال على هذا الجهاز فقط، لكل مستخدم على حدة. الاسم والرقم فقط في هذه المرحلة.') + '</section>')
done('الهاتف – جهات الاتصال', 320, 200, phone(lpane + detail), '1.8 · B24', 'Telefon · Kontakte · dunkel · Arabisch: Reiter Wählen/Anrufe/Kontakte, Liste nach Buchstaben mit Suche, Karte mit Anrufen, Video, Ändern, Entfernen (gebaut, ohne Tafel)')

draft('CompactContacts')
fab = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s4}; z-index: 4">{button("جهة اتصال جديدة", "phone.contacts.add", "primary", icon="plus")}</div>'
cct = apptitle('جهات الاتصال', None, '') + ptabs('contacts') + searchbox('ابحث بالاسم أو الرقم', 'phone.contacts.search', width='100%') + card(clist())
done('الهاتف – جهات الاتصال (هاتف)', PW, PH, statusbar() + screen(cct) + fab + gesturebar(), '1.8 · B24', 'Telefon · Kontakte · kompakt · dunkel · Arabisch: Liste → Seite, neuer Kontakt als Knopf unten')

# =====================================================================================================
# 4.1c – Kamera: Systemfrage „Mikrofon“ beim ersten Videoaufnehmen
# =====================================================================================================
def cam_modes(active):
    return radiogroup(L('فيمَ تُستخدم الكاميرا', 'What the camera is for'), ''.join(
        f'<button role="radio" aria-checked="{"true" if k == active else "false"}"{act("camera.mode", n)}{"" if k == active else " tabindex=\"-1\""} style="height: {tgt}; padding: 0 {s3}; border-radius: {r_round}; background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>'
        for k, n in (('photo', L('صورة', 'Photo')), ('video', L('فيديو', 'Video')), ('doc', L('مستند', 'Document')))))
def viewfinder():
    return f'<div aria-hidden="true" style="flex: 1; min-height: 0; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic("video")}</div>'
def rec_button():
    lab = L('بدء تسجيل الفيديو', 'Start recording')
    return f'<button{act("camera.record", lab)} aria-label="{lab}" style="width: {g(16)}; height: {g(16)}; border-radius: {r_round}; border: {RING} solid {t.text}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center"><span style="width: {g(10)}; height: {g(10)}; border-radius: {r_round}; background: {t.danger}"></span></button>'
draft('CompactCameraMic')
cam = (f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center; padding: {s2} 0">{rec_button()}</div>')
ask = bottom_sheet('السماح للكاميرا باستخدام الميكروفون؟', f'<div style="display: flex; align-items: center; gap: {s3}">{lead("mic")}<div style="flex: 1">{h2("السماح للكاميرا باستخدام الميكروفون؟", f20)}</div></div>'
                   + sub('لتسجيل الصوت مع الفيديو. يظهر مؤشّر الميكروفون في شريط الحالة ما دام التسجيل جارياً.')
                   + system_line('سؤال من النظام · يمكنك تغيير ذلك في الإعدادات › الخصوصية والأمان')
                   + big('السماح', 'perm.allow', 'primary', icon='mic') + big('عدم السماح', 'perm.deny', name='عدم السماح: فيديو بلا صوت'))
done('الهاتف – الكاميرا والميكروفون', PW, PH, statusbar() + screen(apptitle('الكاميرا') + cam) + gesturebar() + ask,
     '4.1c', 'Kamera · kompakt · dunkel · Arabisch: Systemfrage beim ersten Video „Mikrofon erlauben?“ (Entscheidung 21.12.), Ablehnen = Video ohne Ton')

draft('CameraMic', 'light', False)
cam2 = main_(f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center">{rec_button()}</div>')
q = dialog('Allow Camera to use the microphone?', 'To record sound with the video. The microphone indicator shows in the bar while recording.',
           button('Don\'t allow', 'perm.deny', name='Don\'t allow: video without sound') + button('Allow', 'perm.allow', 'primary', icon='mic'),
           live=f'<div style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("lock", True)}<span>Question of the system · change it later in Settings › Privacy and security</span></div>')
done('Camera – microphone', W, H, appwindow('Camera', cam2, overlay=q), '4.1c', 'Kamera · Desktop · hell · Englisch: dieselbe Systemfrage als Dialog des Systems')

# =====================================================================================================
# checks, layout, click list, index
# =====================================================================================================
import check as _check
NAMES = gen.order[FIRST:]
# The self-check of design/boards (check.py) lags behind gen.py in places (Arabic type offset, app symbol colours,
# icon size inside app symbols): the same findings appear on every approved board. Only findings that no approved
# board has count here.
BASELINE = set()
for n in gen.order[:FIRST]:
    b = gen.boards[n]
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(open(os.path.join(BOARDS, 'project', n), encoding='utf-8').read())
    BASELINE |= set(p.err)
TOKEN_COLOURS = {v.upper() for th in gen.TOK['theme'].values() for v in th.values() if isinstance(v, str)}
AR_SIZES = {v + gen.TOK['type']['arabic_offset'] for v in gen.TOK['type']['sizes']}
def lagging(m):
    c = re.match(r'colour (#[0-9A-F]{6}) not a token', m)
    f = re.match(r'font-size: (\d+)px is not derivable', m)
    return bool(c and c.group(1) in TOKEN_COLOURS) or bool(f and int(f.group(1)) in AR_SIZES)
ref = _check.skeleton(open(os.path.join(BOARDS, 'project', 'Main.dc.html'), encoding='utf-8').read())
fails = []
for n in NAMES:
    b = gen.boards[n]; s = open(os.path.join(OUT, n), encoding='utf-8').read()
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(s); p.close()
    if p.stack: p.e('unclosed tags: %s' % p.stack)
    if _check.skeleton(s) != ref: p.e('file skeleton differs from the approved boards')
    if p.clicks != len(gen.CLICKS[n]): p.e('click register (%d) and HTML (%d) differ' % (len(gen.CLICKS[n]), p.clicks))
    fails += ['%s: %s' % (n, m) for m in sorted(set(p.err) - BASELINE) if not lagging(m)]
src = open(os.path.abspath(__file__), encoding='utf-8').read()
for pat, what_ in ((r'\d\s*px', 'px literal'), (r'#[0-9A-Fa-f]{6}\b', 'hex colour'), (r'rgba?\(', 'rgb function'), (r'font-size: \d', 'font size literal')):
    for m in re.finditer(pat, src):
        fails.append('entwuerfe.py: %s: %s' % (what_, src[max(0, m.start() - 20):m.end() + 5].replace('\n', ' ')))
bad_ar = [w for w in _check.BANNED_AR for n in NAMES if gen.boards[n]['rtl'] and re.search(w, open(os.path.join(OUT, n), encoding='utf-8').read())]
fails += ['banned wording: %s' % w for w in bad_ar]

# mark every file as a draft (after the skeleton check): status in the <title> and a meta line
for n in NAMES:
    f = os.path.join(OUT, n); s = open(f, encoding='utf-8').read()
    rows_, text_ = META[n]
    s = s.replace('<title>', '<title>FREIGEGEBEN vom Inhaber 21.12.2026 · ', 1)
    s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="freigegeben vom Inhaber 21.12.2026; umsetzung offen; OFFEN-PLAN %s">' % rows_, 1)
    open(f, 'w', encoding='utf-8').write(s)

GAP_X, GAP_Y = 80, 120
layout = {}; y = 0
for r_ in sorted({gen.boards[n]['row'] for n in NAMES}):
    x = 0; hmax = 0
    for n in NAMES:
        b = gen.boards[n]
        if b['row'] != r_: continue
        layout[n] = dict(x=x, y=y, w=b['w'], h=b['h'], title=b['title']); x += b['w'] + GAP_X; hmax = max(hmax, b['h'])
    y += hmax + GAP_Y
json.dump(layout, open(os.path.join(DRAFTS, 'boards-layout.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)

lines = ['# Tafel-Entwürfe – Klickverzeichnis', '', '**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.', '',
         '**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),',
         'nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.',
         'Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.', '',
         'Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).', '',
         'Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).', '',
         '| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |', '|---|---|---|---|---|']
for n in NAMES:
    rows_, text_ = META[n]
    lines.append('| [%s](vorschau/%s.png) | %s | %s | %d | freigegeben 21.12.2026, Umsetzung offen |' % (n[:-8], n[:-8], rows_, text_.replace('|', '/'), len(gen.CLICKS[n])))
lines += ['', '## Neue Symbole (noch nicht in `ultar-ui`)', '', '| Name | Bedeutung | Pfad (24er Raster) |', '|---|---|---|']
lines += ['| `%s` | %s | `%s` |' % (k, m, d) for k, (d, m) in NEW_ICONS.items()]
total = 0
for n in NAMES:
    rows = gen.CLICKS[n]; total += len(rows)
    lines += ['', '## %s (%d)' % (n[:-8], len(rows)), '', '| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |', '|---|---|---|---|---|']
    for i, (lab, a) in enumerate(rows, 1):
        st = 'vorhanden' if a in APPROVED else 'NEU (%s, Definition freigegeben)' % NEW[a][1]
        lines.append('| %d | %s | `%s` | %s | %s |' % (i, lab.replace('|', '/'), a, _actions.ACTIONS[a][0].replace('|', '/'), st))
used_new = {a for n in NAMES for _, a in gen.CLICKS[n] if a in NEW}
assert used_new == set(NEW), 'draft actions defined but unused: %s' % sorted(set(NEW) - used_new)
lines.insert(6, '')
lines.insert(6, 'Gesamt: **%d Tafeln, %d klickbare Elemente**, davon %d neue Aktionen.' % (len(NAMES), total, len(NEW)))
open(os.path.join(DRAFTS, 'KLICKS.md'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')

warn = THEMES['dark'].warn
cards_ = ''.join(f'<figure><figcaption><b>FREIGEGEBEN vom Inhaber 21.12.2026</b> · Umsetzung offen · <code>{n[:-8]}</code> · OFFEN-PLAN {META[n][0]}<br>{META[n][1]}</figcaption>'
                 f'<a href="project/{n}"><img loading="lazy" src="vorschau/{n[:-8]}.png" alt="{n[:-8]}"></a></figure>' for n in NAMES)
open(os.path.join(DRAFTS, 'index.html'), 'w', encoding='utf-8').write(
    '<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Ultar OS – Tafeln (freigegeben 21.12.2026, Umsetzung offen)</title>'
    f'<style>body{{margin:0;padding:2em;font-family:"Noto Sans",sans-serif;background:{THEMES["dark"].ground};color:{THEMES["dark"].text}}}'
    f'figure{{margin:0 0 3em}}figcaption{{padding:.6em 1em;border-inline-start:.4em solid {warn};margin-bottom:.6em}}img{{max-width:100%;border:{HAIR} solid {THEMES["dark"].line}}}a{{color:{THEMES["dark"].accent_text if hasattr(THEMES["dark"], "accent_text") else THEMES["dark"].acctext}}}</style></head>'
    f'<body><h1>Ultar OS – Tafeln (freigegeben 21.12.2026)</h1><p>{len(NAMES)} Tafeln für blockierte Zeilen in <code>docs/OFFEN-PLAN.md</code>, alle freigegeben vom Inhaber am 21.12.2026; Umsetzung offen (Ablauf in <code>KLICKS.md</code>). Klick auf ein Bild öffnet die Tafel selbst; Klickverzeichnis: <code>KLICKS.md</code>.</p>{cards_}</body></html>')

for m in fails: print('FAIL', m)
print('entwuerfe: %d boards, %d clickable elements, %d new actions, %d new icons, %d failures' % (len(NAMES), total, len(NEW), len(NEW_ICONS), len(fails)))
sys.exit(1 if fails else 0)
