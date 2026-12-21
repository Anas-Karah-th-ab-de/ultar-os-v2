# Helper surfaces approved by the owner on 21.12.2026 (TAF-1 drafts, moved here with their code by UI-5):
# HelperMemory, CompactHelperMemory (5.3a, Settings › Assistant › "What the helper knows"),
# HelperModelSheet (5.14b, the model card of the helper's sheet: platform/ultar-desktop/src/view/helper_model.rs),
# InstallerModelTier, InstallerModelSource (5.14c, platform/ultar-installer-ui/src/view/assistant.rs).
# Only bricks of gen.py, only tokens. Contract: system/core/ultar-bus/src/messages/agent_memory.rs ·
# code: apps/ultar-settings/src/view/memory.rs · notes: docs/integration/ultar-agentd.md
from gen import *
from b3 import settings
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import big, system_line
from b4 import frame
import b1
W, H = 360, 225
ROW = 12


def crumbhead(back_label, back_act, title, subtext='', end=''):
    return f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn(back_label, "back", back_act)}<div style="flex: 1">{h1(title)}{sub(subtext) if subtext else ""}</div>{end}</div>'


# =====================================================================================================
# 5.3a – "What the helper knows" (Settings › Assistant)
# =====================================================================================================
def mem_row(text, meta, state=None, editing=False, last=False):
    if editing:
        ctl = f'<div style="display: flex; align-items: flex-end; gap: {s2}; flex: 1">{field("نص الملاحظة", "assistant.memory.field", value=text, show_label=False)}{button("إلغاء", "assistant.memory.cancel")}{button("حفظ", "assistant.memory.save", "primary")}</div>'
        return f'<div style="min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s4}; border-bottom: {"none" if last else HAIR + " solid " + t.line}; background: {t.hover}">{ctl}</div>'
    end = (state or '') + button('تعديل', 'assistant.memory.edit', 'quiet', name='تعديل: ' + text) + button('نسيان', 'assistant.memory.forget', 'quiet', name='نسيان: ' + text)
    return row(text, meta, f'<div style="display: flex; align-items: center; gap: {s2}">{end}</div>', last=last)
begin('HelperMemory.dc.html')
notes_ = card(cardhead('الملاحظات', 'حفظها المساعد لأنك طلبت «تذكّر …»')
              + mem_row('رمز باب المكتب يتغيّر كل شهر', 'حُفظت 18 كانون الأول')
              + mem_row('سامر يفضّل الاتصال بعد الساعة 17:00', 'حُفظت 12 كانون الأول', editing=True)
              + mem_row('مقاس ورق الطابعة في المكتب A4', 'حُفظت 2 كانون الأول', last=True))
tasks_ = card(cardhead('المهامّ والتذكيرات', 'التذكير يظهر مرة واحدة، لا والشاشة مقفلة ولا في وضع التخفّي')
              + mem_row('الاتصال بالبنك', 'مستحقّة اليوم 17:30 · سيُذكّرك المساعد', badge('مفتوحة', 'info', 'clock'))
              + mem_row('إرسال تقرير الربع الرابع', 'أُنجزت أمس', badge('منجزة', 'ok', 'check'), last=True))
mem = (crumbhead('رجوع إلى المساعد', 'assistant.back', 'ما يعرفه المساعد', 'لا يحفظ المساعد شيئاً من تلقاء نفسه. كل شيء هنا يبقى على هذا الجهاز.', button('نسيان الكل', 'assistant.memory.clear', 'danger', icon='trash'))
       + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: {s4}">{notes_}{tasks_}</div><div style="width: {g(96)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
       + hint('info', 'النسيان يسأل في نافذة النظام', 'لا يستطيع المساعد نفسه أن يغيّر هذه القائمة أو يحذفها دون طلبك.')
       + hint('warn', 'القائمة مشتركة على هذا الجهاز', 'لا يفرّق المساعد بعد بين الأشخاص الذين يستعملون الجهاز.') + '</div></div>')
out('Ultar OS – ما يعرفه المساعد', W, H, settings('spark', mem), 'Einstellungen › Assistent › „Was der Helfer weiß“ · dunkel · Arabisch: Notizen und Aufgaben lesen, eine Zeile ändern (offen), einzeln/alle vergessen (Systemdialog) · OFFEN-PLAN 5.3a', ROW)

begin('CompactHelperMemory.dc.html', 'light')
cmem = (apptitle('ما يعرفه المساعد', 'assistant.back') + sub('لا يحفظ المساعد شيئاً من تلقاء نفسه.')
        + card(cardhead('الملاحظات') + mem_row('رمز باب المكتب يتغيّر كل شهر', '18 كانون الأول') + mem_row('مقاس ورق الطابعة A4', '2 كانون الأول', last=True))
        + card(cardhead('المهامّ') + mem_row('الاتصال بالبنك', 'اليوم 17:30', last=True)) + '<div style="flex: 1"></div>' + big('نسيان الكل', 'assistant.memory.clear', 'danger', icon='trash'))
out('الهاتف – ما يعرفه المساعد', PW, PH, statusbar() + screen(cmem) + gesturebar(), 'Kompakt · hell · Arabisch: „Was der Helfer weiß“ als Seite mit Zurück · OFFEN-PLAN 5.3a', ROW)


# =====================================================================================================
# 5.14b – the model card in the helper's sheet (with "Remove")
# =====================================================================================================
def tier(title, text, on, fit, role='ok', state='', a='model.tier'):
    b = f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge(fit, role, {"ok": "check", "warn": "warning", "danger": "block", "info": "info"}[role])}</span>'
    if state == 'disabled':
        return f'<span style="display: block; {DIM}">{radiocard(title, text, on, a, grow=False, body=b)}</span>'
    return radiocard(title, text, on, a, grow=False, body=b)
begin('HelperModelSheet.dc.html')
tiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب')
                   + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★')
                   + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي (16 GB من 32 GB)', 'danger', 'disabled'), column=True)
installed_card = card(row('مثبَّت الآن: قياسي', '5.8 GB في /data/ultar/models · موقَّع من KM Code Craft', button('إزالة', 'model.remove', 'danger', icon='trash', name='إزالة النموذج القياسي'), last=True, icon='chip'))
msheet = sheet('المساعد', f'<div style="display: flex; align-items: center; gap: {s2}"><span style="display: inline-flex; color: {t.acctext}">{ic("spark")}</span><div style="flex: 1">{h2("المساعد يفكّر على هذا الجهاز")}{sub("16 GB ذاكرة · Intel Arc · 412 GB متاحة")}</div>{ibtn("ما يصل إليه المساعد", "gear", "helper.settings")}</div>'
               + tiers + installed_card + system_line('التثبيت والإزالة يسألان في نافذة النظام · الحزم موقَّعة وتُفحص قبل الاستعمال')
               + f'<div style="display: flex; gap: {s2}; justify-content: flex-end">{button("لاحقاً", "model.later", "quiet")}{button("تثبيت قياسي", "model.install", "primary", icon="download")}</div>', 128)
out('Ultar OS – المساعد: النموذج', W, H, b1.files_window(40, 30) + b1.desk_icons(6) + bottombar(running=(('files', 1),), active='files') + msheet,
    'Helfer-Blatt (Super+H) · dunkel · Arabisch: dieselbe Modellkarte wie in Einstellungen › Assistent – Stufen mit Passung, nicht passende deaktiviert mit Grund, installiertes Modell mit „Entfernen“ · OFFEN-PLAN 5.14b', ROW)



# =====================================================================================================
# 5.14c – installer, step 8 › Assistant: size and source of the model packs
# =====================================================================================================
begin('InstallerModelTier.dc.html')
I_T = 'installer.model.tier'
itiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب', a=I_T) + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★', a=I_T)
                    + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي', 'danger', 'disabled', a=I_T) + tier('ممتاز · 48 GB', 'للأجهزة ذات بطاقة رسوميات كبيرة', False, 'لا توجد بطاقة رسوميات مناسبة', 'danger', 'disabled', a=I_T), column=True)
icontent = (f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{itiers}</div><div style="width: {g(90)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
            + card(row('هذا الجهاز', '16 GB ذاكرة · Intel Arc · 412 GB متاحة على القرص', '', last=True, icon='device'))
            + card(row('التحكّم الصوتي «Hey KM»', 'يضيف نموذج الصوت · 0.4 GB', switch(True, 'التحكّم الصوتي', 'installer.model.voice'), last=True, icon='mic'))
            + note('يُقترح الحجم من الذاكرة والرسوميات والمساحة. يمكن تغييره لاحقاً في الإعدادات › المساعد.') + '</div></div>')
out('تثبيت Ultar OS – المساعد: الحجم', 320, 200, frame(7, 'المساعد: حجم النموذج', 'اختر حجم النموذج اللغوي الذي يعمل على هذا الجهاز دون إنترنت.', icontent, foot_info=sub('المجموع مع المكوّنات: 9.4 GB')),
    'Installer · Schritt Komponenten › Assistent: Stufe wählen (Empfehlung nach Speicher/Grafik/Platz, nicht passende deaktiviert mit Grund), Sprachsteuerung „Hey KM“ · OFFEN-PLAN 5.14c', ROW)

begin('InstallerModelSource.dc.html')
src = radiogroup('مصدر النموذج', radiocard('من ذاكرة التثبيت', 'وُجد المجلد ultar-models على KINGSTON · قياسي 5.8 GB · لا حاجة إلى الإنترنت', True, 'installer.model.source', grow=False,
                                           body=f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge("موقَّع من KM Code Craft", "ok", "secure")}{badge("الأسرع", "info", "info")}</span>')
                 + radiocard('من خادم Ultar', 'يُحمَّل بعد التثبيت عند أول اتصال بالإنترنت · يُستأنف إذا انقطع', False, 'installer.model.source', grow=False)
                 + radiocard('لاحقاً', 'يعمل المساعد من دليل الاستخدام دون نموذج حتى تختار في الإعدادات › المساعد', False, 'installer.model.source', grow=False), column=True)
out('تثبيت Ultar OS – المساعد: المصدر', 320, 200, frame(7, 'المساعد: من أين يأتي النموذج؟', 'كل حزمة موقَّعة وتُفحص قبل النسخ، مهما كان المصدر.', src + hint('info', 'لا شيء يُرسل عن جهازك', 'يُطلب من الخادم الحزمة المختارة فقط.')),
    'Installer · Schritt Komponenten › Assistent: Quelle wählen (Installations-Stick mit `ultar-models/` ohne Netz, Ultar-Server, später) · OFFEN-PLAN 5.14c', ROW)

