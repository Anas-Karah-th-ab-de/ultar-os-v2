# Gebaute Apps und Datensicherung: die Anzeige „wird gespeichert“ (9.15), die Rechtschreibung in Dokument und Tabelle (11.23 d),
# Tabelle einlesen und Code scannen in einer gebauten App (11.13), die App Datensicherung (11.23 b).
# Vom Inhaber freigegeben am 25.12.2026.
from gen import *
from b8 import statusbar, gesturebar, screen, PW
from b17 import editor, muted
from b18 import stack, line

MW, MH = 240, 160     # mittel (Fenster 960 × 640)
board = boards_of(21)


def end(*buttons):
    return f'<div style="display: flex; justify-content: flex-end; gap: {s2}">{"".join(buttons)}</div>'


# ---------- 9.15: wird gespeichert ----------
@board('9.15')
def EditorSaving():
    begin_('EditorSaving')
    body = editor([('Einkauf.txt', False), ('notizen.md', True, True)], ['x# Notizen', '', '- **eins**', '- zwei'])
    was = tx('سطر 1، عمود 2 · UTF-8 · LF')
    assert was in body
    done_('محرر النصوص', MW, MH, body.replace(was, was + tx(' · يجري حفظ «notizen.md»، ثم يُغلق …')),
          'Texteditor · dunkel · Arabisch: Speichern läuft im Hintergrund, die Statuszeile sagt es; getippt werden kann weiter. Wer dabei schließt, liest „danach wird geschlossen“. Dokument und Tabelle zeigen dieselbe Zeile')


# ---------- 11.23 d: Rechtschreibung ----------
def spelling(word, where, before, after, offers):
    said = f'<span>{tx(before)}<span style="font-weight: {w6}">{tx(word)}</span>{tx(after)}</span>'
    offers = line(*[button(o, 'spell.take') for o in offers], wrap=True)
    ask = button(L('إغلاق', 'Close'), 'spell.close') + button(L('تجاهل', 'Ignore'), 'spell.ignore') + button(L('تخطٍّ', 'Skip'), 'spell.skip', 'primary')
    return dialog(L('التدقيق الإملائي', 'Spelling'), '', ask, live=stack(tx(L('ليست في القاموس: ', 'Not in the dictionary: ') + word), muted(where) if where else '', said, offers))


@board('11.23')
def DocSpell():
    begin_('DocSpell')
    lines = ''.join(f'<p style="margin: 0">{tx(x)}</p>' for x in ('السادة الكرام،', 'نشكركم على رسالتكم ونؤكد لكم المواعد التالي.', 'مع أطيب التحيات'))
    paper = f'<div style="flex: 1; background: {t.raised}; display: flex; justify-content: center; padding: {s5}"><div style="width: {g(150)}; background: {t.surface}; padding: {s6}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s3}">{lines}</div></div>'
    ask = spelling('المواعد', '', 'ونؤكد لكم ', ' التالي', ('الموعد', 'المواعيد'))
    done_('المستندات', MW, MH, appwindow('رسالة.docx', paper, overlay=ask),
          'Dokument · dunkel · Arabisch: F7 geht einmal um das ganze Dokument, ab der Schreibmarke, durch Absätze und Tabellen; ein Vorschlag behält das Format')


@board('11.23')
def SheetSpell():
    begin_('SheetSpell', 'light', False)
    cell = lambda x, head=False: f'<td style="border: {HAIR} solid {t.line}; padding: 0 {s2}; height: {ic_l}; color: {t.mute if head else t.text}; min-width: {g(20)}">{x}</td>'
    rows = [('', 'A', 'B', 'C'), ('1', 'Artikel', 'Amount', 'Note'), ('2', 'Screw M4', '250', 'hello the wrold'), ('3', 'Marker', '12', '')]
    grid = ''.join('<tr>' + ''.join(cell(c, i == 0 or r == 0) for i, c in enumerate(row_)) + '</tr>' for r, row_ in enumerate(rows))
    table_ = f'<div style="flex: 1; background: {t.surface}"><table aria-label="Sheet" style="border-collapse: collapse; font-size: {f12}">{grid}</table></div>'
    done_('Workbooks', MW, MH, appwindow('Stock.xlsx', table_, overlay=spelling('wrold', 'Stock, cell C2', 'hello the ', '', ('world',))),
          'Tabelle · hell · Englisch: dieselbe Frage nennt Blatt und Zelle; Formeln und Zahlen werden nicht geprüft')


# ---------- 11.13: gebaute App ----------
def stock(overlay=''):
    form = stack(*[field(x, 'kit.field', fit=True) for x in (L('المادة', 'Article'), L('الرمز', 'Code'), L('المخزون', 'Stock'))])
    find = f'<div style="display: flex; align-items: flex-end; gap: {s2}">{field(L("الرمز", "Code"), "kit.code", width=g(60))}{button(L("مسح بالكاميرا", "Scan with the camera"), "kit.scan")}{button(L("بحث", "Find"), "kit.find")}</div>'
    tools = line(button(L('حفظ', 'Save'), 'kit.save', 'primary'), button(L('قراءة جدول', 'Read a sheet'), 'kit.import'))
    body = f'<main style="flex: 1; padding: {s4}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}">{find}{form}{tools}</main>'
    return appwindow(L('المخزن', 'Stock'), body, overlay=overlay)


@board('11.13')
def KitImport():
    begin_('KitImport')
    said = stack(f'<span style="font-weight: {w6}">{ltr("Bestand 2026.xlsx")}</span>', *[f'<span style="color: {t.mute}">{tx(x)}</span>' for x in (
        'إدخالان جديدان.', '3 إدخالات موجودة مسبقًا وتبقى كما هي.', 'هذه الأسطر لا تناسب الحقول وتُترك: 5, 9', 'لا حقل في التطبيق لهذه الأعمدة: Farbe')])
    ask = dialog('قراءة جدول', '', button('إلغاء', 'kit.import.leave') + button('إضافة', 'kit.import.take', 'primary'), live=said)
    done_('المخزن', MW, MH, stock(ask), 'Gebaute App (Vorlage Lager) · dunkel · Arabisch: die gewählte Tabelle ist gelesen; nichts ist übernommen, bevor die Person es sagt')


@board('11.13')
def KitScan():
    begin_('KitScan', 'light', False)
    picture = f'<div role="img" aria-label="Camera picture" style="flex: 1; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic("video")}</div>'
    body = f'<main style="flex: 1; padding: {s4}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}">{tx("Hold the code still in front of the camera.")}{picture}{end(button("Cancel", "kit.scan.stop", "primary"))}</main>'
    done_('Stock', MW, MH, appwindow('Stock', body), 'Gebaute App · hell · Englisch: die Kamera liest einen Strich- oder QR-Code; er zählt, wenn ihn zwei Bilder nacheinander zeigen, dann ist sie wieder frei')


@board('11.13')
def BuilderNameTaken():
    begin_('BuilderNameTaken', 'light', False)
    said = f'<span style="color: {t.danger}">{tx("Somebody else already built an app called “Lager” on this device. Your app needs another name.")}</span>'
    steps = f'<div style="display: flex; gap: {s2}">{button("Check", "appbuilder.check")}{button("Build package", "appbuilder.build", "primary")}{button("Install for testing", "appbuilder.install")}</div>'
    body = f'<main style="flex: 1; padding: {s5}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}"><div>{field("Project folder", "appbuilder.project", "/documents/Apps/lager")}</div>{steps}{said}<div>{button("Install as “Lager 2”", "appbuilder.rename", "primary")}</div></main>'
    done_('App Builder', MW, MH, appwindow('App Builder', body), 'App-Builder · hell · Englisch: der Name gehört auf diesem Gerät schon der App einer anderen Person; angeboten wird ein anderer, unter dem sie daneben eingebaut wird')


# ---------- 11.23 b: Datensicherung ----------
def column(inner, overlay=''):
    body = f'<main style="flex: 1; padding: {s4}; box-sizing: border-box; display: flex; justify-content: center"><div style="width: {g(160)}; max-width: 100%; display: flex; flex-direction: column; gap: {s4}">{inner}</div></main>'
    return appwindow(L('النسخ الاحتياطي', 'Backup'), body, overlay=overlay)


def lines(*texts):
    return stack(*[f'<span style="color: {t.mute}">{tx(x)}</span>' for x in texts], gap=s1)


@board('11.23')
def BackupStart():
    begin_('BackupStart')
    done_('النسخ الاحتياطي', MW, MH, column(empty('backup', 'لا نسخة احتياطية بعد', 'تُحفَظ ملفاتك مشفّرةً على قرص، وتبقى إصداراتها السابقة إن حُذف شيء أو كُتب فوقه.',
          button('فتح نسخة موجودة', 'backup.other') + button('إعداد نسخة احتياطية', 'backup.setup', 'primary'))),
          'Datensicherung · dunkel · Arabisch: noch keine; einrichten oder eine öffnen, die schon auf einem Laufwerk liegt')


def areas():
    rows = ''.join(checkrow(x, 'backup.area', on) for x, on in ((L('المستندات', 'Documents'), True), (L('الصور', 'Pictures'), True), (L('الفيديو', 'Videos'), False), (L('المجلد الشخصي', 'Home folder'), True)))
    return (h2(L('ما يُنسخ', 'What is backed up'), f14) + f'<div>{rows}</div>'
            + sub(L('لا تشمل بيانات التطبيقات ولا البرامج ولا الإعدادات.', 'Data of apps, programs and settings are not part of it.')))


def others():
    rows = ((L('laptop', 'laptop'), L('12 إصدارًا من 03/03/2026 إلى 08/05/2026، أحدثها 48.2 غيغابايت', '12 versions from 03/03/2026 to 08/05/2026, latest 48.2 GB')),
            (L('جهاز بلا اسم', 'Device without a name'), L('إصدار واحد من 19/12/2025، 31.0 غيغابايت', '1 version from 19/12/2025, 31.0 GB')))
    lines_ = ''.join(row(name, what, button(L('إزالة', 'Remove'), 'backup.others.remove'), last=i == 1) for i, (name, what) in enumerate(rows))
    return (h2(L('أجهزة أخرى', 'Other devices'), f14) + card(lines_)
            + sub(L('تبقى إصدارات الأجهزة الأخرى حتى تزيلها. وإن أُعِدّ هذا الجهاز من جديد فإصداراته السابقة هنا أيضًا.',
                    'The versions of other devices stay until you remove them. If this device was set up anew, its earlier ones are listed here too.')))


def standing():
    return (h2(L('النسخ الاحتياطي', 'Backup'), f20)
            + lines(L('آخر نسخ: 25/12/2026 21:00', 'Last backed up: 25/12/2026 21:00'), L('1,204 ملفات', '1,204 files'), L('جديد على القرص: 38.2 ميغابايت', 'New on the drive: 38.2 MB'), L('القرص: STICK، موصول', 'Drive: STICK, connected'))
            + line(button(L('انسخ الآن', 'Back up now'), 'backup.now', 'primary'), button(L('استعادة ملفات', 'Bring files back'), 'backup.versions'), button(L('فحص', 'Check'), 'backup.check'), wrap=True)
            + h2(L('تلقائيًا', 'By itself'), f14) + lines(L('كل يوم عند 21:00. إن لم يكن القرص موصولًا حينها فعندما يعود.', 'Every day at 21:00. If the drive is not connected then, as soon as it is back.'), L('تبقى أحدث 10 إصدارات.', 'The newest 10 versions are kept.'))
            + line(button(L('الإعدادات', 'Settings'), 'backup.settings')) + areas()
            + others() + line(button(L('إعداد نسخة أخرى', 'Set up another backup'), 'backup.setup', 'quiet'), button(L('فتح نسخة موجودة', 'Open an existing one'), 'backup.other', 'quiet'), wrap=True))


@board('11.23')
def BackupHome():
    begin_('BackupHome', 'light', False)
    done_('Backup', MW, 275, column(standing()), 'Datensicherung · hell · Englisch: wie es steht, was gesichert wird und wann von selbst; „Andere Geräte“ steht nur da, wenn ihre Fassungen in der Sicherung liegen; ohne Laufwerk sind die Knöpfe aus und eine Zeile sagt, welches fehlt')


@board('11.23')
def BackupRemove():
    begin_('BackupRemove')
    ask = dialog('إزالة إصدارات laptop؟', 'يُحذف 12 إصدارًا من 03/03/2026 إلى 08/05/2026، ولا تمكن بعدها استعادة شيء منها. تبقى إصدارات هذا الجهاز.', button('إزالة', 'backup.others.forget', 'danger') + button('إبقاء', 'backup.others.keep'))
    done_('النسخ الاحتياطي', MW, 275, column(standing(), ask), 'Datensicherung · dunkel · Arabisch: Rückfrage, bevor die Fassungen eines anderen Geräts gehen; entfernt wird nur, was hier genannt ist')


@board('11.23')
def CompactBackup():
    begin_('CompactBackup')
    page_ = f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s4}">{standing()}</div>'
    done_('Ultar OS – الهاتف: النسخ الاحتياطي', PW, 320, statusbar() + screen(page_) + gesturebar(), 'Handy · dunkel · Arabisch: dieselbe Seite')


@board('11.23')
def BackupVersions():
    begin_('BackupVersions')
    versions = radiogroup('الإصدار', radiocard('25/12/2026 21:00', '2.4 غيغابايت', True, 'backup.version', grow=False) + radiocard('24/12/2026 21:00', '2.4 غيغابايت', False, 'backup.version', grow=False), column=True)
    folders = radiogroup('ماذا', ''.join(radiocard(x, '', on, 'backup.folder', grow=False) for x, on in (('المستندات', True), ('الصور', False))), column=True)
    done_('النسخ الاحتياطي', MW, 175, column(h2('استعادة ملفات', f20) + h2('الإصدار', f14) + versions + h2('ماذا', f14) + folders + sub('تُحفظ الملفات في مجلد جديد ضمن مستنداتك، ويبقى ما فيها كما هو.')
          + end(button('رجوع', 'backup.back'), button('استعادة', 'backup.restore', 'primary'))),
          'Datensicherung · dunkel · Arabisch: Fassung und Bereich wählen; was zurückkommt, überschreibt nichts')


@board('11.23')
def BackupRunning():
    begin_('BackupRunning', 'light', False)
    ask = dialog('It is still running', 'Closing cancels it. The versions there are already stay as they are.', button('Cancel and close', 'backup.quit', 'danger') + button('Let it run', 'backup.goon'))
    done_('Backup', MW, MH, column(h2('Files are being backed up', f20) + progress('Progress', 42) + sub('Keep the drive connected and this window open.') + end(button('Cancel', 'backup.stop')), ask),
          'Datensicherung · hell · Englisch: ein Lauf mit Fortschritt; wer das Fenster dabei schließt, wird gefragt')
