# Assistant › Routines (OFFEN-PLAN 5.10): HelperFlows – the routines with on/off and their page, the dialog
# "New routine" with the four triggers the owner allowed (21.12.2026: time, new file in a folder, device,
# message – the message with its warning). Approved by the owner 21.12.2026 (design/entwuerfe, PR #199);
# moved here with its code. Only bricks of gen.py, only tokens.
# Contract: system/core/ultar-bus/src/messages/agent_flows.rs · notes: docs/archiv/integration/ultar-agentd.md
from gen import *
from b3 import settings
W, H = 360, 225


def crumbhead(back_label, back_act, title, subtext='', end=''):
    return f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn(back_label, "back", back_act)}<div style="flex: 1">{h1(title)}{sub(subtext) if subtext else ""}</div>{end}</div>'


def kind_box(icon):
    return f'<span style="width: {tgt}; height: {tgt}; flex: none; border-radius: {r_ctl}; background: {t.raised}; border: {HAIR} solid {t.line}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center; color: {t.mute}">{ic(icon, True)}</span>'


def trig(icon, title, text, on, body='', warn=False):
    extra = (f'<span style="display: flex; align-items: center; gap: {s1}; padding-top: {s1}; font-size: {f12}; color: {t.warn}">{ic("warning", True)}<span>{tx(text)}</span></span>' if warn else '') + body
    return radiocard(title, '' if warn else text, on, 'assistant.flow.trigger', grow=False, body=extra)


begin('HelperFlows.dc.html')
flows = card(cardhead('الإجراءات', 'ما تطلبه مراراً يحفظه المساعد كإجراء. الخطوات الخطرة تسأل في كل تشغيل.', button('إجراء جديد', 'assistant.flow.new', 'primary', icon='plus'))
             + row('صباح المكتب', 'كل يوم 7:30 · الصوت 20، الواي فاي مفعَّل · آخر تشغيل اليوم', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "صباح المكتب", "assistant.flow.toggle")}{ibtn("فتح: صباح المكتب", "forward", "assistant.flow.open")}</div>', icon='clock')
             + row('فواتير جديدة', 'ملف جديد في المستندات › فواتير · يرتّبها حسب الشهر', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "فواتير جديدة", "assistant.flow.toggle")}{ibtn("فتح: فواتير جديدة", "forward", "assistant.flow.open")}</div>', icon='folder', last=True))
folder_pick = f'<div style="display: flex; align-items: center; gap: {s2}">{kind_box("folder")}<span style="flex: 1">{tx("المجلد المراقَب: المستندات › فواتير")}</span>{button("اختيار…", "assistant.flow.folder", name="اختيار المجلد المراقَب")}</div>'
choice = radiogroup('المشغّل', trig('clock', 'في وقت محدَّد', 'يومياً، أو كل عدد من الدقائق أو الساعات (5 دقائق على الأقل)', False)
                    + trig('folder', 'ملف جديد في مجلد', 'يرى المساعد اسم الملف ونوعه فقط، ولا يفتحه إلا بخطوة تسمح بها', True)
                    + trig('usb', 'توصيل جهاز', 'ذاكرة USB، أو جهاز بلوتوث، أو جهاز مقترن في الترابط', False)
                    + trig('message', 'رسالة جديدة', 'نصّ الرسالة لا يصبح أمراً أبداً: يقرأه المساعد كمعلومة، وكل خطوة بعده تسألك أولاً', False, warn=True), column=True)
dlg = dialog('إجراء جديد: متى يعمل؟', 'اختر ما يبدأ الإجراء. في الخطوة التالية تكتب بكلماتك ما يفعله.', button('إلغاء', 'assistant.flow.cancel') + button('التالي', 'assistant.flow.next', 'primary'), width=150, live=choice + folder_pick)
out('Ultar OS – إجراءات المساعد', W, H, settings('spark', crumbhead('رجوع إلى المساعد', 'assistant.back', 'إجراءات المساعد') + flows, dlg),
    'Einstellungen › Assistent › Abläufe · dunkel · Arabisch: Liste mit An/Aus, „Neuer Ablauf“ mit den vier erlaubten Auslösern (Zeit, Datei im Ordner, Gerät, Nachricht – Nachricht mit Warnung)', 11)
