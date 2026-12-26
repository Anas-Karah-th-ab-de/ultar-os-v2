# Tafeln Welle 4, Text aus Bildern und Schwärzen (5.2b, 5.7; Auftrag 24.12.2026): „Text scannen“ in Dateien, „Text erkennen“
# in PDF und Kamera, die Textleiste der Bilder, „Schwärzen“ in PDF und Bildern. Seit 26.12.2026 (5.17, Wunsch des Inhabers)
# liegt der Text der Kamera auf dem Bild selbst: CompactCameraText und CameraText. Jede Tafel ist gebaut; „Entwurf Welle 4,
# Freigabe des Inhabers steht aus“ steht in jeder. Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py)
# und die Entwürfe der drei Apps (dateien.py, medien.py, kamera.py); aufgerufen von entwuerfe.py.
from gen import *
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
import b14
from dateien import files
from kamera import cam_modes, viewfinder, said, centre, desk, shutter, zoom
from kamera import line as cam_line
from medien import bar, column, page_, muted

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'text.scan': ('Reads the text in the selected picture on this device; the window shows what was found, line by line.', '5.2b'),
    'text.line': ('Copies this one line.', '5.2b'),
    'text.mark': ('Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked.', '5.17'),
    'text.copy': ('Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page).', '5.2b'),
    'text.table': ('Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet.', '5.7'),
    'text.close': ('Puts the text away (Escape); the camera shows its live picture again.', '5.2b'),
    'text.stop': ('Stops the reading; what was read so far stays.', '5.2b'),
    'pdf.text': ('Shows or hides the text bar; while it is shown, dragging marks words.', '5.7'),
    'pdf.text.scan': ('Reads every page that is a picture. The words then lie invisibly over the picture: the document can be searched, marked and copied.', '5.2b'),
    'pdf.text.save': ('Saves the recognised words into the file (Ctrl+S); every other program finds them there.', '5.7'),
    'pdf.text.mark': ('Dragging marks the words from here to there; a double click marks one.', '5.7'),
    'images.text': ('Reads the text in the picture and shows or hides the text bar.', '5.7'),
    'black.start': ('Marks what is to be blacked out: tap words, or drag a box over anything. Marked words are taken over at once.', '5.7'),
    'black.mark': ('Marks this word, or takes the mark back.', '5.7'),
    'black.go': ('Blacks out for good. In a document it asks first; in a picture the pixels are painted over, and undo brings them back until the picture is saved.', '5.7'),
    'black.discard': ('Takes all marks back; nothing was changed.', '5.7'),
    'black.yes': ('The text under the marks leaves the document – also its hidden text, its picture parts and its earlier versions.', '5.7'),
    'black.no': ('Changes nothing (has the focus).', '5.7'),
    'camera.tone': ('How the pages are stored: in colour, in grey, or black writing on white paper.', '9.11'),
    'camera.text': ('The picture stands still and the sheet on it is read; the text is picked there, on the picture. Nothing is stored.', '5.2b, 5.17'),
    'camera.discard': ('Throws the scanned pages away.', '5.2b'),
    'camera.finish': ('Saves the pages as one PDF; their words lie invisibly over the pictures.', '5.7'),
    'camera.finish.now': ('Shown while pages are still being read: saves at once, without the text that is missing.', '5.7'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


# ---------- 5.2b: die Karte mit dem Text (Dateien, Kamera) ----------
RECEIPT = (('شاي', 'Tee'), ('3.50', '3.50'), ('قهوة', 'Coffee'), ('4.20', '4.20'))


def found(lines=None):
    """What was read: how many lines, and each as a button that copies it."""
    lines = lines or [L(*x) for x in RECEIPT]
    one = lambda x: (f'<button{act("text.line", x)} style="width: 100%; height: {touch}; padding: 0 {s4}; box-sizing: border-box; border-radius: {r_ctl}; display: flex; align-items: center; '
                     f'text-align: start; font-weight: {w5}">{tx(x)}</button>')
    head = L('عُثر على 4 أسطر. انقر على سطر لنسخه.', '4 lines found. Tap one to copy it.')
    return f'<div style="color: {t.mute}">{tx(head)}</div><div style="display: flex; flex-direction: column">{"".join(one(x) for x in lines)}</div>'


def text_buttons():
    return (button(L('إغلاق', 'Close'), 'text.close') + button(L('نسخ كجدول', 'Copy as table'), 'text.table')
            + button(L('نسخ الكل', 'Copy all'), 'text.copy', 'primary'))


@board('5.2b')
def FilesText():
    begin_('FilesText')
    inner = h2('المستندات') + card(b14.frow('kind-image', 'إيصال.png', 'المستندات', 'اليوم', selected=True, a='files.item') + b14.frow('kind-text', 'رسالة.docx', 'المستندات', 'أمس', a='files.item', last=True))
    ask = dialog('النص في «إيصال.png»', '', text_buttons(), live=found(), width=130)
    done_('الملفات – النص في صورة', W, 200, files(b14.ftools(['المجلد الرئيسي', 'المستندات'], 'ابحث هنا'), b14.fside('docs', areas=False), inner, overlay=ask),
          'Dateien · „Text scannen“ im Menü eines Bildes · dunkel · Arabisch: die erkannten Zeilen, einzeln, alle oder als Tabelle zu kopieren; gelesen wird auf dem Gerät')


@board('5.2b')
def FilesTextMenu():
    begin_('FilesTextMenu', 'light', False)
    menu = panel(mitem('Open', a='files.item') + mitem('Scan text', a='text.scan', lit=True) + msep() + mitem('Copy') + mitem('Rename') + mitem('Move to trash', danger=True), 'Receipt.png', width=52)
    inner = h2('Documents') + card(b14.frow('kind-image', 'Receipt.png', 'Documents', 'Today', selected=True, a='files.item') + b14.frow('kind-text', 'Letter.docx', 'Documents', 'Yesterday', a='files.item', last=True))
    done_('Files – scan text', MW, MH, files(b14.ftools(['Home', 'Documents'], 'Search here', compact_search=True), b14.fside('docs', width=48, areas=False), inner, overlay=b14.popup_at(menu, 44, 90)),
          'Dateien · hell · Englisch: „Text scannen“ steht im Menü eines einzelnen Bildes; bei anderen Dateien und bei mehreren fehlt der Eintrag')


# ---------- 5.2b und 5.7: PDF ----------
def blacked():
    """A word under its mark: black in both themes, the word shows through."""
    return f'background: {t.text}; color: {t.mute}' if cx.theme.name == 'light' else f'background: {t.ground}; color: {t.mute}'


def words(*rows, on=(), black=()):
    """Rows of words on the page: those marked for copying (on) or for blacking out (black: the word shows through until
    it is applied; as built a black of 70 % over it)."""
    def one(x):
        look = f'background: {rgba(t.acctext, TOK["state"]["pressed_overlay"])}' if x in on else (blacked() if x in black else '')
        a = 'black.mark' if black else 'pdf.text.mark'
        return f'<button{act(a, x)} aria-pressed="{"true" if x in on or x in black else "false"}" style="min-height: {tgt}; padding: 0 {s1}; {look}">{tx(x)}</button>'
    row_ = lambda r: f'<div style="display: flex; gap: {s2}">{"".join(one(x) for x in r)}</div>'
    return f'<div style="display: flex; flex-direction: column; gap: {s1}">{"".join(row_(r) for r in rows)}</div>'


def pdf(title, tools, body, overlay='', edit=False):
    top = bar(button(L('نص', 'Text'), 'pdf.text', 'normal' if edit else 'primary') + button(L('تعديل', 'Edit'), 'pdf.edit', 'primary' if edit else 'normal'))
    return appwindow(title, column(top, tools, page_(body)), overlay=overlay)


def text_bar(say, scan=True):
    first = button(L('التعرّف على النص', 'Read text'), 'pdf.text.scan') if scan else button(L('إيقاف', 'Stop'), 'text.stop')
    return bar(muted(say) + first + button(L('نسخ', 'Copy'), 'text.copy', state='' if scan else 'disabled') + button(L('نسخ كجدول', 'Copy as table'), 'text.table', state='' if scan else 'disabled')
               + button(L('حفظ', 'Save'), 'pdf.text.save', state='' if scan else 'disabled') + button(L('إغلاق', 'Close'), 'text.close', 'quiet'))


@board('5.7')
def PdfText():
    begin_('PdfText')
    done_('إيصال.pdf', MW, MH, pdf('إيصال.pdf', text_bar('4 كلمات محددة'), words(('شاي', '3.50'), ('قهوة', '4.20'), ('المجموع', '7.70'), on=('شاي', '3.50', 'قهوة', '4.20'))),
          'PDF · dunkel · Arabisch: Wörter einer gescannten Seite sind markiert; „Als Tabelle kopieren“ hält Zeilen und Spalten')


@board('5.2b')
def PdfTextReading():
    begin_('PdfTextReading', 'light', False)
    done_('Receipt.pdf', MW, MH, pdf('Receipt.pdf', text_bar('Reading the text: page 2 of 3…', False), words(('Tee', '3.50'), ('Coffee', '4.20'))),
          'PDF · hell · Englisch: „Text erkennen“ liest Seite für Seite neben dem Fenster; „Anhalten“ behält, was schon gelesen ist')


def black_bar(inner=''):
    return bar(muted(L('انقر على الكلمات أو ارسم مستطيلًا فوق الموضع.', 'Tap words or drag over an area.')) + inner + button(L('حجب', 'Black out'), 'black.go', 'primary') + button(L('تجاهل', 'Discard'), 'black.discard'))


@board('5.7')
def PdfBlack():
    begin_('PdfBlack', 'light', False)
    done_('Lease.pdf', MW, MH, pdf('Lease.pdf', black_bar(), words(('Tenant:', 'Anna', 'Berger'), ('Rent:', '850', 'EUR'), black=('Anna', 'Berger')), edit=True),
          'PDF · hell · Englisch: Schwärzen – Wörter antippen oder Bereiche aufziehen; bis zur Bestätigung scheint das Wort durch')


@board('5.7')
def PdfBlackAsk():
    begin_('PdfBlackAsk')
    ask = dialog('حجب نهائي؟', 'يُزال ما تحت المساحات السوداء من المستند ومن نسخه السابقة أيضًا. وتزول معه روابط هذه الصفحات وملاحظاتها وحقولها، ولا يبقى التوقيع الرقمي صالحًا. بعد الحفظ لا يمكن استرجاعه.',
                 button('إلغاء', 'black.no') + button('حجب', 'black.yes', 'danger'))
    done_('عقد الإيجار.pdf', MW, MH, pdf('عقد الإيجار.pdf', black_bar(), words(('المستأجر:', 'أنس'), ('الإيجار:', '850'), black=('أنس',)), overlay=ask, edit=True),
          'PDF · dunkel · Arabisch: die Frage sagt, was endgültig weg ist – Text, Bildpunkte, frühere Fassungen; „Abbrechen“ hat den Fokus')


# ---------- 5.7: Bilder ----------
def photo(inner):
    return f'<div style="flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; background: {t.ground}"><div style="width: 80%; padding: {s6}; box-sizing: border-box; background: {t.surface}; border: {HAIR} solid {t.line}">{inner}</div></div>'


def outlined(*rows, black=()):
    """The lines as they were read, each word to be tapped; the frame shows where a line lies."""
    word = lambda x: f'<button{act("black.mark" if black else "text.line", x)} aria-pressed="{"true" if x in black else "false"}" style="min-height: {tgt}; padding: 0 {s1}; {blacked() if x in black else ""}">{tx(x)}</button>'
    row_ = lambda r: f'<div style="align-self: flex-start; display: flex; gap: {s1}; border: {HAIR} solid {t.acctext}">{"".join(word(x) for x in r)}</div>'
    return f'<div style="display: flex; flex-direction: column; gap: {s4}">{"".join(row_(r) for r in rows)}</div>'


@board('5.7')
def ImagesText():
    begin_('ImagesText', 'dark', False)
    top = bar(tx('Receipt.png') + button('Text', 'images.text', 'primary'))
    tools = bar(muted('2 lines found. Tap one to copy it.') + button('Copy all', 'text.copy', 'primary') + button('Copy as table', 'text.table') + button('Black out', 'black.start') + button('Close', 'text.close', 'quiet'))
    done_('Images – text', MW, MH, appwindow('Images', column(top, tools, photo(outlined(('Tee', '3.50'), ('Coffee', '4.20'))))),
          'Bilder · dunkel · Englisch: jede erkannte Zeile ist im Bild umrandet, auch eine schräge, und lässt sich antippen')


@board('5.7')
def CompactImagesBlack():
    begin_('CompactImagesBlack', 'light')
    top = bar(tx('إيصال.png') + button('نص', 'images.text', 'primary'))
    body = f'<div style="position: absolute; inset: 0; display: flex; flex-direction: column; background: {t.ground}">{top}{black_bar()}{photo(outlined(("شاي", "3.50"), ("قهوة", "4.20"), black=("4.20",)))}</div>'
    done_('الهاتف – الصور: حجب', PW, PH, body, 'Bilder am Handy · hell · Arabisch: die Leiste bricht um; geschwärzt werden die Bildpunkte, gespeichert wird eine neue Datei')


# ---------- 5.2b und 5.7: Kamera ----------
def sheet():
    lines = ''.join(f'<span style="width: {w}%; height: {s1}; border-radius: {r_round}; background: {t.ctl}"></span>' for w in (70, 90, 50, 80))
    return f'<span style="width: {g(44)}; padding: {s5}; box-sizing: border-box; background: {t.surface}; border: {RING} solid {t.acctext}; display: flex; flex-direction: column; gap: {s3}">{lines}</span>'


def waits(knob):
    """The round button while the document is about to be written: no page is added to it."""
    return knob.replace(' style="', f' aria-disabled="true" style="{DIM}; ', 1)


def tone(value):
    return select(value, L('كيف تُحفظ الصفحات', 'How pages are stored'), 'camera.tone')


@board('5.2b, 5.7')
def CameraDocument():
    begin_('CameraDocument', 'light', False)
    orders = button('Read text', 'camera.text') + button('Discard pages', 'camera.discard') + button('Save without the text', 'camera.finish.now')
    foot = cam_line(zoom(), waits(shutter('photo', 'Scan page')), tone('Colour'))
    done_('Camera – document', MW, MH, appwindow('Camera', desk(centre(cam_modes('doc')) + viewfinder(sheet()) + said('The text of the pages is still being read, then the file is saved.') + centre(orders) + foot)),
          'Kamera, Dokument · hell · Englisch: nach „Als PDF speichern“ wartet die Datei auf den Text ihrer Seiten; wer nicht warten will, speichert ohne ihn')


@board('5.2b')
def CompactCameraDocument():
    begin_('CompactCameraDocument', 'light')
    orders = button('التعرّف على النص', 'camera.text') + button('حفظ كملف PDF', 'camera.finish', 'primary')
    body = centre(cam_modes('doc')) + viewfinder(sheet()) + centre(zoom() + tone('ألوان')) + said('صفحة واحدة في المستند') + centre(orders) + cam_line('', shutter('photo', 'مسح الصفحة'), '')
    done_('الهاتف – الكاميرا: مستند', PW, PH, statusbar() + screen(apptitle('الكاميرا') + body) + gesturebar(),
          'Kamera am Handy, Dokument · hell · Arabisch: „Text erkennen“ hält das Bild an und liest das Blatt; „Als PDF speichern“ schreibt die gescannten Seiten')


# ---------- 5.17: der Text der Kamera, auf dem Standbild auszuwählen ----------
def written(*rows, on=(), copied=''):
    """The lines as they lie on the sheet: each in its frame, marked words (on) tinted from the first to the last of them, with
    a round end below each (a finger moves them); `copied`: the line that was tapped just now."""
    tint = f'background: {rgba(t.acc, TOK["state"]["selection_opacity"])}'
    knob = lambda side: f'<span aria-hidden="true" style="position: absolute; top: 100%; inset-inline-{side}: 0; width: {s4}; height: {s4}; border-radius: {r_round}; background: {t.acc}"></span>'
    def word(x):
        ends = (knob('start') if x == on[0] else '') + (knob('end') if x == on[-1] else '')
        return f'<span style="position: relative; display: inline-flex"><button{act("text.mark", x)} aria-pressed="true" style="min-height: {tgt}; padding: 0 {s1}; {tint}">{tx(x)}</button>{ends}</span>'
    def one(cell):
        inner = (''.join(word(x) for x in cell) if cell[0] in on else
                 f'<button{act("text.line", " ".join(cell))} style="min-height: {tgt}; padding: 0 {s1}; {tint if " ".join(cell) == copied else ""}">{tx(" ".join(cell))}</button>')
        return f'<span style="display: inline-flex; border: {RING} solid {t.acc}">{inner}</span>'
    row_ = lambda cells: f'<div style="display: flex; justify-content: space-between">{"".join(one(c) for c in cells)}</div>'
    return ''.join(row_(r) for r in rows)


def still(width, lies, lines):
    """The picture that stands still: a white sheet with dark writing on a table, not quite straight (`lies`: degrees)."""
    white, ink, table = (t.surface, t.text, t.ctl) if cx.theme.name == 'light' else (t.text, t.ground, t.raised)
    page = f'<div style="rotate: {lies}deg; width: {width}; min-height: 80%; padding: {s6} {s5}; box-sizing: border-box; background: {white}; color: {ink}; display: flex; flex-direction: column; gap: {s6}">{lines}</div>'
    return f'<div role="document" aria-label="{L("النص على الورقة", "Text on the sheet")}" style="flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; overflow: hidden; background: {table}">{page}</div>'


def says(words):
    return f'<div role="status" style="flex: 1; min-width: 0; color: {t.mute}">{tx(words)}</div>'


@board('5.17')
def CompactCameraText():
    begin_('CompactCameraText')
    lines = written([('مقهى الميناء',)], [('شاي', 'بالنعناع'), ('3.50',)], [('قهوة',), ('4.20',)], [('المجموع',), ('7.70',)], on=('شاي', 'بالنعناع', '3.50', 'قهوة'))
    line_ = lambda inner: f'<div style="display: flex; align-items: center; gap: {s2}">{inner}</div>'
    slim = (line_(says('4 كلمات محددة') + button('إغلاق', 'text.close', 'quiet', height=touch))
            + line_(button('نسخ', 'text.copy', 'primary', grow=True, height=touch) + button('نسخ كجدول', 'text.table', grow=True, height=touch)))
    slim = f'<div style="flex: none; display: flex; flex-direction: column; gap: {s2}; padding: {s2} {s3}">{slim}</div>'
    body = f'<main style="position: absolute; inset-inline: 0; top: {s6}; bottom: {touch}; display: flex; flex-direction: column">{still("84%", -5, lines)}{slim}</main>'
    done_('الهاتف – الكاميرا: النص على الصورة', PW, PH, statusbar() + body + gesturebar(),
          'Kamera am Handy, Dokument · dunkel · Arabisch: Nach „Text erkennen“ steht das Bild still, jede Zeile hat ihren Rahmen, wo sie liegt. Antippen kopiert eine Zeile, Ziehen markiert Wörter von rechts nach links über Zeilen hinweg, langes Drücken eines; „Kopieren“ nimmt das Markierte')


@board('5.17')
def CameraText():
    begin_('CameraText', 'light', False)
    lines = written([('Harbour Café',)], [('Tea with milk',), ('3.50',)], [('Coffee',), ('4.20',)], [('Total',), ('7.70',)], copied='Coffee')
    top = bar(says('Copied: Coffee') + button('Copy all', 'text.copy', 'primary') + button('As table', 'text.table') + button('Close', 'text.close', 'quiet'))
    done_('Camera – text on the picture', MW, MH, appwindow('Camera', column(top, still('44%', 4, lines))),
          'Kamera im Fenster, Dokument · hell · Englisch: dieselbe Auswahl auf dem Standbild, die Leiste oben. Ein Klick hat „Coffee“ kopiert; ohne Markierung kopiert der erste Knopf alles')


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
