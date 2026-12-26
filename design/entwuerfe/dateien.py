# Entwurf: ein verschlüsseltes Laufwerk in „Dateien“ (9.9b).
from actions import ACTIONS
import b1
from gen import *
from b18 import MH, W, files, grow, line, muted, page_tools

board = boards_of(2)
ACTIONS.update({
    'files.locked': ('An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here.', 'OFFEN-PLAN 9.9b'),
})


@board('9.9b')
def ExplorerLocked():
    begin_('ExplorerLocked', 'light', False)
    side = sidebar('Places', b1.place('home', 'Home folder', False, 'files.place') + b1.place('place-documents', 'Documents', False, 'files.place')
                   + b1.place('usb', 'STICK', False, 'files.drive', ibtn('Eject STICK', 'eject', 'files.eject')) + b1.place('lock', 'USB drive 64.0 GB', False, 'files.locked')
                   + b1.place('bin', 'Trash', False, 'files.trashplace') + b1.place('device', 'This device', True, 'files.device'), 60)
    tile = lambda icon, name, inner: f'<article style="border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}; padding: {s3}; display: flex; flex-direction: column; gap: {s2}">{line(ic(icon), grow(tx(name)))}{inner}</article>'
    tiles = (tile('disk', 'Internal storage', progress('Used space', 62) + muted('380 GB free of 1 TB')) + tile('usb', 'STICK', progress('Used space', 75) + muted('8.0 GB free of 32.0 GB'))
             + tile('lock', 'USB drive 64.0 GB', muted('Encrypted') + button('Unlock…', 'files.locked', name='Unlock USB drive 64.0 GB')))
    inner = h2('This device') + sub('Every storage with its name and symbol. No drive letters.') + f'<div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: {s3}">{tiles}</div>'
    done_('Files', W, MH, files(page_tools('This device'), side, inner), 'Dateien · hell · Englisch: ein gesperrtes Laufwerk steht mit Schloss in der Seitenleiste und als Kachel; ein Klick fragt nach dem Kennwort')
