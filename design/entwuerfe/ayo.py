# Entwurf: der Rand, solange der Helfer handelt (5.4).
from gen import *
from b1 import desk_icons, files_window
from b11 import helper, said, step, steps
from b27 import H, W

board = boards_of(6)


def glow():
    """The still light along the edges while the assistant works (drawn by the compositor)."""
    edge = lambda side, way: f'<div aria-hidden="true" style="position: absolute; {side}; z-index: 7; background: linear-gradient({way}, {t.acctext}, transparent)"></div>'
    return (edge(f'inset-inline: 0; top: 0; height: {s3}', 'to bottom') + edge(f'inset-inline: 0; bottom: 0; height: {s3}', 'to top')
            + edge(f'left: 0; top: 0; bottom: 0; width: {s3}', 'to right') + edge(f'right: 0; top: 0; bottom: 0; width: {s3}', 'to left'))


@board('5.4')
def HelperGlow():
    begin_('HelperGlow')
    talk = said('كم المبلغ في فاتورة أيار، وفي أي صفحة؟', True) + steps(step('kind-text', 'المستندات', ltr('rechnung-mai.pdf'), 'info', 'يعمل'))
    done_('Ultar OS – المساعد يعمل', W, H, glow() + helper(talk, True) + files_window(60, 40) + desk_icons(6) + bottombar(running=(('files', 1),), active='files'),
          'Desktop · dunkel · Arabisch: ruhiges Licht am Rand, solange der Helfer zuhört oder arbeitet (Akzentfarbe); nie bei Sperre oder Systemdialog; abschaltbar (assistant.glow)')
