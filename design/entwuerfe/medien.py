# Tafeln Welle 4, Bereich Medien und Dokumente (Auftrag 24.12.2026): Editor, Drucken, PDF, Bilder, Kamera, Texterkennung,
# Medien, App-Bausteine. Jede Tafel ist gebaut; „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder.
# Bausteine und Werte wie die freigegebenen Tafeln (design/boards/gen.py); aufgerufen von entwuerfe.py.
import re
from gen import *
from b7 import panel, mitem, msep
from b3 import settings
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
    'media.jump': ('Ten seconds back or forward in the file (arrow keys; in Arabic the other way round).', '9.7c'),
    'privacy.time_stamp': ('The address of the provider of time stamps for digital signatures; empty: none. Enter stores it, also once more: the provider is then taken as it is now.', '11.3'),
    'images.prev': ('The picture before this one in its folder (arrow keys, Page Up).', '9.12'),
    'images.next': ('The picture after this one in its folder (arrow keys, Page Down).', '9.12'),
    'images.zoom': ('Smaller or larger around the middle (+ and −, also Ctrl and the wheel); the number between them is the size now.', '9.12'),
    'images.fit': ('As large as the window allows (0).', '9.12'),
    'images.actual': ('One point of the screen per point of the picture (1).', '9.12'),
    'images.turn': ('A quarter turn clockwise (R). Only what is shown turns; “Save as” writes it into a new file.', '9.12'),
    'images.more': ('The commands that have no button. Only what can be done now is in the menu.', '9.12'),
    'images.open': ('Asks for a picture in the system picker, starting in the folder of the one shown (Ctrl+O).', '9.12'),
    'images.undo': ('Takes the last cut back (Ctrl+Z); the message about a cut offers it too.', '9.12'),
    'images.cut': ('Shows the frame over the picture (C).', '9.12'),
    'images.save': ('Asks in the system picker for a new file and writes the picture as it is shown, turned and cut (Ctrl+S). The old file stays as it is.', '9.12'),
    'images.show': ('Shows the pictures of the folder one after the other on the whole screen (F5). Only with more than one picture.', '9.12'),
    'images.background': ('The picture as it is shown becomes the background of the desktop. The way back is in Settings, Appearance.', '9.12'),
    'images.print': ('Opens the print dialog for the picture as it is shown (Ctrl+P).', '11.20'),
    'images.cut.frame': ('Pull a corner or an edge, or the frame itself; also with the arrow keys (Shift: size, Ctrl: single points). It never leaves the picture.', '9.12'),
    'images.cut.ratio': ('Free, or a fixed proportion that the frame then keeps; 4:3, 3:2 and 16:9 lie or stand as the picture does.', '9.12'),
    'images.cut.turn': ('A quarter turn clockwise; the frame stays on the same part (R).', '9.12'),
    'images.cut.whole': ('The frame around the whole picture again, or as large as the proportion allows.', '9.12'),
    'images.cut.cancel': ('Leaves the picture as it was before, a turn made meanwhile included (Escape).', '9.12'),
    'images.cut.apply': ('Cuts away what lies outside the frame (Enter). The file stays as it is until the picture is saved as a new one.', '9.12'),
    'images.show.pause': ('Holds the show at this picture, or goes on (Space). While it holds, the controls stay.', '9.12'),
    'images.show.time': ('How long each picture is shown: 3, 5, 10, 30 or 60 seconds.', '9.12'),
    'images.show.end': ('Ends the show at the picture shown last (Escape, F5).', '9.12'),
    'images.leave.cancel': ('Stays with the picture.', '9.12'),
    'images.leave.drop': ('Goes on without the changes; the file is as it was.', '9.12'),
    'images.leave.save': ('Asks for the new file, saves and then goes on. Where nothing can be saved it is not offered.', '9.12'),
    'images.stop': ('Gives up a picture that takes longer than a second to open. A drawing that needs more than 20 seconds is given up by itself.', '9.12'),
    'sheet.losses.show': ('Shows what a save would lose of this file. Only while there is something to lose: after a save into the file it is gone.', '9.14'),
    'sheet.beyond.ok': ('Closes the notice (Enter, Escape): the file has more rows or columns than a sheet shows. Nothing is lost; saved as CSV it keeps them.', '9.14'),
    'sheet.losses.ok': ('Closes the view (Enter, Escape). Nothing was written; the view opened by itself with the file.', '9.14'),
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
                 live=sub('The field is signed digitally and shows this name with date and time. If the name stays empty, it shows only date and time. There is a time stamp when a provider is entered in the settings.') + field('Name in the field', 'pdf.sign.name', value='Anas'))
    spot = f'<button{act("pdf.sign.field", "Tenant")} aria-label="Tenant" style="width: {g(48)}; height: {g(14)}; background: transparent; border: {HAIR} solid {t.acc}"></button>'
    done_('Lease.pdf', MW, MH, appwindow('Lease.pdf', column(bar(button('Edit', 'pdf.edit')), page_(tx('Lease') + f'<div style="height: {g(12)}"></div>' + spot)), overlay=ask),
          'PDF · hell · Englisch: ein leeres Unterschriftsfeld des Dokuments fragt nach dem Namen, der darin stehen soll; danach fragt der Systemdialog')


@board('11.3')
def SettingsTimeStamp():
    begin_('SettingsTimeStamp')
    label = L('الختم الزمني للتوقيعات الرقمية', 'Time stamps for digital signatures')
    text = L('عنوان مزوّدك، ويبدأ بـ \u200ehttps://\u200e أو \u200ehttp://\u200e. لا يصله إلا بصمة رقمية للتوقيع، ولا يصله المستند أبدًا. فارغ: بلا ختم زمني',
             'Address of your provider, begins with https:// or http://. It gets only a checksum of the signature, never the document. Empty: no time stamp')
    entry = f'<div style="width: {g(64)}">{field(label, "privacy.time_stamp", value="https://stamp.example/tsr", show_label=False, direction="ltr")}</div>'
    rows = row(label, text, entry, True)
    done_('الإعدادات – الخصوصية والأمان', W, H, settings('shield', h1(L('الخصوصية والأمان', 'Privacy and security')) + card(rows)),
          'Einstellungen › Datenschutz und Sicherheit · dunkel · Arabisch: das Feld für den Zeitstempel-Anbieter; voreingestellt ist keiner, die Adresse läuft von links nach rechts')


@board('11.3')
def PdfStamped():
    begin_('PdfStamped', 'light', False)
    said = [('Signed digitally without a time stamp, not saved yet', 'no provider is entered'), ('Signed digitally with a time stamp from Example Time Ltd, not saved yet', 'the provider answered'),
            ('Signed digitally, but without a time stamp: the provider gave no valid answer. Not saved yet.', 'no answer, or one not in order'),
            ('Signed digitally, but without a time stamp: the provider identifies itself differently than before. If that is right, enter it again in the settings. Not saved yet.', 'another authority behind the same address')]
    lines = card(''.join(row(text, f'When: {when}', '', i + 1 == len(said)) for i, (text, when) in enumerate(said)))
    tools = button('Sign digitally', 'pdf.sign.go') + button('Undo', 'pdf.undo') + button('Save', 'pdf.save')
    done_('Lease.pdf', MW, MH, appwindow('Lease.pdf', column(bar(button('Edit', 'pdf.edit')), bar(tools), f'<div style="padding: {s4}">{lines}</div>')),
          'PDF · hell · Englisch: was nach dem Signieren in der Leiste steht (jeweils ein Satz); ohne Anbieter steht klar „ohne Zeitstempel“, mit Zeitstempel der Name dessen, der ihn gab')


# ---------- 9.7a Medien: leeres Fenster ----------
@board('9.7a')
def MediaEmpty():
    begin_('MediaEmpty')
    done_('الوسائط', MW, MH, appwindow('الوسائط', f'<div style="flex: 1; display: flex; align-items: center; justify-content: center; background: {t.ground}">'
          + empty('media', 'لا شيء للتشغيل', 'افتح ملف صوت أو فيديو – من هنا أو من «الملفات».', button('فتح…', 'media.open', 'primary')) + '</div>'),
          'Medien ohne Datei · dunkel · Arabisch: „Öffnen…“ (auch Strg+O) führt über die Systemauswahl weiter, statt nur auf „Dateien“ zu verweisen')


# ---------- 9.12 Bilder: Zuschneiden, Diaschau, „Mehr“, Verlassen, Öffnen, Hintergrund ----------
def picture(inner=''):
    """A picture of the person: sky, hills and water in the colours of the theme."""
    land = f'linear-gradient(to bottom, {t.raised} 0 38%, {t.acc} 38% 46%, {t.hover} 46% 72%, {t.ctl} 72%)'
    return f'<div style="position: relative; width: 100%; height: 100%; background: {land}">{inner}</div>'


def stage(inner, w='62%', h='70%'):
    return f'<div style="flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; background: {t.ground}"><div style="width: {w}; height: {h}">{inner}</div></div>'


def cut_frame(top, start, w, h):
    """The frame with thirds, in hundredths of the picture; what is cut away is dimmed."""
    name = L('إطار الاقتصاص', 'Frame of the cut')
    dim = lambda at: f'<span style="position: absolute; {at}; background: {t.scrim}"></span>'
    away = (dim(f'inset-inline: 0; top: 0; height: {top}%') + dim(f'inset-inline: 0; top: {top + h}%; bottom: 0')
            + dim(f'inset-inline-start: 0; width: {start}%; top: {top}%; height: {h}%') + dim(f'inset-inline-start: {start + w}%; inset-inline-end: 0; top: {top}%; height: {h}%'))
    line = lambda at, lying: f'<span style="position: absolute; {"top" if lying else "inset-inline-start"}: {at}%; {"inset-inline: 0; height" if lying else "top: 0; bottom: 0; width"}: {HAIR}; background: {t.text}"></span>'
    grid = ''.join(line(at, lying) for at in (33.3, 66.6) for lying in (False, True))
    side = f'{RING} solid {t.acc}'
    corner = lambda a, b: f'<span style="position: absolute; {a}: 0; inset-inline-{b}: 0; width: {s4}; height: {s4}; border-block-{"start" if a == "top" else "end"}: {side}; border-inline-{b}: {side}; box-sizing: border-box"></span>'
    corners = ''.join(corner(a, b) for a in ('top', 'bottom') for b in ('start', 'end'))
    return (away + f'<button{act("images.cut.frame", name)} aria-label="{name}" style="position: absolute; top: {top}%; inset-inline-start: {start}%; width: {w}%; height: {h}%; padding: 0; background: transparent; '
            f'border: {HAIR} solid {t.acc}; box-sizing: border-box">{grid}{corners}</button>')


def cut_size():
    return f'<span style="font-weight: {w6}">{tx(L("اقتصاص", "Crop"))}</span><span style="color: {t.mute}">{ltr("1240 × 820")}</span>'


def cut_tools():
    ratio = select(L('حرّة', 'Free'), L('نسبة الأبعاد', 'Proportion'), 'images.cut.ratio')
    return ratio + button(L('تدوير', 'Turn'), 'images.cut.turn', 'quiet') + button(L('الصورة كاملة', 'Whole picture'), 'images.cut.whole', 'quiet')


@board('9.12')
def ImagesCut():
    begin_('ImagesCut')
    grow = '<span style="flex: 1"></span>'
    top = bar(button('إلغاء', 'images.cut.cancel') + cut_size() + grow + cut_tools() + button('اقتصاص', 'images.cut.apply', 'primary'))
    done_('الصور', MW, MH, appwindow('IMG_2041.jpg – الصور', column(top, stage(picture(cut_frame(24, 30, 56, 62)), '78%', '80%'))),
          'Bilder · dunkel · Arabisch: Zuschneiden mit Rahmen und Dritteln, Seitenverhältnis, Drehen, ganzes Bild; die Größe steht dabei')


@board('9.12')
def ImagesCutPhone():
    begin_('ImagesCutPhone', 'light', False)
    end = bar(button('Cancel', 'images.cut.cancel', grow=True) + button('Crop', 'images.cut.apply', 'primary', grow=True))
    done_('Pictures', PW, PH, f'<div style="position: absolute; inset: 0; display: flex; flex-direction: column; background: {t.ground}">' + bar(cut_size())
          + stage(picture(cut_frame(18, 20, 60, 64)), '86%', '32%') + bar(cut_tools()) + end + '</div>',
          'Bilder am Handy · hell · Englisch: Zuschneiden; die Bedienung liegt unten in Reichweite des Daumens und bricht um, wo eine Zeile nicht reicht')


@board('9.12')
def ImagesShow():
    begin_('ImagesShow')
    tools = (ibtn('السابقة', 'next', 'images.prev') + ibtn('إيقاف مؤقت', 'pause', 'images.show.pause') + ibtn('التالية', 'prev', 'images.next')
             + select('5 ثوانٍ', 'مدة العرض', 'images.show.time') + ibtn('إنهاء العرض', 'close', 'images.show.end'))
    strip = f'<div role="toolbar" aria-label="عرض الشرائح" style="position: absolute; bottom: {s6}; inset-inline: 0; display: flex; justify-content: center"><div style="display: flex; align-items: center; gap: {s1}; padding: {s2}; border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}; box-shadow: {t.shadow}">{tools}</div></div>'
    done_('الصور', MW, MH, f'<div style="position: absolute; inset: 0; display: flex; background: {t.ground}">{stage(picture(), "100%", "100%")}{strip}</div>',
          'Bilder · dunkel · Arabisch: Diaschau über den ganzen Bildschirm; die Bedienung kommt bei jeder Bewegung und geht nach drei Sekunden')


def viewer(name, inner, overlay='', more=True):
    tools = (ibtn(L('السابقة', 'Previous'), 'back', 'images.prev') + ibtn(L('التالية', 'Next'), 'forward', 'images.next') + tx(name) + '<span style="flex: 1"></span>' + muted(L('2 من 12', '2 of 12'))
             + button('−', 'images.zoom', 'quiet', name=L('أصغر', 'Smaller')) + f'<span style="color: {t.mute}">{ltr("64 %")}</span>' + button('+', 'images.zoom', 'quiet', name=L('أكبر', 'Larger'))
             + button(L('ملاءمة', 'Fit'), 'images.fit', 'quiet') + button('1:1', 'images.actual', 'quiet', name=L('الحجم الفعلي', 'Actual size'))
             + button(L('تدوير', 'Turn'), 'images.turn', 'quiet') + button(L('نص', 'Text'), 'images.text') + button(L('المزيد', 'More'), 'images.more'))
    return appwindow(name + ' – ' + L('الصور', 'Pictures'), column(bar(tools), inner), overlay=overlay)


@board('9.12')
def ImagesMore():
    begin_('ImagesMore')
    rows = (mitem('فتح…', shortcut='Ctrl+O', a='images.open') + mitem('تراجع', shortcut='Ctrl+Z', a='images.undo') + mitem('اقتصاص', shortcut='C', a='images.cut') + mitem('حفظ باسم…', shortcut='Ctrl+S', a='images.save')
            + mitem('عرض الشرائح', shortcut='F5', a='images.show') + mitem('كخلفية', a='images.background') + mitem('طباعة', shortcut='Ctrl+P', a='images.print'))
    menu = f'<div style="position: absolute; top: {g(12)}; inset-inline-end: {s2}; z-index: 6">{panel(rows, "المزيد", width=56)}</div>'
    done_('الصور', MW, MH, viewer('IMG_2041.jpg', stage(picture()), menu),
          'Bilder · dunkel · Arabisch: das Menü „Mehr“ mit Öffnen, Rückgängig, Zuschneiden, Speichern unter, Diaschau, Als Hintergrund, Drucken – nur was gerade geht')


@board('9.12')
def ImagesLeaving():
    begin_('ImagesLeaving', 'light', False)
    ask = dialog('Save “beach.jpg”?', 'The changed picture is not saved yet and will be lost.',
                 button('Cancel', 'images.leave.cancel') + button("Don't save", 'images.leave.drop') + button('Save as…', 'images.leave.save', 'primary'))
    done_('Pictures', MW, MH, viewer('beach.jpg', stage(picture()), ask),
          'Bilder · hell · Englisch: ein zugeschnittenes Bild wird verlassen (weiterblättern, Diaschau, Fenster schließen) – erst die Frage')


@board('9.12')
def ImagesOpening():
    begin_('ImagesOpening', 'light', False)
    wait = empty('ring', 'Opening the picture…', 'plan.svg', button('Cancel', 'images.stop'))
    done_('Pictures', MW, MH, appwindow('plan.svg – Pictures', f'<div style="flex: 1; display: flex; background: {t.ground}">{wait}</div>'),
          'Bilder · hell · Englisch: ein Bild braucht länger als eine Sekunde, zum Beispiel eine aufwendige Zeichnung – es lässt sich abbrechen')


@board('9.12')
def ImagesEmpty():
    begin_('ImagesEmpty')
    done_('الصور', MW, MH, appwindow('الصور', f'<div style="flex: 1; display: flex; background: {t.ground}">'
          + empty('kind-image', 'لا توجد صورة مفتوحة', 'افتح صورة من هنا أو من «الملفات».', button('فتح…', 'images.open', 'primary')) + '</div>'),
          'Bilder ohne Bild · dunkel · Arabisch: „Öffnen…“ führt über die Systemauswahl weiter')


@board('9.12')
def DesktopOwnPicture():
    begin_('DesktopOwnPicture')
    label = lambda n: f'<span style="padding: 0 {s1}; border-radius: {r_ctl}; background: {t.surface}; font-size: {f12}">{tx(n)}</span>'
    one = lambda icon, n: f'<button{act("desk.icon", n)} aria-label="{n}" style="width: {g(22)}; display: flex; flex-direction: column; align-items: center; gap: {s1}; background: transparent"><span style="width: {s7}; height: {s7}; border-radius: {r_card}; background: {t.surface}; display: flex; align-items: center; justify-content: center">{ic(icon)}</span>{label(n)}</button>'
    icons = f'<div style="position: absolute; top: {s4}; inset-inline-start: {s4}; display: flex; flex-direction: column; gap: {s4}">{one("home", "المجلد الرئيسي")}{one("place-pictures", "الصور")}{one("trash", "سلة المحذوفات")}</div>'
    done_('سطح المكتب', MW, MH, f'<div style="position: absolute; inset: 0">{picture(icons)}</div>',
          'Schreibtisch · dunkel · Arabisch: eigenes Bild als Hintergrund, auf den Bildschirm zugeschnitten; jeder Name steht auf einem eigenen Grund und bleibt lesbar')


# ---------- Anschluss an entwuerfe.py ----------
# ---------- 9.7c Medien: Untertitel, die als Bilder im Film liegen ----------
def on_film(line, height):
    """A line as the disc has it: its own letters, light with a dark edge in every theme, at its own place over the film."""
    light, dark = sorted((str(t.text), str(t.raised)), key=lambda c: -int(c[1:3], 16))
    edge = ', '.join(f'{x}em {y}em 0 {dark}' for x in (-.06, 0, .06) for y in (-.06, 0, .06) if x or y)
    return f'<div style="position: absolute; inset-inline: 0; bottom: {height}; text-align: center; color: {light}; font-size: {f20}; font-weight: {w6}; text-shadow: {edge}">{tx(line)}</div>'


def rail(name, percent, act_):
    """A slider without its number (the time and the loudness stand beside it)."""
    return re.sub(r'<span style="width: [^"]*text-align: end[^>]*>.*?</span></div>$', '</div>', slider(name, percent, act_))


def player(line, width, height, narrow=False):
    """The film with the line over it, the time, the commands and the tools; a phone has the tools in two rows."""
    return column(stage(picture(on_film(line, '7%')), width, height), playback(narrow))


def playback(narrow=False, subtitles=True):
    seek = f'<div style="display: flex; align-items: center; gap: {s3}">{muted("0:41:12 / 1:48:30")}{rail(L("الموضع", "Position"), 38, "media.seek")}</div>'
    steps = (ibtn(L('الملف السابق', 'Previous file'), 'prev', 'media.prev') + button('\u2066−10\u2069', 'media.jump', 'quiet', name=L('عشر ثوانٍ إلى الوراء', 'Ten seconds back'))
             + button(L('إيقاف مؤقت', 'Pause'), 'media.play', 'primary', icon='pause') + button('\u2066+10\u2069', 'media.jump', 'quiet', name=L('عشر ثوانٍ إلى الأمام', 'Ten seconds forward'))
             + ibtn(L('الملف التالي', 'Next file'), 'next', 'media.next'))
    loud = f'<div style="display: flex; align-items: center; gap: {s2}; width: {g(48)}">{ibtn(L("كتم صوت الوسائط", "Mute media"), "volume", "media.mute")}{rail(L("صوت الوسائط", "Media volume"), 70, "media.volume")}</div>'
    others = (ibtn(L('ترتيب عشوائي', 'Random order'), 'shuffle', 'media.shuffle') + ibtn(L('التكرار', 'Repeat'), 'repeat', 'media.repeat')
              + ibtn(L('الترجمة', 'Subtitles'), 'subtitles', 'media.subtitles', active=subtitles) + ibtn(L('قائمة التشغيل', 'Play list'), 'apps', 'media.list', active=not subtitles) + ibtn(L('ملء الشاشة', 'Full screen'), 'max', 'media.fullscreen'))
    row = lambda inner: f'<div style="display: flex; align-items: center; justify-content: center; gap: {s2}">{inner}</div>'
    tools = row(loud) + row(others) if narrow else row(loud + others)
    return f'<div role="toolbar" aria-label="{L("التحكّم بالتشغيل", "Playback")}" style="flex: none; padding: {s3}; display: flex; flex-direction: column; gap: {s3}">{seek}{row(steps)}{tools}</div>'


def track_menu(*names):
    items = ''.join(mitem(name, checkable=True, checked=on, a='media.subtitle.track') for name, on in names)
    return panel(items + msep() + mitem(L('إضافة ملف ترجمة…', 'Add a subtitle file…'), 'plus', a='media.subtitle.track'), L('الترجمة', 'Subtitles'), width=70)


@board('9.7c')
def MediaPictures():
    begin_('MediaPictures')
    menu = track_menu(('بلا ترجمة', False), ('العربية · في الملف', True), ('Deutsch · في الملف', False), ('film.idx · English · بجانب الملف', False))
    done_('الوسائط', MW, MH, appwindow('الوسائط', player('لا أحد يعرف إلى أين يمضي هذا الطريق.', '74%', '100%'), overlay=f'<div style="position: absolute; bottom: {g(14)}; inset-inline-end: {s3}; z-index: 6">{menu}</div>'),
          'Medien · dunkel · Arabisch: Untertitel einer Blu-ray oder DVD liegen als Bild über dem Film, an der Stelle und in der Schrift der Scheibe; gewählt werden sie wie Text')


@board('9.7c')
def MediaPicturesPhone():
    begin_('MediaPicturesPhone', 'light', False)
    done_('Media', PW, PH, f'<div style="position: absolute; inset: 0; display: flex; background: {t.ground}">{player("Nobody knows where this road leads.", "100%", "34%", narrow=True)}</div>',
          'Medien am Handy · hell · Englisch: im Hochformat wäre die Zeile zu klein zum Lesen; sie wird größer und bleibt am unteren Rand des Films')


@board('9.7c')
def MediaListPhone():
    begin_('MediaListPhone')
    def entry(name, now=False):
        sign = f'<span style="width: {ic_s}; display: inline-flex; color: {t.acctext}">{ic("play", True) if now else ""}</span>'
        return (f'<li><button{act("media.list.item", name)}{" aria-current=\"true\"" if now else ""} style="width: 100%; min-height: {tgt}; padding: {s1} {s3}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; '
                f'border-radius: {r_ctl}; background: {t.hover if now else "transparent"}; font-weight: {w6}; text-align: start">{sign}{tx(name)}</button></li>')
    head = f'<div style="display: flex; align-items: center; gap: {s2}">{select("هذا المجلد", "قائمة التشغيل", "media.list.choose")}<span style="flex: 1"></span>{button("حفظ القائمة", "media.list.save", "quiet")}</div>'
    songs = ''.join(entry(name, name.startswith('لما')) for name in ('يا مال الشام.flac', 'لما بدا يتثنى.flac', 'زوروني.flac', 'البنت الشلبية.flac', 'نسم علينا الهوى.flac', 'قدك المياس.flac'))
    pane = (f'<aside aria-label="قائمة التشغيل" style="flex: 2; min-height: 0; padding: {s3}; display: flex; flex-direction: column; gap: {s2}; background: {t.bar}; border-top: {HAIR} solid {t.line}">{head}'
            f'<ul role="list" style="flex: 1; min-height: 0; margin: 0; padding: 0; overflow: hidden; list-style: none">{songs}</ul>{muted("24 ملفًا")}</aside>')
    song = f'<div style="flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: {s2}; color: {t.mute}">{ic("media")}<span style="color: {t.text}; font-weight: {w6}">{tx("لما بدا يتثنى.flac")}</span></div>'
    done_('الوسائط', PW, PH, f'<div style="position: absolute; inset: 0; display: flex; background: {t.ground}">{column(song, playback(True, subtitles=False), pane)}</div>',
          'Medien am Handy · dunkel · Arabisch: die Wiedergabeliste steht unter dem Spieler und rollt für sich; ab 640 Punkten Breite steht sie an der Seite (Tafel MediaMusic)')


# ---------- 9.14 Tabelle: was beim Speichern verloren geht ----------
LOST = (('مخططات', 'charts'), ('صور', 'pictures'), ('تعليقات', 'comments'), ('قواعد الإدخال', 'rules for entries'), ('نطاقات مسمّاة', 'named areas'))
LOOK = (('خلايا مدمجة', 'merged cells'), ('تنسيق شرطي', 'conditional formatting'), ('أجزاء مخفية (تصبح ظاهرة)', 'hidden parts (become visible)'), ('حدود', 'borders'), ('خطوط وأحجامها', 'fonts and sizes'))


def cells(cols, rows):
    """The grid behind the view: letters, numbers and a few cells."""
    edge = f'border-inline-end: {HAIR} solid {t.line}; border-bottom: {HAIR} solid {t.line}; padding: 0 {s2}; height: {tgt}; display: flex; align-items: center; box-sizing: border-box; overflow: hidden'
    head = ''.join(f'<span style="{edge}; justify-content: center; color: {t.mute}">{ltr(c)}</span>' for c in ' ABCDEF'[:cols + 1])
    body = ''.join(f'<span style="{edge}; justify-content: center; color: {t.mute}">{ltr(n)}</span>' + ''.join(f'<span style="{edge}">{tx(v)}</span>' for v in (tuple(r) + ('',) * cols)[:cols]) for n, r in enumerate(rows, 1))
    return f'<div aria-hidden="true" style="flex: 1; display: grid; grid-template-columns: {g(10)} repeat({cols}, 1fr); align-content: start; background: {t.surface}; overflow: hidden">{head}{body}</div>'


def lost(title, parts):
    names = ''.join(badge(L(*part), 'warn') for part in parts)
    return f'<section style="display: flex; flex-direction: column; gap: {s2}"><h3 style="font-size: {f14}; font-weight: {w6}">{tx(title)}</h3><div style="display: flex; flex-wrap: wrap; gap: {s2}">{names}</div></section>'


def losses(scrolls=False):
    keeps = L('النصوص والأرقام والصيغ، وتنسيقات الأرقام، والألوان، والعرض والارتفاع. الأصل يُحفظ بجانب الملف باسم «lager.original.xlsx» قبل أول حفظ.',
              'Text, numbers and formulas, number formats, colours, widths and heights. The original is kept beside the file as “lager.original.xlsx” before the first save.')
    stays = f'<section style="display: flex; flex-direction: column; gap: {s2}"><h3 style="font-size: {f14}; font-weight: {w6}">{tx(L("ما يبقى", "This stays"))}</h3><div style="color: {t.mute}">{tx(keeps)}</div></section>'
    groups = lost(L('المحتوى', 'Content'), LOST) + lost(L('المظهر والترتيب', 'Look and order'), LOOK) + ('' if scrolls else stays)
    thumb = f'<span aria-hidden="true" style="position: absolute; top: 0; inset-inline-end: 0; width: {s1}; height: 60%; border-radius: {r_round}; background: {t.ctl}"></span>' if scrolls else ''
    inner = f'<div style="position: relative; display: flex; flex-direction: column; gap: {s4}; padding-inline-end: {s3}">{groups}{thumb}</div>'
    return dialog(L('سيضيع شيء عند الحفظ', 'Saving loses something'),
                  L('يحتوي «lager.xlsx» على أجزاء لا يستطيع هذا البرنامج الاحتفاظ بها. ما دمت لا تحفظ يبقى الملف كما هو.', '“lager.xlsx” holds parts this app cannot keep. As long as you do not save, the file stays as it is.'),
                  button(L('فهمت', 'Got it'), 'sheet.losses.ok', 'primary'), width=78 if scrolls else 120, live=inner)


STOCK = (('مخزون',), ('براغي', '10', '20'), ('صواميل', '20', '40'), ('خشب', '30', '60'))


@board('9.14')
def SheetLosses():
    begin_('SheetLosses')
    tools = bar(tx('lager.xlsx') + button('ما سيضيع', 'sheet.losses.show', 'quiet'))
    done_('الجداول', MW, MH, appwindow('lager.xlsx – الجداول', column(tools, cells(5, STOCK)), overlay=losses()),
          'Tabelle · dunkel · Arabisch: beim Öffnen steht da, was ein Speichern verlieren würde – Inhalte, Aussehen, und was bleibt; aus der Leiste jederzeit wieder')


@board('9.14')
def SheetBeyond():
    begin_('SheetBeyond')
    said = 'عدد الصفوف في الملف: 1,048,578، وعدد الأعمدة: 2. أقصى ما تعرضه الورقة: 1,048,576 من الصفوف و16,384 من الأعمدة، ولا ترى الصيغ ما بعد ذلك. الحفظ كملف CSV يُبقي كل شيء.'
    ask = dialog('لا يظهر كل شيء', said, button('فهمت', 'sheet.beyond.ok', 'primary'))
    done_('الجداول', MW, MH, appwindow('kunden.csv – الجداول', column(bar(tx('kunden.csv')), cells(5, STOCK)), overlay=ask),
          'Tabelle · dunkel · Arabisch: eine CSV mit mehr Zeilen oder Spalten, als ein Blatt zeigt; der Hinweis kommt einmal beim Öffnen')


@board('9.14')
def SheetLossesPhone():
    begin_('SheetLossesPhone', 'light', False)
    tools = bar(tx('lager.xlsx') + button('What gets lost', 'sheet.losses.show', 'quiet'))
    stock = (('Stock',), ('Screws', '10', '20'), ('Nuts', '20', '40'), ('Wood', '30', '60'))
    done_('Sheets', PW, PH, f'<div style="position: absolute; inset: 0; display: flex; flex-direction: column; background: {t.ground}">{tools}{cells(3, stock)}</div>{losses(True)}',
          'Tabelle am Handy · hell · Englisch: dieselbe Ansicht; was nicht hineinpasst, rollt, der Knopf bleibt stehen')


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
