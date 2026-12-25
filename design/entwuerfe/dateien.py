# Tafeln Welle 4, Bereich Dateien und Datenträger (Auftrag 24.12.2026): verschlüsselte Laufwerke, Partitionen, sicheres
# Löschen, Packen, Freigaben, „Dateien“ und die Dateiauswahl am Telefon. Jede Tafel ist gebaut; „Entwurf Welle 4,
# Freigabe des Inhabers steht aus“ steht in jeder. Bausteine und Werte wie die freigegebenen Tafeln
# (design/boards/gen.py, b14.py); aufgerufen von entwuerfe.py.
from gen import *
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, PW, PH
from b9 import bottom_sheet, big
import b1, b14

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'drive.password': ('System dialog of an encrypted drive: its password, read by the drive service alone. A wrong one is said below the field; after a few the drive stays closed.', '9.9b'),
    'drive.repeat': ('System dialog, a new password: typed once more; a difference or less than 8 characters is said below the field.', '9.9b'),
    'drive.go': ('Opens the drive with the password, or encrypts it with the new one.', '9.9b'),
    'drive.cancel': ('Nothing is opened or encrypted; the drive stays as it is.', '9.9b'),
    'files.locked': ('An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here.', '9.9b'),
    'disks.unlock': ('The system dialog asks for the password of the encrypted drive; after it the drive is mounted. A partition of another system is only read.', '9.9b'),
    'disks.page': ('The drives, or the partitions of every disk (arrow keys change the tab).', '9.13'),
    'disks.format.encrypt': ('The new file system lies in an encrypted partition; the system dialog asks for the new password. Off: as before.', '9.9b'),
    'disks.part.more': ('The menu of one partition: rename, enlarge into the free space behind it, delete.', '9.13'),
    'disks.part.create': ('Asks for name, size, file system and encryption of a new partition in this free space.', '9.13'),
    'disks.disk.table': ('Asks before it writes a new, empty partition table; everything on the disk is lost. Not for the disk Ultar OS runs from or holds the data on.', '9.13'),
    'disks.disk.erase': ('Asks how the whole disk is erased. Not for the disk Ultar OS runs from or holds the data on.', '9.9a'),
    'disks.erase.way': ('The disk erases itself, throws its key away, or is overwritten; only what this disk can do is offered.', '9.9a'),
    'disks.change.name': ('The name of the partition as the lists show it.', '9.13'),
    'disks.change.size': ('The size in GB with the sign for decimals of the person’s language; what does not fit is said below the field.', '9.13'),
    'disks.change.cancel': ('Closes the question; nothing is changed.', '9.13'),
    'disks.change.go': ('Goes on to the administrator in the system dialog; only then the drive service changes the disk.', '9.13'),
    'files.pack.name': ('The name of the archive without its ending; a name that is taken gets a number.', '9.8b'),
    'files.pack.kind': ('ZIP, 7z or tar.zst; each says what it is good for.', '9.8b'),
    'files.pack.password': ('Encrypts the archive (AES-256). A kind that cannot be encrypted has no field.', '9.8b'),
    'files.pack.repeat': ('The password once more; a difference is said below the field.', '9.8b'),
    'files.pack.parts': ('One archive, or parts of 100 MB, 700 MB, 1 GB or just below 4 GB.', '9.8b'),
    'files.pack.cancel': ('Closes the question; nothing is packed.', '9.8b'),
    'files.pack.go': ('Packs in the background with progress and Cancel; what breaks off leaves nothing.', '9.8b'),
    'files.share.item': ('Shows the shared item in its folder; one that is gone the folder it lay in.', '9.3'),
    'files.share.again': ('The app gets the item as it is now, under the same name.', '9.3'),
    'files.share.stop': ('Ends the share: an app’s copy is removed at once, a device sees the item no longer.', '9.3'),
    'files.places': ('A phone’s way to every place: the menu holds what the sidebar of a wide window shows.', '9.3'),
    'files.search.open': ('A phone: shows the search field in a row of its own and types into it; again: puts it and its text away.', '9.3'),
    'files.more': ('A phone: the menu of the folder (new folder, paste, select all, as a list, hidden files, properties).', '9.3'),
    'files.pick.cancel': ('The app gets nothing.', '9.2b'),
    'files.pick.choose': ('Hands the chosen file to the app named in the bar; the app gets this one file and nothing else.', '9.2b'),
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


def stack(*parts, gap=None):
    return f'<div style="display: flex; flex-direction: column; gap: {gap or s3}">{"".join(parts)}</div>'


def line(*parts, wrap=False):
    return f'<div style="display: flex; align-items: center; gap: {s2}{"; flex-wrap: wrap" if wrap else ""}">{"".join(parts)}</div>'


def grow(inner):
    return f'<div style="flex: 1; min-width: 0">{inner}</div>'


# ---------- 9.9b: Kennwort eines verschlüsselten Laufwerks (Systemdialog) ----------
def ground(inner):
    return f'<div style="position: absolute; inset: 0; background: {t.ground}">{inner}</div>'


@board('9.9b')
def SysDriveUnlock():
    begin_('SysDriveUnlock')
    ask = dialog('فتح قفل «ذاكرة USB بسعة 64.0 غيغابايت»', 'هذه الذاكرة مشفّرة، وتُفتح بكلمة مرورها.', button('إلغاء', 'drive.cancel') + button('فتح القفل', 'drive.go', 'primary'),
                 live=field('كلمة مرور الذاكرة', 'drive.password', value='••••••••', kind='password', state='error', error='كلمة المرور غير صحيحة. تحقق من لغة لوحة المفاتيح ومن Caps Lock.'))
    done_('Ultar OS', MW, MH, ground(ask), 'Systemdialog · dunkel · Arabisch: ein verschlüsseltes Laufwerk wird eingesteckt oder gewählt; ein falsches Kennwort wird am Feld gesagt')


@board('9.9b')
def SysDrivePassword():
    begin_('SysDrivePassword', 'light', False)
    ask = dialog('Set a password for “USB drive 64.0 GB”', 'Everything on the drive will be encrypted. Without the password nobody can read it, not even you.',
                 button('Cancel', 'drive.cancel') + button('Encrypt', 'drive.go', 'primary'),
                 live=stack(field('New password', 'drive.password', value='••••••••••', kind='password'), field('Repeat the password', 'drive.repeat', value='•••••••', kind='password', state='error', error='The two passwords are different')))
    done_('Ultar OS', MW, MH, ground(ask), 'Systemdialog · hell · Englisch: neues Kennwort beim Verschlüsseln, zweimal, mindestens 8 Zeichen; das Kennwort sieht nur der Laufwerksdienst')


def behind():
    """What lies behind a sheet of the phone."""
    return screen(h1('Ultar OS'))


@board('9.9b')
def CompactDriveUnlock():
    begin_('CompactDriveUnlock')
    ask = bottom_sheet('فتح قفل «ذاكرة USB بسعة 64.0 غيغابايت»', h2('فتح قفل «ذاكرة USB بسعة 64.0 غيغابايت»', f20) + sub('هذه الذاكرة مشفّرة، وتُفتح بكلمة مرورها.')
                       + field('كلمة مرور الذاكرة', 'drive.password', kind='password') + big('فتح القفل', 'drive.go', 'primary') + big('إلغاء', 'drive.cancel'))
    done_('Ultar OS – الهاتف', PW, PH, statusbar() + behind() + gesturebar() + ask, 'Handy · dunkel · Arabisch: dieselbe Frage als Blatt von unten')


@board('9.9b')
def CompactDrivePassword():
    begin_('CompactDrivePassword', 'light', False)
    ask = bottom_sheet('Set a password for “USB drive 64.0 GB”', h2('Set a password for “USB drive 64.0 GB”', f20) + sub('Everything on the drive will be encrypted. Without the password nobody can read it, not even you.')
                       + field('New password', 'drive.password', value='•••••', kind='password', state='error', error='At least 8 characters') + field('Repeat the password', 'drive.repeat', kind='password')
                       + big('Encrypt', 'drive.go', 'primary') + big('Cancel', 'drive.cancel'))
    done_('Ultar OS – phone', PW, PH, statusbar() + behind() + gesturebar() + ask, 'Handy · hell · Englisch: neues Kennwort eines Laufwerks')


# ---------- 9.9a, 9.9b, 9.13: Datenträger ----------
def dtabs(first):
    def one(label, on):
        edge = f'{RING} solid {t.acctext}' if on else f'{RING} solid transparent'
        return (f'<button role="tab" aria-selected="{"true" if on else "false"}"{act("disks.page", label)} style="height: 100%; padding: 0 {s4}; border-bottom: {edge}; '
                f'font-weight: {w6 if on else w4}; color: {t.text if on else t.mute}">{tx(label)}</button>')
    return (f'<div role="tablist" aria-label="{L("طرق العرض", "Views")}" style="height: {s7}; flex: none; display: flex; border-bottom: {HAIR} solid {t.line}">'
            + one(L('المحركات', 'Drives'), first) + one(L('الأقسام', 'Partitions'), not first) + '</div>')


def disks(first, inner, overlay=''):
    body = f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">{dtabs(first)}<main style="flex: 1; padding: {s4}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main></div>'
    return appwindow(L('الأقراص', 'Drives'), body, overlay=overlay)


def drive(icon, name, end, pct=None, free='', actions=''):
    bar = progress(L('المساحة المستخدمة: ', 'Used space: ') + name, pct) + muted(free) if pct is not None else ''
    return stack(line(f'<span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span>', grow(tx(name)), end), actions, bar, gap=s2)


@board('9.9b')
def DisksLocked():
    begin_('DisksLocked')
    lock = lambda name: button('فتح القفل…', 'disks.unlock', name='فتح قفل ' + name)
    rows = (drive('device', 'هذا الجهاز', '', 61, '100.0 غيغابايت متاحة من 256.0 غيغابايت')
            + drive('usb', 'STICK', '', 75, '8.0 غيغابايت متاحة من 32.0 غيغابايت', line(button('إخراج', 'files.eject', name='إخراج STICK')))
            + drive('lock', 'ذاكرة USB بسعة 64.0 غيغابايت', muted('مشفّر'), actions=line(lock('ذاكرة USB بسعة 64.0 غيغابايت')))
            + drive('lock', 'قرص بسعة 500.0 غيغابايت', muted('مشفّر، للقراءة فقط'), actions=line(lock('قرص بسعة 500.0 غيغابايت'))))
    done_('الأقراص', MW, MH, disks(True, rows), 'Datenträger · dunkel · Arabisch: verschlüsselter Stick und verschlüsselte Partition eines anderen Systems (nur lesbar) mit „Entsperren…“')


@board('9.9b · 9.13')
def DisksFormatSecret():
    begin_('DisksFormatSecret', 'light', False)
    form = stack(field('Name of the storage', 'disks.format.name', value='Holiday'),
                 radiogroup('File system', radiocard('exFAT', 'Read by Windows, macOS and phones · files larger than 4 GB', True, 'disks.format.fs', grow=False)
                            + radiocard('ext4', 'For Linux and Ultar devices only · keeps the rights', False, 'disks.format.fs', grow=False), column=True),
                 checkrow('Encrypt with a password', 'disks.format.encrypt', True, 'The drive asks for the password when it is plugged in. It opens on Ultar and Linux devices, not on Windows and macOS.'),
                 hint('danger', 'Everything on STICK will be deleted', 'Its key is destroyed: nobody can read what was on it any more, not even with the old password.'))
    ask = dialog('Format “STICK”?', 'Choose the new name and file system.', button('Cancel', 'disks.format.cancel') + button('Format', 'disks.format.go', 'danger', icon='trash'), width=150, live=form)
    done_('Drives', MW, 172, disks(True, drive('usb', 'STICK', '', 75, '8.0 GB free of 32.0 GB'), ask),
          'Datenträger · Formatieren · hell · Englisch: „Mit Kennwort verschlüsseln“ (LUKS2); war das Laufwerk verschlüsselt, wird zuerst sein Schlüssel zerstört')


def part(name, what, end='', last=False):
    return (f'<div style="min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; border-bottom: {"none" if last else HAIR + " solid " + t.line}">'
            + grow(f'<div style="font-weight: {w5}"><bdi>{tx(name)}</bdi></div>{muted(what)}') + end + '</div>')


def disk(name, size, facts, rows, actions='', work=''):
    head = line(f'<span style="display: inline-flex; color: {t.mute}">{ic("disk")}</span>', grow(f'<span style="font-weight: {w6}"><bdi>{tx(name)}</bdi></span>'), muted(size))
    foot = f'<div style="padding: {s3} {s4}">{line(actions)}</div>' if actions else ''
    return card(f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">{head}{line(facts, wrap=True)}{work}</div>{rows}{foot}')


def one_disk(work='', can=True):
    ar = cx.rtl
    more = lambda name: ibtn(L('المزيد عن ', 'More about ') + name, 'more', 'disks.part.more') if can else ''
    rows = (part(L('قسم الإقلاع', 'Start partition'), L('1,023.0 ميغابايت · FAT', '1,023.0 MB · FAT'))
            + part('Bilder', L('100.0 غيغابايت · ext4 · موصول', '100.0 GB · ext4 · mounted'), more('Bilder'))
            + part(L('مساحة فارغة', 'Free space'), L('200.0 غيغابايت', '200.0 GB'), button(L('إنشاء قسم…', 'New partition…'), 'disks.part.create', 'quiet') if can else '', last=True))
    acts = (button(L('إعادة التقسيم…', 'Set up anew…'), 'disks.disk.table') + button(L('محو آمن…', 'Erase securely…'), 'disks.disk.erase', 'quiet')) if can else ''
    facts = (badge(L('حالته جيدة', 'Healthy'), 'ok', 'check') + muted('41 °م' if ar else '41 °C') + muted(L('استُهلك 3%', '3% used up')) + muted(L('1,234 ساعة تشغيل', '1,234 hours of use')) + muted(L('كُتب عليه 12.0 تيرابايت', '12.0 TB written')))
    return disk('Muster SSD 1TB', L('1,000.0 غيغابايت', '1,000.0 GB'), facts, rows, acts, work)


def own_disk():
    return disk('Samsung SSD 980', L('476.0 غيغابايت', '476.0 GB'), badge(L('يعمل Ultar OS منه', 'Ultar OS runs from it'), 'mute', 'lock') + badge(L('حالته جيدة', 'Healthy'), 'ok', 'check'), '')


@board('9.13')
def DisksPartitions():
    begin_('DisksPartitions')
    done_('الأقراص', MW, 172, disks(False, one_disk() + own_disk()),
          'Datenträger · dunkel · Arabisch: jede Platte mit Zustand (SMART/NVMe), Partitionen und freiem Platz; die Platte, von der Ultar OS läuft, wird gezeigt und nicht geändert')


@board('9.13')
def DisksCreate():
    begin_('DisksCreate', 'light', False)
    form = stack(field('Name', 'disks.change.name', value='Music'), field('Size in GB', 'disks.change.size', value='500', state='error', error='Enter a number: at least 64 MB more, at most 200.0 GB.', direction='ltr'),
                 radiogroup('File system', radiocard('exFAT', 'Read by Windows, macOS and phones · files larger than 4 GB', True, 'disks.format.fs', grow=False)
                            + radiocard('ext4', 'For Linux and Ultar devices only · keeps the rights', False, 'disks.format.fs', grow=False), column=True),
                 checkrow('Encrypt with a password', 'disks.format.encrypt', False, 'It opens only with the password: on Ultar and Linux devices, not on Windows and macOS.'), muted('Ultar OS then asks for the password of an administrator.'))
    ask = dialog('New partition on “Muster SSD 1TB”', '', button('Cancel', 'disks.change.cancel') + button('Create', 'disks.change.go', 'primary'), width=140, live=form)
    done_('Drives', MW, 172, disks(False, one_disk(), ask), 'Datenträger · hell · Englisch: neue Partition mit Name, Größe, Dateisystem und Verschlüsselung; was nicht passt, steht am Feld')


@board('9.13')
def DisksDelete():
    begin_('DisksDelete')
    ask = dialog('حذف «Bilder»؟', '', button('إلغاء', 'disks.change.cancel') + button('حذف', 'disks.change.go', 'danger', icon='trash'),
                 live=stack(hint('danger', 'تضيع كل ملفات هذا القسم', 'لا يمكن التراجع عن ذلك.'), muted('يطلب Ultar OS بعد ذلك كلمة مرور أحد المسؤولين.')))
    done_('الأقراص', MW, MH, disks(False, one_disk(), ask), 'Datenträger · dunkel · Arabisch: vor jedem Verlust eine Frage mit dem, was verloren geht; danach der Verwalter im Systemdialog')


@board('9.9a')
def DisksErase():
    begin_('DisksErase', 'light', False)
    ways = radiogroup('How to erase', radiocard('The disk erases itself', 'All blocks, the spare ones too · seconds to hours', True, 'disks.erase.way', grow=False)
                      + radiocard('Destroy the key', 'The disk encrypts everything itself and throws its key away · seconds', False, 'disks.erase.way', grow=False)
                      + radiocard('Overwrite', 'Every block once, slow · remains can stay in the spare blocks of SSDs and sticks', False, 'disks.erase.way', grow=False), column=True)
    ask = dialog('Erase “Muster SSD 1TB” securely?', '', button('Cancel', 'disks.change.cancel') + button('Erase', 'disks.change.go', 'danger', icon='trash'), width=140,
                 live=stack(ways, hint('danger', 'Everything on the disk is lost', 'This cannot be undone.'), muted('Ultar OS then asks for the password of an administrator.')))
    done_('Drives', MW, 172, disks(False, one_disk(), ask), 'Datenträger · hell · Englisch: ganze Platte sicher löschen – angeboten wird nur, was diese Platte kann; nie für die Startplatte oder eine mit den Daten')


@board('9.9a · 9.13')
def DisksWork():
    begin_('DisksWork')
    work = f'<div role="status" aria-live="polite" style="display: flex; flex-direction: column; gap: {s2}"><span>{tx("يجري التغيير… 40%")}</span>{progress("تقدّم التغيير", 40)}</div>'
    done_('الأقراص', MW, MH, disks(False, one_disk(work, False)), 'Datenträger · dunkel · Arabisch: eine Änderung läuft – Fortschritt an der Platte, solange ohne ihre Knöpfe; das Ergebnis steht danach an derselben Stelle')


# ---------- 9.9b, 9.6a: „Dateien“ mit einem gesperrten Laufwerk ----------
def files(tools, side, inner, title=None, overlay=''):
    body = f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{tools}<div style="flex: 1; display: flex; min-height: 0">{side}{b14.main_(inner, s4 + " " + s5)}</div></div>'
    return appwindow(title or L('الملفات', 'Files'), body, overlay=overlay)


def page_tools(title):
    """The toolbar on a page that is no folder: the search looks everywhere, what needs a folder is off."""
    off = lambda label, icon, a: ibtn(label, icon, a, state='disabled')
    nav = ibtn(L('رجوع', 'Back'), 'back', 'files.back') + off(L('إلى الأمام', 'Forward'), 'forward', 'files.forward')
    views = (off(L('مجلد جديد', 'New folder'), 'plus', 'files.newfolder') + off(L('جزء المعاينة', 'Preview pane'), 'eye', 'files.preview')
             + off(L('عرض كقائمة', 'Show as list'), 'apps', 'files.view') + off(L('جهتان متجاورتان', 'Two sides'), 'split', 'files.split'))
    return (f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s3}; border-bottom: {HAIR} solid {t.line}">{nav}'
            + grow(f'<span style="font-weight: {w6}">{tx(title)}</span>') + searchbox(L('بحث في كل مكان', 'Search everywhere'), 'files.search', width=g(64)) + views + '</div>')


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


# ---------- 9.8b: Packen ----------
def packing(phone=False):
    kinds = radiogroup(L('نوع الأرشيف', 'Kind of archive'), radiocard('ZIP', L('يُفتح على كل جهاز', 'Opens on every device'), False, 'files.pack.kind', grow=False)
                       + radiocard('7z', L('الأصغر حجمًا، ويستغرق أطول وقت', 'Smallest, takes the longest'), True, 'files.pack.kind', grow=False)
                       + radiocard('tar.zst', L('الأسرع، لأجهزة لينكس وألتار', 'Fastest, for Linux and Ultar devices'), False, 'files.pack.kind', grow=False), column=True)
    parts = select(L('أقل من 4 غيغابايت (لأقراص FAT32)', 'Below 4 GB (for FAT32)'), L('التقسيم', 'Split'), 'files.pack.parts')
    return stack(field(L('اسم الأرشيف', 'Name of the archive'), 'files.pack.name', value=L('عطلة 2026', 'Holiday 2026')), kinds,
                 field(L('كلمة المرور (اختياري)', 'Password (optional)'), 'files.pack.password', value='••••••••', kind='password'), field(L('تكرار كلمة المرور', 'Repeat the password'), 'files.pack.repeat', value='••••••••', kind='password'),
                 sub(L('لا يمكن فتح الأرشيف من دون كلمة المرور. أسماء الملفات مخفية أيضًا.', 'Without the password the archive cannot be opened again. The names of the files are hidden too.')),
                 line(grow(tx(L('التقسيم', 'Split'))), parts), sub(L('تُسمّى الأجزاء 001 و002 وهكذا. افتح الجزء الأول لاستخراجها.', 'The parts are called .001, .002 and so on. Open the first one to extract them.')))


def pack_question(width=130):
    return dialog(L('ضغط «عطلة»', 'Compress “Holiday”'), '', button(L('إلغاء', 'Cancel'), 'files.pack.cancel') + button(L('ضغط', 'Compress'), 'files.pack.go', 'primary'), width=width, live=packing())


@board('9.8b')
def FilesPack():
    begin_('FilesPack')
    inner = h2('المستندات') + card(b14.frow('kind-folder', 'عطلة', 'المستندات', 'اليوم', selected=True, a='files.item') + b14.frow('kind-text', 'رسالة.docx', 'المستندات', 'أمس', a='files.item', last=True))
    done_('الملفات – ضغط', W, 200, files(b14.ftools(['المجلد الرئيسي', 'المستندات'], 'ابحث هنا'), b14.fside('docs', areas=False), inner, overlay=pack_question()),
          'Dateien · „Packen…“ · dunkel · Arabisch: Name, Art mit einem Satz dazu, Kennwort zweimal, Aufteilen; „Als zip packen“ bleibt der schnelle Weg ohne Frage')


@board('9.8b')
def CompactFilesPack():
    begin_('CompactFilesPack', 'light', False)
    done_('Files – phone: compress', PW, PH, ground(pack_question(PW - 8)), 'Dateien am Handy · hell · Englisch: dieselbe Frage; ist das Fenster niedriger, rollen die Angaben und die Knöpfe bleiben stehen')


# ---------- 9.3: Freigaben ----------
def shared_row(icon, name, what, again=False, last=False):
    said = L('إنهاء مشاركة ', 'Stop sharing ') + name
    end = (ibtn(L('نسخ من جديد: ', 'Copy again: ') + name, 'reload', 'files.share.again') if again else '') + button(L('إنهاء', 'Stop'), 'files.share.stop', name=said)
    return (f'<div style="min-height: {ROW_MIN}; padding: {s1} {s3}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; border-bottom: {"none" if last else HAIR + " solid " + t.line}">'
            f'<button{act("files.share.item", name)} style="flex: 1; min-width: 0; min-height: {tgt}; display: flex; align-items: center; gap: {s3}; text-align: start"><span style="display: inline-flex; color: {t.mute}">{ic(icon, True)}</span>'
            f'<span style="display: block"><span style="display: block; font-weight: {w5}"><bdi>{name}</bdi></span><span style="display: block; font-size: {f12}; color: {t.mute}">{tx(what)}</span></span></button>{end}</div>')


@board('9.3')
def SharedFolders():
    begin_('SharedFolders')
    part_ = lambda title, text, rows: stack(h2(title), sub(text), card(rows), gap=s2)
    inner = (h2('المجلدات المشتركة') + sub('ما أعطيته لتطبيق أو لأحد أجهزتك: للقراءة فقط، ويمكنك إنهاؤه في أي وقت.')
             + part_('للتطبيقات', 'يحصل كل تطبيق على نسخة من وقت المشاركة. عند إنهاء المشاركة تُحذف النسخة فوراً.', shared_row('kind-folder', 'عقود', 'mousepad · المستندات · منذ 24/12/2026', True, True))
             + part_('لأجهزتك', 'يقرأ الجهاز الحالة الحالية ما دام متصلاً. ما جلبه من قبل يبقى عنده.',
                     shared_row('kind-folder', 'عقود', 'KM One · المستندات · منذ 24/12/2026') + shared_row('kind-sheet', 'ميزانية 2027.xlsx', 'Laptop · الأصل لم يعد موجوداً', last=True)))
    done_('الملفات – المجلدات المشتركة', W, 200, files(page_tools('المجلدات المشتركة'), b14.fside('shared'), inner),
          'Dateien · dunkel · Arabisch: „Freigegebene Ordner“ nach Empfängern getrennt, mit dem, was eine Freigabe dort bedeutet; neu kopieren, Beenden; ein verschwundenes Original wird gesagt')


@board('9.3')
def ShareWith():
    begin_('ShareWith', 'light', False)
    menu = panel(mitem('Open', chevrons=True) + msep() + mitem('Cut', chevrons=True) + mitem('Copy', chevrons=True) + mitem('Rename', chevrons=True) + mitem('Move to the Trash', danger=True, chevrons=True) + msep()
                 + mitem('Compress as zip', chevrons=True) + mitem('Compress…', chevrons=True) + mitem('Send to', sub=True, chevrons=True) + mitem('Share with', sub=True, lit=True, chevrons=True) + msep() + mitem('Properties', chevrons=True), 'Menu for Contracts', width=56)
    who = panel(mitem('mousepad', checked=True) + msep() + mitem('KM One', checked=True) + mitem('Laptop', 'phone', checkable=True) + msep() + mitem('All shares', checkable=True), 'Share with', width=48)
    inner = h2('Documents') + card(b14.frow('kind-folder', 'Contracts', 'Documents', 'Today', selected=True, a='files.item') + b14.frow('kind-sheet', 'Budget 2027.xlsx', 'Documents', 'Yesterday', a='files.item', last=True))
    over_ = b14.popup_at(menu, 44, 84) + b14.popup_at(who, 112, 141)
    done_('Files – Share with', W, MH + 12, files(b14.ftools(['Home folder', 'Documents'], 'Search here'), b14.fside('docs'), inner, overlay=over_),
          'Dateien · hell · Englisch: „Freigeben für ▸“ hakt an, wer das Element schon hat – noch einmal gewählt endet die Freigabe; „Alle Freigaben“ führt auf die Seite')


# ---------- 9.3, 9.2b: „Dateien“ am Telefon ----------
def ptools(title, more=True, back='files.back'):
    b = lambda label, icon, a: ibtn(label, icon, a, small=False, big=True)
    return (f'<div style="min-height: {touch}; flex: none; display: flex; align-items: center; gap: {s1}">' + b(L('رجوع', 'Back'), 'back', back) + b(L('الأماكن', 'Places'), 'home', 'files.places')
            + grow(f'<span style="font-weight: {w6}">{tx(title)}</span>') + b(L('بحث', 'Search'), 'search', 'files.search.open') + (b(L('المزيد', 'More'), 'more', 'files.more') if more else '') + '</div>')


def pitems(names):
    one = lambda icon, name, on: (f'<button{act("files.item", name)} aria-pressed="{"true" if on else "false"}" style="padding: {s2}; border-radius: {r_card}; background: {t.hover if on else "transparent"}; border: {HAIR} solid {t.ctl if on else "transparent"}; '
                                  f'box-sizing: border-box; display: flex; flex-direction: column; align-items: center; gap: {s1}; font-size: {f12}"><span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span><bdi>{name}</bdi></button>')
    return f'<div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: {s2}">{"".join(one(*n) for n in names)}</div>'


FOLDER = lambda: [('kind-folder', L('عقود', 'Contracts'), False), ('kind-image', L('المكتب.png', 'Office.png'), False), ('kind-text', L('رسالة.docx', 'Letter.docx'), False), ('kind-sheet', L('ميزانية.xlsx', 'Budget.xlsx'), False)]


@board('9.3')
def CompactFiles():
    begin_('CompactFiles')
    menu = panel(mitem('مجلد جديد') + mitem('لصق', disabled=True) + mitem('تحديد الكل') + mitem('تراجع', disabled=True) + msep() + mitem('الخصائص') + msep() + mitem('عرض كقائمة', checkable=True) + mitem('إظهار الملفات المخفية', checkable=True), 'المزيد', width=56)
    body = ptools('المستندات') + line(searchbox('ابحث في المستندات', 'files.search')) + pitems(FOLDER())
    done_('الهاتف – الملفات', PW, PH, statusbar() + screen(body) + gesturebar() + b14.popup_at(menu, 21, 30),
          'Dateien am Handy · dunkel · Arabisch: Titel mit ganzem Namen, Suche in einer eigenen Zeile, „Mehr“ mit dem Menü des Ordners; ein Tipp öffnet, gehalten kommt das Menü')


@board('9.3')
def CompactSharedFolders():
    begin_('CompactSharedFolders', 'light', False)
    body = ptools('Shared folders', more=False) + empty('sharing', 'Nothing is shared', 'Select a file or folder, then choose an app or one of your devices under “Share with” in its menu.', button('Open Documents', 'files.place', icon='place-documents'))
    done_('Phone – shared folders', PW, PH, statusbar() + screen(body) + gesturebar(), 'Dateien am Handy · hell · Englisch: „Freigegebene Ordner“ ohne Freigabe sagt, wie es geht, und führt zu einem Ordner')


@board('9.2b')
def CompactPicker():
    begin_('CompactPicker', 'light', False)
    names = [('kind-folder', 'Contracts', False), ('kind-image', 'Office.png', True), ('kind-text', 'Letter.docx', False)]
    foot = (f'<div style="position: absolute; inset-inline: 0; bottom: {touch}; padding: {s3} {s4}; background: {t.raised}; border-top: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s2}">'
            + tx('Choose a file from Documents') + muted('Photos gets only the file you choose.') + line(grow(big('Cancel', 'files.pick.cancel')), grow(big('Choose', 'files.pick.choose', 'primary'))) + '</div>')
    done_('Phone – choose a file', PW, PH, statusbar() + screen(ptools('Documents') + pitems(names)) + foot + gesturebar(),
          'Dateiauswahl am Handy · hell · Englisch: der Rahmen nennt die App, die fragt; sie bekommt nur die gewählte Datei; Abbrechen und Auswählen in Daumennähe')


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
