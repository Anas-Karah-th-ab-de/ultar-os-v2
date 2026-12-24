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
