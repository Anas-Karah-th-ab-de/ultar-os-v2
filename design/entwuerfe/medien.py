# Tafeln Welle 4, Bereich Medien und Dokumente (Auftrag 24.12.2026): Editor, Drucken, PDF, Bilder, Kamera, Texterkennung,
# Medien, App-Bausteine. Jede Tafel ist gebaut; „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder.
# Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py); aufgerufen von entwuerfe.py.
from gen import *
from b7 import panel, mitem, msep
from b8 import screen, apptitle, PW, PH

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'editor.tab': ('Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back.', '11.2'),
    'editor.tabclose': ('Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window.', '11.2'),
    'editor.newtab': ('A new, empty document in a tab of its own (Ctrl+T, Ctrl+N).', '11.2'),
    'editor.alltabs': ('Shown only when the strip has no room for every tab: the list of all documents, the shown one checked.', '11.2'),
    'editor.new': ('A new, empty document in a tab of its own (Ctrl+N).', '11.2'),
    'editor.open': ('Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown.', '11.2'),
    'editor.save': ('Saves into the file (Ctrl+S); a new document asks for its name.', '11.2'),
    'editor.save.as': ('Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on.', '11.2'),
    'editor.step': ('Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps.', '11.2'),
    'editor.find': ('Find and replace (Ctrl+F, Ctrl+H), also with regular expressions.', '11.2'),
    'editor.spell': ('Checks the spelling from the caret on (F7).', '11.2'),
    'editor.closing': ('The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay.', '11.2'),
    'media.open': ('Asks for a file to play in the system picker, starting in the folder of the file that plays (Ctrl+O at any time). The button stands in the empty window and where a file cannot be played.', '9.7a'),
    'pdf.edit': ('Shows or hides the edit bar. Only while it is shown can annotations be picked and moved.', '11.3'),
    'pdf.hold': ('A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go.', '11.3'),
    'pdf.hold.corner': ('Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed.', '11.3'),
    'pdf.hold.size': ('Larger or smaller by a tenth around the middle (keys + and −).', '11.3'),
    'pdf.hold.delete': ('Takes the annotation off its page (Delete); undo brings it back.', '11.3'),
    'pdf.hold.done': ('Lets go; the edit bar shows its tools again.', '11.3'),
    'pdf.hold.next': ('Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer.', '11.3'),
    'pdf.undo': ('Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change.', '11.3'),
    'pdf.save': ('Saves into the file (Ctrl+S).', '11.3'),
    'pdf.sign.field': ('An empty signature field of the document: asks for the name to be shown in it.', '11.3'),
    'pdf.sign.name': ('The name the field shows; it may stay empty. The certificate names the person anyway.', '11.3'),
    'pdf.sign.go': ('Signs digitally: the system dialog asks first, the key stays in the signing service.', '11.3'),
    'pdf.sign.cancel': ('Nothing is signed.', '11.3'),
    'print.open': ('Opens the print dialog for the document as it is shown, changes included (Ctrl+P). Only where the print service is there.', '11.20'),
    'print.printer': ('The printer, one of those the person added. A printer that cannot encrypt is named as such below.', '11.20'),
    'print.copies': ('One copy fewer or more, 1 to 99.', '11.20'),
    'print.pages': ('All pages, the one the window shows, or a selection; hidden for a document of one page.', '11.20'),
    'print.range': ('The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed.', '11.20'),
    'print.sides': ('Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason.', '11.20'),
    'print.color': ('In colour, or black and white; a printer without colour has only the second.', '11.20'),
    'print.add': ('Shows the field for the address and searches the home network; the system dialog asks before a printer is added.', '11.20'),
    'print.remove': ('Forgets the chosen printer.', '11.20'),
    'print.cancel': ('Closes the dialog; nothing is printed.', '11.20'),
    'print.send': ('Sends the job; the system dialog asks first and names the app, document, printer, pages and copies.', '11.20'),
    'print.trust': ('System dialog: the printer shows another key than when it was added. Only after this is anything sent, and the new key is kept.', '11.20'),
    'print.refuse': ('System dialog: nothing is sent, the kept key stays (has the focus; no answer counts as this).', '11.20'),
}
BOARDS = {}


def board(rows):
    """Registers a function that draws one board (its name) for these rows of OFFEN-PLAN."""
    def keep(f):
        BOARDS[f.__name__] = (rows, f)
        return f
    return keep


def muted(s):
    return f'<span style="font-size: {f12}; color: {t.mute}">{tx(s)}</span>'


def popup_at(inner, top, start):
    return f'<div style="position: absolute; top: {top}; inset-inline-start: {start}; z-index: 6">{inner}</div>'


def bar(inner, fill=None):
    """A tool bar below the title or the tabs."""
    return f'<div role="toolbar" style="flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: {s2}; padding: {s2}; background: {fill or t.ground}">{inner}</div>'


def status(inner):
    return f'<div role="status" style="flex: none; padding: {s1}; font-size: {f12}; color: {t.mute}">{inner}</div>'


def column(*parts):
    return f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{"".join(parts)}</div>'


# ---------- 11.2 Editor: Reiter und Sitzung ----------
def etab(label, active, unsaved=False):
    shown = ('• ' if unsaved else '') + label
    said = label + (L('، غير محفوظ', ', not saved') if unsaved else '')
    return (f'<div style="height: {tgt}; display: flex; align-items: center; border-radius: {r_ctl}; background: {t.surface if active else "transparent"}; border: {HAIR} solid {t.ctl if active else "transparent"}; box-sizing: border-box">'
            f'<button role="tab" aria-selected="{"true" if active else "false"}"{act("editor.tab", said)} aria-label="{said}" style="height: 100%; padding: 0 {s3}; font-weight: {w6 if active else w4}">{tx(shown)}</button>'
            f'{ibtn(L("إغلاق ", "Close ") + label, "close", "editor.tabclose")}</div>')


def editor(tabs, lines, overlay='', all_tabs=False):
    strip = (f'<div role="tablist" aria-label="{L("المستندات", "Documents")}" style="flex: none; display: flex; align-items: center; gap: {s1}; padding: {s2}; background: {t.raised}; border-bottom: {HAIR} solid {t.line}">'
             + ''.join(etab(*x) for x in tabs) + ibtn(L('علامة تبويب جديدة', 'New tab'), 'plus', 'editor.newtab')
             + (ibtn(L('كل علامات التبويب', 'All tabs'), 'chevron-down', 'editor.alltabs') if all_tabs else '') + '</div>')
    tools = bar(button(L('جديد', 'New'), 'editor.new') + button(L('فتح', 'Open'), 'editor.open') + button(L('حفظ', 'Save'), 'editor.save') + button(L('حفظ باسم', 'Save as'), 'editor.save.as')
                + button(L('تراجع', 'Undo'), 'editor.step') + button(L('إعادة', 'Redo'), 'editor.step', state='disabled') + button(L('بحث', 'Find'), 'editor.find') + button(L('الإملاء', 'Spelling'), 'editor.spell'))
    num = lambda i: f'<span style="width: {s6}; flex: none; padding: 0 {s2}; box-sizing: border-box; color: {t.mute}; background: {t.surface}; text-align: end">{ltr(i)}</span>'
    text = ''.join(f'<div style="display: flex; font-family: {FF_MONO}">{num(i)}<span dir="ltr" style="padding: 0 {s2}">{x}</span></div>' for i, x in enumerate(lines, 1))
    area = f'<div aria-label="{L("نص المستند", "Text of the document")}" style="flex: 1; background: {t.surface}; overflow: hidden">{text}</div>'
    return appwindow(L('محرر النصوص', 'Text editor'), column(strip, tools, area, status(tx(L('سطر 1، عمود 2 · UTF-8 · LF', 'Line 1, column 2 · UTF-8 · LF')))), overlay=overlay)


@board('11.2')
def EditorTabs():
    begin_('EditorTabs')
    menu = panel(mitem('Einkauf.txt', checkable=True, a='editor.tab') + mitem('• notizen.md', checked=True, a='editor.tab') + mitem('رسالة إلى البلدية.txt', checkable=True, a='editor.tab') + mitem('• مستند جديد', checkable=True, a='editor.tab'), 'كل علامات التبويب', width=64)
    done_('محرر النصوص', MW, MH, editor([('Einkauf.txt', False), ('notizen.md', True, True), ('رسالة إلى البلدية.txt', False)], ['x# Notizen', '', '- **eins**', '- zwei'], popup_at(menu, g(13), g(124)), True),
          'Texteditor · dunkel · Arabisch: ein Reiter je Dokument (Punkt = ungespeichert, Schließen am Reiter), „+“, „Alle Reiter“ mit der Liste, wenn die Leiste zu schmal ist')


@board('11.2')
def EditorClosing():
    begin_('EditorClosing', 'light', False)
    names = f'<ul style="display: flex; flex-direction: column; gap: {s2}"><li>notizen.md</li><li>New document</li></ul>'
    ask = dialog('Save changes?', '', button('Cancel', 'editor.closing') + button("Don't save", 'editor.closing', 'danger') + button('Save all', 'editor.closing', 'primary'),
                 live=names + sub('Changes are lost if you don’t save.'))
    done_('Text editor', MW, MH, editor([('Einkauf.txt', False), ('notizen.md', True, True), ('New document', False, True)], ['x# Notizen', '', '- **eins**', '- zwei'], ask),
          'Texteditor · hell · Englisch: Schließen des Fensters mit mehreren ungespeicherten Dokumenten, eine Frage für alle')


# ---------- 11.20 Drucken ----------
def prow(name, control):
    """One row of the print dialog: the name at the start, its control."""
    return f'<div style="display: flex; flex-wrap: wrap; align-items: center; gap: {s2}"><span style="width: {g(24)}; flex: none">{tx(name)}</span>{control}</div>'


def printing(what_, printer, note_, pages, sides, color, rng='', error=''):
    copies = (f'<span style="display: flex; align-items: center; gap: {s2}">' + button('−', 'print.copies', name=L('نسخة أقل', 'One copy fewer')) + f'<span>{ltr("2")}</span>'
              + button('+', 'print.copies', name=L('نسخة أكثر', 'One copy more')) + '</span>')
    rows = (muted(what_) + prow(L('الطابعة', 'Printer'), select(printer, L('الطابعة', 'Printer'), 'print.printer')) + (muted(note_) if note_ else '')
            + prow(L('النسخ', 'Copies'), copies) + prow(L('الصفحات', 'Pages'), select(pages, L('الصفحات', 'Pages'), 'print.pages')))
    if rng:
        rows += field(L('الصفحات، مثلًا 1-3, 5', 'Pages, for example 1-3, 5'), 'print.range', value=rng, error=error, direction='ltr')
    rows += (prow(L('على الوجهين', 'Both sides'), select(sides, L('على الوجهين', 'Both sides'), 'print.sides')) + prow(L('اللون', 'Colour'), select(color, L('اللون', 'Colour'), 'print.color'))
             + f'<div style="display: flex; flex-wrap: wrap; gap: {s2}">' + button(L('أضف طابعة', 'Add printer'), 'print.add') + button(L('أزل الطابعة', 'Remove printer'), 'print.remove') + '</div>')
    return dialog(L('طباعة', 'Print'), '', button(L('إلغاء', 'Cancel'), 'print.cancel') + button(L('اطبع', 'Print'), 'print.send', 'primary'),
                  live=f'<div style="display: flex; flex-direction: column; gap: {s3}">{rows}</div>')


@board('11.20')
def PrintDialog():
    begin_('PrintDialog')
    ask = printing('عقد الإيجار.docx · 12 صفحة', 'Brother MFC-L2750DW', 'غير مشفّر: لا تستطيع هذه الطابعة التشفير. قد تقرأ أجهزة أخرى في الشبكة ما يُرسل.', 'تحديد', 'القلب على الحافة الطويلة', 'أبيض وأسود', '1-3, 5')
    tools = bar(button('حفظ', 'editor.save') + button('طباعة', 'print.open'))
    paper = f'<div style="flex: 1; background: {t.surface}; padding: {s6}">{tx("عقد الإيجار")}</div>'
    done_('المستند', MW, 172, appwindow('عقد الإيجار.docx – المستند', column(tools, paper), overlay=ask),
          'Druckdialog · dunkel · Arabisch: Drucker, Exemplare, Seiten mit Auswahl, beidseitig, Farbe; Hinweis, wenn der Drucker nicht verschlüsseln kann')


@board('11.20')
def PrintDialogPhone():
    begin_('PrintDialogPhone', 'light', False)
    ask = printing('Notes.txt · 4 pages', 'Office printer', '', 'Selection', 'Off', 'In colour', '9', 'Enter pages from 1 to 4, for example 1-3, 5')
    done_('Print', PW, PH, f'<div style="position: absolute; inset: 0; background: {t.ground}">{ask}</div>',
          'Druckdialog am Handy · hell · Englisch: verschlüsselter Drucker (kein Hinweis), Seiten, die es nicht gibt, werden am Feld gesagt')


@board('11.20')
def PrintKey():
    begin_('PrintKey', 'dark', False)
    ask = dialog('“Office printer” identifies itself differently than before',
                 'The printer at 192.168.178.20 has another key than when it was added. After a reset or a replacement that is normal; but it can also be a foreign device. Nothing has been sent so far.',
                 button('Cancel', 'print.refuse') + button('Trust the new key', 'print.trust', 'danger'))
    done_('Ultar OS', MW, MH, f'<div style="position: absolute; inset: 0; background: {t.ground}">{ask}</div>',
          'Systemdialog · dunkel · Englisch: der Drucker zeigt einen anderen Schlüssel als beim Hinzufügen – erst nach dem Ja wird gesendet; „Abbrechen“ hat den Fokus')


# ---------- 11.3 PDF: Anmerkung verschieben, Größe ändern; Unterschriftsfeld ----------
def handle(top, start, name):
    at = f'top: {top}; inset-inline-start: {start}; margin-top: calc({tgt} / -2); margin-inline-start: calc({tgt} / -2)'
    knob = f'<span style="width: {s3}; height: {s3}; background: {t.acc}; border: {HAIR} solid {t.surface}"></span>'
    return f'<button{act("pdf.hold.corner", name)} aria-label="{name}" style="position: absolute; {at}; width: {tgt}; height: {tgt}; padding: 0; display: flex; align-items: center; justify-content: center; background: transparent; border: 0">{knob}</button>'


def picked(name):
    names = [L('الزاوية العليا', 'Upper corner'), L('الزاوية العليا الأخرى', 'Other upper corner'), L('الزاوية السفلى', 'Lower corner'), L('الزاوية السفلى الأخرى', 'Other lower corner')]
    grips = ''.join(handle(a, b, n) for (a, b), n in zip([('0', '0'), ('0', '100%'), ('100%', '0'), ('100%', '100%')], names))
    return (f'<div style="position: relative; width: {g(36)}; height: {g(20)}; border: {HAIR} solid {t.acc}; box-sizing: border-box">'
            f'<button{act("pdf.hold", name)} aria-label="{name}" style="position: absolute; inset: 0; width: 100%; height: 100%; padding: 0; background: transparent; border: 0; font-size: {f20}">{tx("Anas")}</button>{grips}</div>')


def held_bar(name, say, sized=True):
    size = button(L('تصغير', 'Smaller'), 'pdf.hold.size') + button(L('تكبير', 'Larger'), 'pdf.hold.size') if sized else ''
    return bar(tx(name) + size + button(L('حذف', 'Delete'), 'pdf.hold.delete') + button(L('تم', 'Done'), 'pdf.hold.done') + button(L('العنصر التالي', 'Next element'), 'pdf.hold.next')
               + button(L('تراجع', 'Undo'), 'pdf.undo') + button(L('حفظ', 'Save'), 'pdf.save', 'primary') + muted(say))


def page_(inner, top=8):
    return f'<div style="flex: 1; display: flex; justify-content: center; padding-top: {s4}; background: {t.ground}"><div style="width: 70%; background: {t.surface}; border: {HAIR} solid {t.line}; padding: {g(top)}; box-sizing: border-box">{inner}</div></div>'


@board('11.3')
def PdfHeld():
    begin_('PdfHeld')
    body = tx('عقد الإيجار') + f'<div style="height: {g(12)}"></div>' + picked('رسم')
    done_('عقد الإيجار.pdf', MW, MH, appwindow('عقد الإيجار.pdf', column(bar(button('تعديل', 'pdf.edit')), held_bar('رسم', 'اسحب أو استخدم مفاتيح الأسهم للنقل، والزوايا لتغيير الحجم.'), page_(body))),
          'PDF · dunkel · Arabisch: gegriffene Anmerkung mit Rahmen und vier Ecken; die Bearbeiten-Leiste zeigt, was damit geht')


@board('11.3')
def PdfHeldPhone():
    begin_('PdfHeldPhone', 'light', False)
    body = tx('Lease') + f'<div style="height: {g(8)}"></div>' + picked('Drawing')
    done_('Lease.pdf', PW, PH, f'<div style="position: absolute; inset: 0; display: flex; flex-direction: column; background: {t.ground}">' + bar(button('Edit', 'pdf.edit'))
          + held_bar('Drawing', 'Drag or use the arrow keys to move, the corners to resize.') + page_(body, 4) + '</div>',
          'PDF am Handy · hell · Englisch: ein Tippen greift, das nächste Ziehen verschiebt statt zu blättern; Griffweite 44 Punkte je Ecke')


@board('11.3')
def PdfSignField():
    begin_('PdfSignField', 'light', False)
    ask = dialog('Tenant', '', button('Cancel', 'pdf.sign.cancel') + button('Sign digitally', 'pdf.sign.go', 'primary'),
                 live=sub('The field is signed digitally and shows this name with date and time. If the name stays empty, it shows only date and time.') + field('Name in the field', 'pdf.sign.name', value='Anas'))
    spot = f'<button{act("pdf.sign.field", "Tenant")} aria-label="Tenant" style="width: {g(48)}; height: {g(14)}; background: transparent; border: {HAIR} solid {t.acc}"></button>'
    done_('Lease.pdf', MW, MH, appwindow('Lease.pdf', column(bar(button('Edit', 'pdf.edit')), page_(tx('Lease') + f'<div style="height: {g(12)}"></div>' + spot)), overlay=ask),
          'PDF · hell · Englisch: ein leeres Unterschriftsfeld des Dokuments fragt nach dem Namen, der darin stehen soll; danach fragt der Systemdialog')


# ---------- 9.7a Medien: leeres Fenster ----------
@board('9.7a')
def MediaEmpty():
    begin_('MediaEmpty')
    done_('الوسائط', MW, MH, appwindow('الوسائط', f'<div style="flex: 1; display: flex; align-items: center; justify-content: center; background: {t.ground}">'
          + empty('media', 'لا شيء للتشغيل', 'افتح ملف صوت أو فيديو – من هنا أو من «الملفات».', button('فتح…', 'media.open', 'primary')) + '</div>'),
          'Medien ohne Datei · dunkel · Arabisch: „Öffnen…“ (auch Strg+O) führt über die Systemauswahl weiter, statt nur auf „Dateien“ zu verweisen')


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
