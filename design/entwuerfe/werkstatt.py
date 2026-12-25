# Tafeln Welle 4, gebaute Apps und Datensicherung (Auftrag 25.12.2026): die Anzeige „wird gespeichert“ (9.15), die Rechtschreibung
# in Dokument und Tabelle (11.23 d), Tabelle einlesen und Code scannen in einer gebauten App (11.13), die App Datensicherung
# (11.23 b). Jede Tafel ist gebaut; „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder. Bausteine und Werte wie die
# freigegebenen Tafeln (design/boards/gen.py); aufgerufen von entwuerfe.py.
from gen import *
from b8 import statusbar, gesturebar, screen, PW, PH
from medien import editor, muted
from dateien import stack, line

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'spell.take': ('Puts this suggestion in place of the word; the format stays, and undo takes it back in one step. The next word follows.', '11.23'),
    'spell.close': ('Ends the spelling; what was changed stays (Escape does the same).', '11.23'),
    'spell.ignore': ('Leaves the word as it is, here and everywhere else in the document.', '11.23'),
    'spell.skip': ('Leaves the word as it is, only here. The next word follows.', '11.23'),
    'kit.import': ('Opens the Files window for a sheet (xlsx, ods, csv) whose rows this table of the app shall take.', '11.13'),
    'kit.import.take': ('Adds the new rows; what is there already stays as it is.', '11.13'),
    'kit.import.leave': ('Puts the sheet away; nothing is added.', '11.13'),
    'kit.scan': ('Shows the camera until it has read a code; the first time the system asks whether this app may use the camera. The row with the code is chosen, else a new one with it is begun.', '11.13'),
    'kit.scan.stop': ('Back to the screen; the camera is let go.', '11.13'),
    'kit.find': ('Chooses the row that has the typed code.', '11.13'),
    'kit.save': ('Keeps the row of the form.', '11.13'),
    'kit.code': ('The code to look for, typed.', '11.13'),
    'kit.field': ('A field of the row in the form.', '11.13'),
    'appbuilder.project': ('The folder of the app project, typed; Enter checks it.', '11.13'),
    'appbuilder.check': ('Checks the project and lists what is missing.', '11.13'),
    'appbuilder.build': ('Checks the project, packs it and signs it with the key of this device.', '11.13'),
    'appbuilder.install': ('Hands the built package to the launcher; an administrator agrees in the system dialog. Off until a package is built.', '11.13'),
    'appbuilder.rename': ('Only when somebody else built an app of this name on this device: gives the app the name offered, builds it and installs it beside the other one.', '11.13'),
    'backup.setup': ('Leads to a new backup: the drive and the passphrase.', '11.23'),
    'backup.other': ('Leads to a backup that is on a drive already; its passphrase opens it on this device too.', '11.23'),
    'backup.back': ('Back to the first page; nothing is made.', '11.23'),
    'backup.place': ('Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself.', '11.23'),
    'backup.words': ('The passphrase of the backup, at least 10 characters. The device keeps the key, never the passphrase.', '11.23'),
    'backup.again': ('The passphrase once more; a difference is said below the field.', '11.23'),
    'backup.go': ('Makes the backup and its first version.', '11.23'),
    'backup.now': ('Adds a version with everything that is chosen; only what is new goes to the drive. Off while the drive is away or the background program is at it.', '11.23'),
    'backup.versions': ('Lists the versions, to bring files back.', '11.23'),
    'backup.check': ('Reads the whole backup and compares it with its checksums.', '11.23'),
    'backup.settings': ('Opens Settings at "Backup": how often, when, how many versions.', '11.23'),
    'backup.area': ('This area is backed up or left out, from the next version on.', '11.23'),
    'backup.version': ('Chooses the version, the newest first.', '11.23'),
    'backup.folder': ('Chooses the area of the version.', '11.23'),
    'backup.restore': ('Writes the area into a new folder in the documents; nothing is overwritten.', '11.23'),
    'backup.others.remove': ('Asks whether what this other device has in the backup shall go. Off while the drive is away or the background program is at it.', '11.23'),
    'backup.others.forget': ('Removes these versions and what only they needed: the drive has the room again. The versions of this device and of the others stay.', '11.23'),
    'backup.others.keep': ('Nothing is removed (has the focus; Escape does the same).', '11.23'),
    'backup.stop': ('Ends what is running at the next file; the versions there are stay as they are.', '11.23'),
    'backup.quit': ('Ends what is running and closes the window once it has ended.', '11.23'),
    'backup.goon': ('The window stays and the run goes on (has the focus; Escape does the same).', '11.23'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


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


@board('11.23')
def BackupSetup():
    begin_('BackupSetup', 'light', False)
    drives = radiogroup('Drive', radiocard('STICK', '27.4 GB free', True, 'backup.place', grow=False)
                        + radiocard('USB drive 8.0 GB', 'Too small: 7.2 GB free, 12.6 GB needed', False, 'backup.place', grow=False, off=True), column=True)
    done_('Backup', MW, 248, column(h2('Set up a backup', f20) + h2('Drive', f14) + drives + areas() + field('Passphrase', 'backup.words', value='••••', kind='password', state='error', error='At least 10 characters')
          + field('Passphrase again', 'backup.again', kind='password') + sub('A few words you can remember work best. You will not need them again on this device, but on any other one.')
          + hint('warn', 'Without the passphrase the backup is lost', 'Nobody can reset it. Write it down and keep it apart from the drive.')
          + end(button('Back', 'backup.back'), button('Create and back up', 'backup.go', 'primary'))),
          'Datensicherung · hell · Englisch: Laufwerk, Bereiche und Passphrase, zweimal; erst was sich abziehen lässt, das mit dem meisten Platz ist gewählt; was nicht reicht, sagt es und ist nicht wählbar; Startpartitionen und Platten anderer Systeme stehen nicht da')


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
