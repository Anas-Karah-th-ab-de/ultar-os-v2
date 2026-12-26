# Entwürfe: der Text der Kamera, auf dem Standbild auszuwählen (5.17, Wunsch des Inhabers vom 25.12.2026). CompactCameraText ist neu
# gezeichnet, CameraText (Fenster) und CompactCameraDocument (das Blatt davor) kommen dazu.
from actions import ACTIONS
from gen import *
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b17 import bar, column
from b19 import cam_modes, viewfinder, centre, shutter, zoom, said, line as cam_line
from b20 import MW, MH, sheet, tone

board = boards_of(3)
ACTIONS.update({
    'text.mark': ('Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked.', 'OFFEN-PLAN 5.17'),
    'camera.finish': ('Saves the pages as one PDF; their words lie invisibly over the pictures.', 'OFFEN-PLAN 5.7'),
})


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
