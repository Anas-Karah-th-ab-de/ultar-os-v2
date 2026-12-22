# Tafeln – freigegeben vom Inhaber 21.12.2026 („Freigabe alle entwurf“), Umsetzung offen.
# Tafel-Entwürfe für Zeilen von docs/OFFEN-PLAN.md, die auf eine Tafel warten (Auftrag des Inhabers 21.12.2026:
# „Du entwirfst Tafeln, ich gebe frei“). Gleiche Bausteine und Werte wie die freigegebenen Tafeln
# (design/boards/gen.py, design/tokens.toml, Stil „Ultar Klar“), aber getrennt abgelegt, bis sie umgesetzt sind.
# Ablauf der Umsetzung je Tafel: die Sitzung, die den Code baut, zieht die Tafel im selben Zweig nach design/boards
# (b12.py …), nimmt ihre Klicks in actions.py, docs/ui/CLICKS.md und design/conformance/coverage.toml auf und nimmt
# sie hier heraus – so bleibt die Konformanz-CI grün.
#
# Aufruf:  python3 design/entwuerfe/entwuerfe.py      -> project/*.dc.html, boards-layout.json, KLICKS.md, index.html
#          python3 design/entwuerfe/vorschau.py       -> vorschau/*.png (Headless-Chrome, Schriften aus assets/fonts)
import json, os, re, sys, tempfile, glob
sys.dont_write_bytecode = True
DRAFTS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(DRAFTS))
BOARDS = os.path.join(REPO, 'design', 'boards')
os.environ['ULTAR_TOKENS'] = os.path.join(REPO, 'design', 'tokens.toml')
sys.path.insert(0, BOARDS)
import gen
import actions as _actions
from icons import I as _ICONS
# The approved board scripts write their boards when imported: send that output to a throw-away folder.
gen.ROOT = tempfile.mkdtemp(prefix='ultar-entwurf-')
import b1, b3, b4, b5, b6, b7, b8, b9, b11
from b2 import notif
OUT = os.path.join(DRAFTS, 'project')
gen.ROOT = OUT
os.makedirs(OUT, exist_ok=True)
for f in glob.glob(os.path.join(OUT, '*.dc.html')):
    os.remove(f)
from gen import *
from b3 import settings
from b5 import store_side
from b4 import frame
from b6 import phone, avatar
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, big, what, system_line, mtoast, mono, lead, peer
from b11 import helper, said
from b1 import item

APPROVED = set(_actions.ACTIONS)
FIRST = len(gen.order)
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# ---------- new actions of the drafts: name -> (what it does, row of OFFEN-PLAN) ----------
NEW = {
    # Explorer (9.3, 9.4, 6.1d)
    'files.tab': ('Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab.', '9.4'),
    'files.tab.close': ('Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again.', '9.4'),
    'files.tab.new': ('Opens a new tab with the start page (Ctrl+T).', '9.4'),
    'files.crumb': ('Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed.', '9.3'),
    'files.start': ('Opens the start page: pinned folders and recently used files.', '9.4'),
    'files.device': ('Opens "This device": every storage as a tile with its usage bar, no drive letters.', '9.4'),
    'files.volume': ('Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it.', '9.4'),
    'files.area': ('Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app".', '9.4'),
    'files.area.all': ('Switch "Show all data": the areas show everything, not only "Files of the app". Off by default.', '9.4'),
    'files.shared': ('Opens the shared folders: folders that several areas see at the same time.', '9.4'),
    'files.peer': ('Opens what a paired device shares through Mesh; a device that is not connected is shown disabled.', '9.4'),
    'files.recent': ('Opens the recently used file with its app; right click offers "Show in folder".', '9.4'),
    'files.pin': ('Opens the pinned folder; right click offers "Unpin".', '9.4'),
    'files.scope': ('Chooses where the search looks: this folder, or everywhere (all places and areas the person may see).', '9.4'),
    'files.view': ('Switches the folder between grid and list.', '9.3'),
    'files.preview': ('Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step.', '9.4'),
    'files.preview.open': ('Opens the previewed file with its app.', '9.4'),
    'files.split': ('Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side.', '9.4'),
    'files.side': ('Makes this side the active one (accent edge). Shift+F5 copies, Shift+F6 moves the selection to the other side.', '9.4'),
    'files.select': ('Selects the row; Ctrl and Shift add rows. The menu then applies to all selected items.', '6.1d'),
    # Store (2.13)
    'store.rollback': ('Asks "Go back to <version>?" (data stays) and then installs the kept previous package. Only the one previous version is kept.', '2.13'),
    'store.rollback.confirm': ('Goes back to the previous version; the newer one is removed and offered again only when a still newer one arrives.', '2.13'),
    'store.rollback.cancel': ('Closes the question; nothing changes.', '2.13'),
    # Helper (5.3a, 5.10, 5.14b)
    'assistant.back': ('Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right).', '5.3a'),
    'assistant.memory.edit': ('Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line).', '5.3a'),
    'assistant.memory.field': ('The text of the note or task, one line, at most 500 characters.', '5.3a'),
    'assistant.memory.save': ('Saves the changed line; the list shows it at once.', '5.3a'),
    'assistant.memory.cancel': ('Leaves the line unchanged.', '5.3a'),
    'assistant.memory.forget': ('Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget).', '5.3a'),
    'assistant.memory.forget_all': ('Asks in the system dialog "Forget all notes and tasks?" and then removes them all.', '5.3a'),
    'assistant.flow.new': ('Opens "New routine": first the trigger, then the steps in the person\'s words.', '5.10'),
    'assistant.flow.open': ('Opens the routine: trigger, steps, last runs, Delete.', '5.10'),
    'assistant.flow.toggle': ('Switches the routine on or off; off it never runs by itself.', '5.10'),
    'assistant.flow.trigger': ('Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message.', '5.10'),
    'assistant.flow.folder': ('Opens the system folder dialog; the routine watches only this folder (no path is typed).', '5.10'),
    'assistant.flow.next': ('Goes on to the steps of the routine.', '5.10'),
    'assistant.flow.cancel': ('Closes the dialog; nothing is saved.', '5.10'),
    'model.tier': ('Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason.', '5.14b'),
    'model.install': ('Asks in the system dialog (model.confirm.install) and then loads, checks and sets up the package.', '5.14b'),
    'model.remove': ('Asks in the system dialog (model.confirm.remove) and then removes the model; shared files stay.', '5.14b'),
    'model.later': ('Closes the card; the helper answers from the handbook without a model.', '5.14b'),
    'installer.model.tier': ('Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space.', '5.14c'),
    'installer.model.voice': ('Switch: voice control "Hey KM" (adds the voice model).', '5.14c'),
    'installer.model.source': ('Chooses where the model comes from: the installation stick (folder ultar-models, no network), the Ultar server, or later.', '5.14c'),
    # Handbook (5.13)
    'manual.section': ('Opens the section; the list marks the open one.', '5.13'),
    'manual.search': ('Searches titles and text of the handbook in the chosen language; Arabic tolerant as the helper.', '5.13'),
    'manual.ask': ('Opens the helper with this section as the topic ("Ask about this").', '5.13'),
    'manual.language': ('Chooses the language of the handbook: العربية, English, Deutsch.', '5.13'),
    # Mesh (6.13a)
    'mesh.pair.scan': ('Opens the camera to read the QR code of the other device; the code field is filled and pairing still waits for "Pair".', '6.13'),
    # Phone contacts (1.8)
    'phone.tab': ('Shows the page: Dial, Calls or Contacts.', '1.8'),
    'phone.contacts.search': ('Filters the contacts by name or number while typing.', '1.8'),
    'phone.contacts.add': ('Opens the empty form "New contact" (name and number).', '1.8'),
    'phone.contacts.open': ('Selects the contact; its card shows at the end side (on a phone: a page).', '1.8'),
    'phone.contacts.call': ('Calls the number of the contact on the chosen way.', '1.8'),
    'phone.contacts.edit': ('Opens the form "Edit contact" with name and number.', '1.8'),
    'phone.contacts.remove': ('Asks "Remove <name>?" (calls stay in the list) and then removes the contact.', '1.8'),
    # Media (9.7c-e)
    'media.play': ('Plays or pauses (Space).', '9.7d'),
    'media.prev': ('Previous file of the list.', '9.7d'),
    'media.next': ('Next file of the list.', '9.7d'),
    'media.seek': ('Position in the file; arrow keys step 10 s.', '9.7d'),
    'media.volume': ('Volume of this app only, on top of the system volume; arrow keys step 5.', '9.7e'),
    'media.mute': ('Mutes or unmutes this app.', '9.7e'),
    'media.subtitles': ('Opens the list of subtitle tracks: in the file, beside the file (.srt, .vtt, .ass), off, add a file.', '9.7c'),
    'media.subtitle.track': ('Chooses the subtitle track; the check marks the shown one.', '9.7c'),
    'media.fullscreen': ('Full screen (F); Esc leaves it.', '9.7c'),
    'media.list': ('Shows or hides the play list at the end side.', '9.7d'),
    'media.shuffle': ('Switches random order on or off.', '9.7d'),
    'media.repeat': ('Steps through: no repeat, repeat the list, repeat this file.', '9.7d'),
    'media.list.choose': ('Chooses a saved list or "This folder".', '9.7d'),
    'media.list.save': ('Saves the current list under a name (a file in Music).', '9.7d'),
    'media.list.item': ('Plays this entry; dragging changes the order.', '9.7d'),
    # Archive (9.8b)
    'files.peek.extract': ('Extracts this one entry: the system folder dialog asks where (default: beside the archive).', '9.8b'),
    'files.peek.extract_all': ('Extracts everything into a new folder beside the archive.', '9.8b'),
    'files.peek.close': ('Closes the list.', '9.8b'),
    'files.peek.password': ('Password of the protected archive; a wrong one shows "Wrong password" below the field.', '9.8b'),
    'files.peek.unlock': ('Opens the archive with the typed password.', '9.8b'),
    # Disks (9.13)
    'disks.format.name': ('Name of the new file system (FAT32 at most 11 characters, exFAT 15, ext4 16); an error text below the field says what does not fit.', '9.13'),
    'disks.format.fs': ('Chooses the file system: FAT32, exFAT or ext4 (one of a radio group).', '9.13'),
    'disks.format.erase': ('Chooses "Format only" or "Erase completely" (slow).', '9.13'),
    'disks.format.go': ('Formats after this question; the window shows the progress in percent.', '9.13'),
    'disks.format.cancel': ('Closes the dialog; nothing is written.', '9.13'),
    # Browser (9.16)
    'browser.menu': ('Opens the browser menu below the button (Alt+F); a second click or Esc closes it.', '9.16'),
    'browser.zoom': ('Makes the page smaller or larger in steps of 10 % (Ctrl+− / Ctrl++); the middle resets to 100 %.', '9.16'),
    # Camera and the system question (4.1c)
    'camera.mode': ('Chooses what the camera is used for: photo, video, document.', '4.1c'),
    'camera.record': ('Starts or stops the video. The first time, the system asks whether the camera may use the microphone.', '4.1c'),
    'perm.allow': ('System question: allows the app this right; it can be taken back in Settings › Privacy and security.', '4.1c'),
    'perm.deny': ('System question: refuses; the video is recorded without sound and the app says so.', '4.1c'),
    # Installer: repair keeping the data (P5.7, SEC-7; draft, approval open)
    'installer.repair.confirm': ('Repair: the disk name typed again confirms that the system is rewritten; the data partition and the partition table stay untouched.', 'P5.7'),
}
assert not set(NEW) & APPROVED, 'draft action already approved: %s' % sorted(set(NEW) & APPROVED)
for k, (text, rowno) in NEW.items():
    _actions.ACTIONS[k] = (text, 'TAF-1 %s' % rowno)

# ---------- new icons of the drafts (same 24 grid and stroke; not yet in ultar-ui) ----------
NEW_ICONS = {
    'subtitles': ('M3 5h18v14H3zM7 12h4M13 12h4M7 15h10', 'subtitles'),
    'shuffle': ('M4 7h3l10 10h3M4 17h3l3-3M14 10l3-3h3M18 5l2 2-2 2M18 15l2 2-2 2', 'random order'),
    'repeat': ('M4 11V9a2 2 0 0 1 2-2h13M16 4l3 3-3 3M20 13v2a2 2 0 0 1-2 2H5M8 20l-3-3 3-3', 'repeat'),
    'book': ('M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM5 17a3 3 0 0 1 3-3h11M9 8h6', 'handbook'),
    'clipboard': ('M9 3h6v4H9zM7 5H5v16h14V5h-2', 'clipboard'),
    'split': ('M3 5h18v14H3zM12 5v14', 'two sides next to each other'),
}
for k, (d, meaning) in NEW_ICONS.items():
    assert k not in _ICONS, k
    _ICONS[k] = dict(d=d, meaning=meaning, mirror=False)

META = {}   # board -> (OFFEN-PLAN rows, German description)
# Boards drafted after the owner's approval of 21.12.2026: shown as drafts until he approves them.
PENDING = {'InstallerRepair.dc.html'}
def status_of(n):
    return 'ENTWURF – Freigabe durch den Inhaber offen' if n in PENDING else 'freigegeben 21.12.2026, Umsetzung offen'
def draft(name, theme='dark', rtl=True):
    begin(name + '.dc.html', theme, rtl)
def done(title, w, h, body, rows, text):
    META[cx.name] = (rows, text)
    out(title, w, h, body, ('ENTWURF (Freigabe offen) · ' if cx.name in PENDING else 'FREIGEGEBEN (Inhaber 21.12.2026) · ') + text, len({m[0] for m in META.values()}))

def muted(s):
    return f'<span style="font-size: {f12}; color: {t.mute}">{tx(s)}</span>'
def label(s):
    """Small heading inside a side bar or a list."""
    return f'<div style="padding: {s2} {s3} {s1}; font-size: {f12}; font-weight: {w6}; color: {t.mute}">{tx(s)}</div>'
def hr():
    return f'<div aria-hidden="true" style="height: {HAIR}; flex: none; background: {t.line}; margin: {s1} 0"></div>'
def main_(inner, pad=None):
    return f'<main style="flex: 1; min-width: 0; padding: {pad or (s5 + " " + s6)}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main>'
def crumbhead(back_label, back_act, title, subtext='', end=''):
    return f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn(back_label, "back", back_act)}<div style="flex: 1">{h1(title)}{sub(subtext) if subtext else ""}</div>{end}</div>'
def kind_box(icon):
    return f'<span style="width: {tgt}; height: {tgt}; flex: none; border-radius: {r_ctl}; background: {t.raised}; border: {HAIR} solid {t.line}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center; color: {t.mute}">{ic(icon, True)}</span>'
def popup_at(inner, top, start):
    """An open menu or list placed on the board (grid units from the top and the start side)."""
    return f'<div style="position: absolute; top: {g(top)}; inset-inline-start: {g(start)}; z-index: 6; display: flex; align-items: flex-start; gap: {s1}">{inner}</div>'
def mlabel(s):
    return f'<div role="presentation" style="height: {s6}; flex: none; padding: 0 {s2}; display: flex; align-items: center; font-size: {f12}; color: {t.mute}">{tx(s)}</div>'

# =====================================================================================================
# 9.3 / 9.4 / 6.1d – Explorer (D0): weit ar/en, mittel ar/en, kompakt ar
# =====================================================================================================
def ftab(label_, active, icon='kind-folder'):
    lab = L('إغلاق لسان «%s»', 'Close tab "%s"') % plain(label_)
    return (f'<div style="height: {tgt}; display: flex; align-items: center; border-radius: {r_ctl}; background: {t.surface if active else "transparent"}; border: {HAIR} solid {t.ctl if active else "transparent"}; box-sizing: border-box">'
            f'<button role="tab" aria-selected="{"true" if active else "false"}"{act("files.tab", label_)} style="height: 100%; padding: 0 {s2}; display: inline-flex; align-items: center; gap: {s2}; font-weight: {w6 if active else w4}"><span style="display: inline-flex; color: {t.mute}">{ic(icon, True)}</span><span>{tx(label_)}</span></button>{ibtn(lab, "close", "files.tab.close")}</div>')
def ftabs(tabs):
    return (f'<div role="tablist" aria-label="{L("الألسنة", "Tabs")}" style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s1}; padding: 0 {s2}; background: {t.raised}; border-bottom: {HAIR} solid {t.line}">'
            + ''.join(ftab(*x) for x in tabs) + ibtn(L('لسان جديد', 'New tab'), 'plus', 'files.tab.new') + '</div>')
def crumbs(parts):
    sep = f'<span aria-hidden="true" style="display: inline-flex; color: {t.mute}">{ic("forward", True)}</span>'
    items = []
    for i, p in enumerate(parts):
        last = i == len(parts) - 1
        items.append(f'<button{act("files.crumb", p)}{" aria-current=\"page\"" if last else ""} style="height: {tgt}; padding: 0 {s2}; border-radius: {r_ctl}; font-weight: {w6 if last else w4}; white-space: nowrap">{tx(p)}</button>')
    return f'<nav aria-label="{L("المسار", "Path")}" style="flex: 1; min-width: 0; height: {tgt}; padding: 0 {s1}; border-radius: {r_ctl}; border: {HAIR} solid {t.ctl}; box-sizing: border-box; display: flex; align-items: center; gap: {s1}; overflow: hidden">{sep.join(items)}</nav>'
def ftools(parts, search_label, preview_on=False, split_on=False, compact_search=False):
    nav = ibtn(L('رجوع', 'Back'), 'back', 'files.back') + ibtn(L('إلى الأمام', 'Forward'), 'forward', 'files.forward', state='disabled')
    srch = searchbox(search_label, 'files.search', width=g(48 if compact_search else 64))
    scope = select(L('هنا', 'Here'), L('أين يُبحث', 'Search where'), 'files.scope')
    views = (ibtn(L('عرض كقائمة', 'Show as list'), 'apps', 'files.view') + ibtn(L('جزء المعاينة', 'Preview pane'), 'eye', 'files.preview', active=preview_on)
             + ibtn(L('جهتان متجاورتان', 'Two sides'), 'split', 'files.split', active=split_on))
    return f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s3}; border-bottom: {HAIR} solid {t.line}">{nav}{crumbs(parts)}{srch}{scope}{views}</div>'
def fside(active, width=60, areas=True):
    def p(icon, lab, key, a, end=''):
        return b1.place(icon, lab, key == active, a, end)
    inner = (p('clock', L('البداية', 'Start'), 'start', 'files.start') + p('device', L('هذا الجهاز', 'This device'), 'device', 'files.device')
             + label(L('الأماكن', 'Places')) + p('home', L('المجلد الرئيسي', 'Home folder'), 'home', 'files.place') + p('place-documents', L('المستندات', 'Documents'), 'docs', 'files.place')
             + p('place-downloads', L('التنزيلات', 'Downloads'), 'down', 'files.place') + p('place-pictures', L('الصور', 'Pictures'), 'pics', 'files.place')
             + p('usb', L('ذاكرة KINGSTON', 'KINGSTON drive'), 'usb', 'files.drive', ibtn(L('إخراج ذاكرة KINGSTON', 'Eject KINGSTON drive'), 'eject', 'files.eject')))
    if areas:
        inner += (label(L('المناطق المعزولة', 'Separated areas')) + p('package', L('برامج Linux', 'Linux programs'), 'linux', 'files.area') + p('windows', 'Notepad++', 'win', 'files.area')
                  + p('android', 'Signal', 'and', 'files.area') + p('cells', L('حاوية web-dev', 'Container web-dev'), 'cell', 'files.area')
                  + label(L('مشترك وأجهزتي', 'Shared and my devices')) + p('sharing', L('المجلدات المشتركة', 'Shared folders'), 'shared', 'files.shared') + p('phone', 'KM One', 'peer', 'files.peer'))
    inner += hr() + p('bin', L('سلة المحذوفات', 'Trash'), 'trash', 'files.trashplace')
    return sidebar(L('الأماكن', 'Places'), inner, width)
def frow(icon, name, where, when, size='', selected=False, last=False, a='files.recent', check=False):
    bg = t.hover if selected else 'transparent'
    box = (f'<span aria-hidden="true" style="width: {BOX}; height: {BOX}; flex: none; border-radius: {r_ctl}; background: {t.acc if selected else t.raised}; border: {HAIR} solid {t.acctext if selected else t.ctl}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center; color: {t.onacc}">{ic("check", True) if selected else ""}</span>' if check else '')
    return (f'<button{act(a, name)} aria-selected="{"true" if selected else "false"}" style="width: 100%; min-height: {tgt}; padding: {s1} {s3}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; background: {bg}; border-bottom: {"none" if last else HAIR + " solid " + t.line}">'
            f'{box}<span style="display: inline-flex; color: {t.mute}">{ic(icon, True)}</span><span style="flex: 3; min-width: 0; text-align: start"><bdi>{name}</bdi></span><span style="flex: 2; min-width: 0; font-size: {f12}; color: {t.mute}; text-align: start">{tx(where)}</span>'
            f'<span style="flex: 1; font-size: {f12}; color: {t.mute}; text-align: start">{tx(when)}</span>{"<span style=\"width: " + g(16) + "; font-size: " + f12 + "; color: " + t.mute + "; text-align: end\">" + tx(size) + "</span>" if size else ""}</button>')
def fhead(cols):
    return f'<div role="row" style="display: flex; gap: {s3}; padding: {s1} {s3}; font-size: {f12}; color: {t.mute}; border-bottom: {HAIR} solid {t.line}">' + ''.join(f'<span role="columnheader" style="flex: {fl}">{tx(c)}</span>' for c, fl in cols) + '</div>'
def preview_pane(icon, name, facts, actions_):
    pic = f'<div aria-hidden="true" style="height: {g(36)}; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic(icon)}</div>'
    rows_ = ''.join(f'<div style="display: flex; gap: {s2}; font-size: {f12}"><span style="flex: 1; color: {t.mute}">{tx(k)}</span><span>{tx(v)}</span></div>' for k, v in facts)
    return f'<aside aria-label="{L("المعاينة", "Preview")}" style="width: {g(72)}; flex: none; padding: {s4}; box-sizing: border-box; border-inline-start: {HAIR} solid {t.line}; background: {t.bar}; display: flex; flex-direction: column; gap: {s3}">{pic}<div style="font-weight: {w6}"><bdi>{name}</bdi></div>{rows_}<div style="display: flex; flex-direction: column; gap: {s2}">{actions_}</div></aside>'

# --- weit, dunkel, Arabisch: Startseite mit angehefteten Ordnern, zuletzt benutzt, Vorschau ---
draft('ExplorerStart')
pins = ''.join(item('kind-folder', n, a='files.pin', selected=(i == 0)) for i, n in enumerate(('مشاريع', 'عقود', 'فواتير 2026', 'صور العائلة')))
recent = (fhead([('الاسم', 3), ('المكان', 2), ('آخر استعمال', 1), ('الحجم', 0)])
          + frow('kind-text', 'تقرير الربع الرابع.docx', 'المستندات › مشاريع', 'اليوم 16:20', '84 KB', selected=True)
          + frow('kind-sheet', 'ميزانية 2027.xlsx', 'المستندات', 'اليوم 11:05', '1.2 MB')
          + frow('kind-image', 'مخطط المكتب.png', 'التنزيلات', 'أمس', '3.4 MB')
          + frow('kind-text', 'notes.txt', 'Notepad++ (منطقة معزولة)', 'أمس', '6 KB')
          + frow('kind-folder', 'فواتير 2026', 'المستندات', '19 كانون الأول', '', last=True))
start_body = (f'<section aria-label="مثبَّتة" style="display: flex; flex-direction: column; gap: {s2}">{h2("مثبَّتة")}<div style="display: flex; gap: {s2}">{pins}</div></section>'
              + f'<section aria-label="المستعملة مؤخراً" style="display: flex; flex-direction: column; gap: {s2}; min-height: 0">{h2("المستعملة مؤخراً")}' + card(recent) + '</section>'
              + note('البداية هي الصفحة الأولى في كل لسان جديد. لا يُكتب مسار في أي مكان: المسار أزرار، و Ctrl+L يحوّله إلى حقل عند الحاجة فقط.'))
pv = preview_pane('kind-text', 'تقرير الربع الرابع.docx', [('النوع', 'مستند'), ('الحجم', '84 KB'), ('عُدّل', 'اليوم 16:20'), ('المكان', 'المستندات › مشاريع')],
                  button('فتح', 'files.preview.open', 'primary', name='فتح تقرير الربع الرابع.docx') + sub('مفتاح المسافة يفتح المعاينة السريعة، والأسهم تنتقل بين الملفات.'))
ex_body = (ftabs([('البداية', True, 'clock'), ('المستندات', False), ('ذاكرة KINGSTON', False, 'usb')])
           + ftools(['البداية'], 'ابحث في الأسماء والمحتوى', preview_on=True)
           + f'<div style="flex: 1; display: flex; min-height: 0">{fside("start")}{main_(start_body, s4 + " " + s5)}{pv}</div>')
done('الملفات – البداية', W, H, appwindow('الملفات', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{ex_body}</div>', ibtn('رجوع', 'back', 'files.back')),
     '9.3', 'Explorer D2 · weit · dunkel · Arabisch: Reiter, Krümelpfad, Start (angeheftet + zuletzt), Seitenleiste mit Orten, Bereichen, Gemeinsam, Verbund; Vorschau als Seitenbereich')

# --- weit, hell, Englisch: Dieses Gerät mit Belegungskacheln und Bereiche ---
draft('ExplorerDevice', 'light', False)
def vtile(icon, name, kind, pct, free_, eject=False, ro=False):
    end = ibtn('Eject ' + name, 'eject', 'files.eject') if eject else ''
    tag = badge('Read only', 'mute', 'lock') if ro else ''
    return (f'<article style="border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}; padding: {s3}; display: flex; flex-direction: column; gap: {s2}">'
            f'<div style="display: flex; align-items: center; gap: {s2}"><button{act("files.volume", name)} style="flex: 1; min-width: 0; display: flex; align-items: center; gap: {s3}; border-radius: {r_ctl}; text-align: start">{app_symbol(icon, SYMBOL)}<span style="display: block; min-width: 0"><span style="display: block; font-weight: {w6}">{name}</span><span style="display: block; font-size: {f12}; color: {t.mute}">{kind}</span></span></button>{tag}{end}</div>'
            f'{progress("Used space of " + name, pct)}<div style="font-size: {f12}; color: {t.mute}">{free_}</div></article>')
tiles_ = (vtile('disk', 'Internal storage', 'Ultar OS · encrypted', 62, '380 GB free of 1 TB') + vtile('disk', 'Windows', 'Second partition', 81, '45 GB free of 240 GB', ro=True)
          + vtile('usb', 'KINGSTON', 'USB drive', 34, '21 GB free of 32 GB', eject=True) + vtile('disk', 'SD card', 'Card reader', 12, '56 GB free of 64 GB', eject=True)
          + vtile('phone', 'KM One', 'Phone by cable', 48, '66 GB free of 128 GB', eject=True))
def atile(icon, name, kind, text):
    return (f'<button{act("files.area", name)} style="border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}; padding: {s3}; display: flex; align-items: center; gap: {s3}; text-align: start">'
            f'{app_symbol(icon, SYMBOL)}<span style="flex: 1; min-width: 0; display: block"><span style="display: block; font-weight: {w6}">{name}</span><span style="display: block; font-size: {f12}; color: {t.mute}">{kind} · {text}</span></span>{ic("forward", True)}</button>')
areas_ = (atile('package', 'Linux programs', 'Linux area', 'Files of the app') + atile('windows', 'Notepad++', 'Windows program', 'Files of the app')
          + atile('android', 'Signal', 'Android app', 'Files of the app') + atile('cells', 'web-dev', 'Container', 'Files of the app'))
allsw = f'<div style="display: flex; align-items: center; gap: {s2}">{muted("Show all data")}{switch(False, "Show all data of the areas", "files.area.all")}</div>'
dev_body = (f'<section aria-label="This device" style="display: flex; flex-direction: column; gap: {s2}">{h2("This device")}{sub("Every storage with its name and symbol. No drive letters.")}<div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: {s3}">{tiles_}</div></section>'
            + f'<section aria-label="Separated areas" style="display: flex; flex-direction: column; gap: {s2}"><div style="display: flex; align-items: flex-end; gap: {s3}"><div style="flex: 1">{h2("Separated areas")}{sub("Apps from other systems keep their files apart. By default you see only the files of each app.")}</div>{allsw}</div><div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: {s3}">{areas_}</div></section>'
            + hint('info', 'Files from a separated area carry their origin', 'They never run from here. Copy them with Send to, dragging, or Ctrl+C and Ctrl+V; each transfer is logged.'))
ex2 = (ftabs([('This device', True, 'device'), ('Documents', False)]) + ftools(['This device'], 'Search names and content everywhere')
       + f'<div style="flex: 1; display: flex; min-height: 0">{fside("device")}{main_(dev_body, s4 + " " + s5)}</div>')
done('Files – This device', W, H, appwindow('Files', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{ex2}</div>', ibtn('Back', 'back', 'files.back')),
     '9.3', 'Explorer D2 · weit · hell · Englisch: „Dieses Gerät“ mit Belegungskacheln (intern, Partition, USB, SD, Handy am Kabel) und „Bereiche“ mit Schalter „Alle Daten zeigen“')

# --- mittel, dunkel, Arabisch: zwei Seiten nebeneinander ---
draft('ExplorerTwoSides')
def fpane(active, tabs, parts, rows_):
    edge = f'{RING} solid {t.acctext}' if active else f'{HAIR} solid {t.line}'
    return (f'<section aria-label="{"الجهة النشطة" if active else "الجهة الأخرى"}" style="flex: 1; min-width: 0; display: flex; flex-direction: column; border-radius: {r_card}; border: {edge}; overflow: hidden; background: {t.surface}">'
            + ftabs(tabs)
            + f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s2}; border-bottom: {HAIR} solid {t.line}">{crumbs(parts)}{badge("نشطة", "acc", "check") if active else button("تفعيل", "files.side", "quiet", name="تفعيل هذه الجهة")}</div>'
            + fhead([('الاسم', 3), ('عُدّل', 2)]) + ''.join(rows_) + '</section>')
def srow_(icon, name, when, sel=False, last=False):
    return frow(icon, name, '', when, selected=sel, last=last, a='files.item')
left = fpane(True, [('المستندات', True)], ['المجلد الرئيسي', 'المستندات'], [srow_('kind-folder', 'مشاريع', '20 كانون الأول'), srow_('kind-text', 'تقرير الربع الرابع.docx', 'اليوم', True), srow_('kind-sheet', 'ميزانية 2027.xlsx', 'اليوم', True), srow_('kind-image', 'مخطط المكتب.png', 'أمس', last=True)])
right = fpane(False, [('ذاكرة KINGSTON', True, 'usb'), ('الصور', False)], ['ذاكرة KINGSTON', 'نسخ'], [srow_('kind-folder', 'أرشيف 2025', '3 كانون الثاني'), srow_('kind-text', 'عقد الإيجار.pdf', '12 تشرين الثاني', last=True)])
keys_ = f'<div style="display: flex; flex-wrap: wrap; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{key("F6")}<span>{tx("الجهة الأخرى")}</span>{key("Shift+F5")}<span>{tx("نسخ المحدَّد إلى الجهة الأخرى")}</span>{key("Shift+F6")}<span>{tx("نقل")}</span>{key("Ctrl+Shift+D")}<span>{tx("جهة واحدة")}</span></div>'
two = ftools(['المستندات'], 'ابحث هنا', split_on=True, compact_search=True) + f'<div style="flex: 1; min-height: 0; padding: {s3}; display: flex; flex-direction: column; gap: {s3}"><div style="flex: 1; min-height: 0; display: flex; gap: {s3}">{left}{right}</div>{sub("ملفان محدَّدان في الجهة النشطة · 1.3 MB")}{keys_}</div>'
done('الملفات – جهتان', MW, MH, appwindow('الملفات', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{two}</div>'),
     '9.3', 'Explorer D2 · mittel (960×640) · dunkel · Arabisch: zwei Seiten mit eigenen Reitern und Pfaden, aktive Seite mit Goldrand, Tasten F6/Umschalt+F5/F6 (gebaut 9.4, Tafel fehlte)')

# --- mittel, hell, Englisch: Kontextmenü „Senden an ▸“ (6.1d, B9) mit mehreren Dateien ---
draft('ExplorerSendTo', 'light', False)
lst = (fhead([('Name', 3), ('Place', 2), ('Modified', 1)])
       + frow('kind-text', 'Q4 report.docx', 'Documents', 'Today', selected=True, a='files.select', check=True)
       + frow('kind-sheet', 'Budget 2027.xlsx', 'Documents', 'Today', selected=True, a='files.select', check=True)
       + frow('kind-image', 'Office plan.png', 'Documents', 'Yesterday', selected=True, a='files.select', check=True)
       + frow('kind-folder', 'Projects', 'Documents', '20 Dec', a='files.select', check=True, last=True))
menu1 = panel(mitem('Open', 'kind-text', chevrons=True) + mitem('Open with', sub=True, chevrons=True) + msep()
              + mitem('Send to', 'mesh', sub=True, lit=True, chevrons=True) + mitem('Share with an app…', 'sharing', chevrons=True) + msep()
              + mitem('Compress (zip)', 'package', chevrons=True) + mitem('Copy', 'copy', 'Ctrl+C', chevrons=True) + mitem('Move to the Trash', 'trash', 'Del', danger=True, chevrons=True) + msep()
              + mitem('Properties', 'info', 'Alt+Enter', chevrons=True), 'Menu for 3 items', width=60)
menu2 = panel(mlabel('Separated areas') + mitem('Linux programs', 'package') + mitem('Signal (Android)', 'android')
              + mlabel('Drives') + mitem('KINGSTON drive', 'usb') + mlabel('My devices (Mesh)') + mitem('KM One', 'phone') + mitem('beelink · not connected', 'server', disabled=True), 'Send to', width=56)
sbody = (ftools(['Home folder', 'Documents'], 'Search here', compact_search=True)
         + f'<div style="flex: 1; min-height: 0; padding: {s4}; display: flex; flex-direction: column; gap: {s3}">{h2("Documents")}' + note('Send to copies; the receiving device asks its person first. An area receives the files in its folder "Shared". Folders and whole drives can be sent as well.')
         + f'{card(lst)}{sub("3 items selected · 4.7 MB")}</div>')
done('Files – Send to', MW, MH, appwindow('Files', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{sbody}</div>', overlay=popup_at(menu1 + f'<div style="padding-top: {g(12)}">{menu2}</div>', 66, 70)),
     '9.3 · 6.1d · B9', 'Explorer · mittel · hell · Englisch: Kontextmenü für mehrere Dateien mit „Senden an ▸“ (Bereiche, Laufwerke, Verbund-Geräte; nicht verbundenes Gerät deaktiviert)')

# --- kompakt, dunkel, Arabisch: Orte als Startseite, Aktionen im Blatt von unten ---
draft('CompactExplorer')
def cvol(icon, name, pct, free_):
    return (f'<button{act("files.volume", name)} style="width: 100%; padding: {s3}; box-sizing: border-box; border-radius: {r_card}; background: {t.surface}; border: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s2}; text-align: start">'
            f'<span style="display: flex; align-items: center; gap: {s3}">{app_symbol(icon, SYMBOL)}<span style="flex: 1; font-weight: {w6}">{tx(name)}</span></span>{progress("المساحة المستعملة في " + name, pct)}<span style="font-size: {f12}; color: {t.mute}">{tx(free_)}</span></button>')
cbody = (apptitle('الملفات', None, ibtn('بحث في كل مكان', 'search', 'files.search', small=False, big=True))
         + f'<div style="display: grid; grid-template-columns: 1fr 1fr; gap: {s2}">{cvol("disk", "هذا الهاتف", 48, "66 GB متاحة")}{cvol("usb", "KINGSTON", 34, "21 GB متاحة")}</div>'
         + h2('المستعملة مؤخراً', f14) + card(row('تقرير الربع الرابع.docx', 'المستندات · اليوم', '', icon='kind-text') + row('مخطط المكتب.png', 'التنزيلات · أمس', '', icon='kind-image', last=True)))
def srowc(icon, label_, sub_=''):
    return f'<button{act("menu.item", label_)} style="width: 100%; min-height: {touch}; padding: 0 {s2}; box-sizing: border-box; border-radius: {r_ctl}; display: flex; align-items: center; gap: {s3}; text-align: start"><span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span><span style="flex: 1; display: block"><span style="display: block">{tx(label_)}</span>{"<span style=\"display: block; font-size: " + f12 + "; color: " + t.mute + "\">" + tx(sub_) + "</span>" if sub_ else ""}</span></button>'
csheet = bottom_sheet('تقرير الربع الرابع.docx', f'<div style="display: flex; align-items: center; gap: {s3}">{kind_box("kind-text")}<div style="flex: 1">{h2("تقرير الربع الرابع.docx")}{sub("84 KB · اليوم 16:20")}</div></div>'
                      + srowc('kind-text', 'فتح') + srowc('mesh', 'إرسال إلى…', 'منطقة، ذاكرة، أو جهاز مقترن') + srowc('sharing', 'مشاركة مع تطبيق…') + srowc('package', 'ضغط (zip)') + srowc('info', 'الخصائص') + srowc('trash', 'نقل إلى سلة المحذوفات'))
done('الهاتف – الملفات', PW, PH, statusbar() + screen(cbody) + gesturebar() + csheet,
     '9.3', 'Explorer · kompakt 360×800 · dunkel · Arabisch: Speicher als Startseite, zuletzt benutzt, langes Drücken öffnet die Aktionen im Blatt von unten')

# =====================================================================================================
# 2.13 – Store: Verlauf und Zurückrollen
# =====================================================================================================
draft('StoreVersions', 'light', False)
def vrow(ver, when, state, ctl='', last=False):
    return row('Version ' + ver, when, state + ctl, last=last)
versions = card(cardhead('Versions', 'The version before the last update stays on this device, so you can go back.')
                + vrow('1.4.2', 'Installed 20 Dec 2026 · 38 MB', badge('Installed', 'ok', 'check'))
                + vrow('1.4.1', 'Kept on this device · 36 MB', '', button('Go back to 1.4.1', 'store.rollback', icon='reload'))
                + vrow('1.3.0', 'Not kept · 2 Nov 2026', badge('Removed', 'mute'), last=True))
news = card(cardhead('What is new in 1.4.2') + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s1}">{sub("Subtitles in the file are shown. The volume can be set in the app.")}{sub("Signed by KM Code Craft · checked on 20 Dec 2026")}</div>')
apphead = (f'<div style="display: flex; align-items: center; gap: {s4}">{ibtn("Back to Installed", "back", "store.back")}{app_symbol("media", SYMBOL)}'
           f'<div style="flex: 1">{h1("Media")}<div style="font-size: {f12}; color: {t.mute}; display: flex; align-items: center; gap: {s1}">{ic("check", True)}<span>KM Code Craft · verified</span></div></div>{button("Open", "store.launch", "primary", name="Open Media")}</div>')
rb = dialog('Go back to Media 1.4.1?', 'Version 1.4.2 is removed. Your music, lists and settings stay. Media is updated again only when a version newer than 1.4.2 arrives.',
            button('Cancel', 'store.rollback.cancel') + button('Go back', 'store.rollback.confirm', 'primary'))
done('Ultar Store – Media: versions', W, H, appwindow('Ultar Store', store_side('installed') + main_(apphead + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{versions}</div><div style="width: {g(110)}; flex: none">{news}</div></div>'), overlay=rb),
     '2.13', 'Store · App-Seite · hell · Englisch: Verlauf der Versionen, Zurückrollen auf die aufgehobene Vorversion mit Rückfrage (Daten bleiben)')

# =====================================================================================================
# 2.14 – Handy: Knopf an der Update-Mitteilung
# =====================================================================================================
draft('CompactUpdateNotice')
nl = (notif('bag', 'متجر Ultar', 'تحديث «الوسائط» جاهز', 'الإصدار 1.4.2 · 38 MB · يُغلق التطبيق قصيراً.', '16:40',
            button('تحديث', 'note.action', 'primary', name='الوسائط: تحديث') + button('لاحقاً', 'note.action', 'quiet', name='الوسائط: لاحقاً'))
      + notif('warning', 'متجر Ultar', 'لا توجد مساحة كافية لتحديث «المكتب»', 'المطلوب 210 MB · المتاح 90 MB.', '16:12',
              button('تحرير مساحة', 'note.action', name='المكتب: تحرير مساحة') + button('تخطّي هذا الإصدار', 'note.action', 'quiet', name='المكتب: تخطّي هذا الإصدار'))
      + notif('update', 'التحديثات', 'تحديث النظام جاهز', 'يُثبَّت عند إعادة التشغيل التالية.', '15:02', button('إعادة التشغيل الآن', 'note.action', name='تحديث النظام: إعادة التشغيل الآن')))
handle_lab = 'إغلاق الإشعارات'
handle = f'<button{act("sheet.close", handle_lab)} aria-label="{handle_lab}" style="height: {tgt}; display: flex; align-items: center; justify-content: center"><span style="width: {g(12)}; height: {s1}; border-radius: {r_round}; background: {t.mute}"></span></button>'
qsheet = (f'<section role="dialog" aria-modal="true" aria-label="الإشعارات" style="position: absolute; inset-inline: 0; top: 0; z-index: 5; border-radius: 0 0 {r_card} {r_card}; background: {t.surface}; border-bottom: {HAIR} solid {t.line}; box-shadow: {t.shadow}; padding: {s4} {s4} 0; box-sizing: border-box; display: flex; flex-direction: column; gap: {s3}">'
          f'<div style="display: flex; align-items: center; gap: {s2}">{h2("الإشعارات")}<span style="flex: 1"></span>{button("مسح الكل", "note.clear", "quiet")}</div><ul role="list" style="display: flex; flex-direction: column; gap: {s2}">{nl}</ul>'
          + note('الزر في الإشعار يعمل دون فتح المتجر. يُسأل قبل التحديث فقط إن كان التطبيق مفتوحاً وفيه عمل غير محفوظ.') + handle + '</section>')
behind = f'<div aria-hidden="true" style="position: absolute; inset: 0; z-index: 3; background: {t.scrim}"></div>'
done('الهاتف – إشعار التحديث', PW, PH, statusbar() + behind + qsheet + gesturebar(),
     '2.14', 'Kompakt · dunkel · Arabisch: Update-Mitteilung mit Knöpfen „Aktualisieren“/„Später“, Platzmangel mit „Platz freigeben“, System-Update')

# =====================================================================================================
# 5.3a – „Was der Helfer weiß“ (Einstellungen › Assistent)
# =====================================================================================================
def mem_row(text, meta, state=None, editing=False, last=False):
    if editing:
        ctl = f'<div style="display: flex; align-items: flex-end; gap: {s2}; flex: 1">{field("نص الملاحظة", "assistant.memory.field", value=text, show_label=False)}{button("إلغاء", "assistant.memory.cancel")}{button("حفظ", "assistant.memory.save", "primary")}</div>'
        return f'<div style="min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s4}; border-bottom: {"none" if last else HAIR + " solid " + t.line}; background: {t.hover}">{ctl}</div>'
    end = (state or '') + button('تعديل', 'assistant.memory.edit', 'quiet', name='تعديل: ' + text) + button('نسيان', 'assistant.memory.forget', 'quiet', name='نسيان: ' + text)
    return row(text, meta, f'<div style="display: flex; align-items: center; gap: {s2}">{end}</div>', last=last)
draft('HelperMemory')
notes_ = card(cardhead('الملاحظات', 'حفظها المساعد لأنك طلبت «تذكّر …»')
              + mem_row('رمز باب المكتب يتغيّر كل شهر', 'حُفظت 18 كانون الأول')
              + mem_row('سامر يفضّل الاتصال بعد الساعة 17:00', 'حُفظت 12 كانون الأول', editing=True)
              + mem_row('مقاس ورق الطابعة في المكتب A4', 'حُفظت 2 كانون الأول', last=True))
tasks_ = card(cardhead('المهامّ والتذكيرات', 'التذكير يظهر مرة واحدة، لا والشاشة مقفلة ولا في وضع التخفّي')
              + mem_row('الاتصال بالبنك', 'مستحقّة اليوم 17:30 · سيُذكّرك المساعد', badge('مفتوحة', 'info', 'clock'))
              + mem_row('إرسال تقرير الربع الرابع', 'أُنجزت أمس', badge('منجزة', 'ok', 'check'), last=True))
mem = (crumbhead('رجوع إلى المساعد', 'assistant.back', 'ما يعرفه المساعد', 'لا يحفظ المساعد شيئاً من تلقاء نفسه. كل شيء هنا يبقى على هذا الجهاز.', button('نسيان الكل', 'assistant.memory.forget_all', 'danger', icon='trash'))
       + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: {s4}">{notes_}{tasks_}</div><div style="width: {g(96)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
       + hint('info', 'النسيان يسأل في نافذة النظام', 'لا يستطيع المساعد نفسه أن يغيّر هذه القائمة أو يحذفها دون طلبك.')
       + hint('warn', 'القائمة مشتركة على هذا الجهاز', 'لا يفرّق المساعد بعد بين الأشخاص الذين يستعملون الجهاز.') + '</div></div>')
done('Ultar OS – ما يعرفه المساعد', W, H, settings('spark', mem), '5.3a', 'Einstellungen › Assistent › „Was der Helfer weiß“ · dunkel · Arabisch: Notizen und Aufgaben lesen, eine Zeile ändern (offen), einzeln/alle vergessen (Systemdialog)')

draft('CompactHelperMemory', 'light')
cmem = (apptitle('ما يعرفه المساعد', 'assistant.back') + sub('لا يحفظ المساعد شيئاً من تلقاء نفسه.')
        + card(cardhead('الملاحظات') + mem_row('رمز باب المكتب يتغيّر كل شهر', '18 كانون الأول') + mem_row('مقاس ورق الطابعة A4', '2 كانون الأول', last=True))
        + card(cardhead('المهامّ') + mem_row('الاتصال بالبنك', 'اليوم 17:30', last=True)) + '<div style="flex: 1"></div>' + big('نسيان الكل', 'assistant.memory.forget_all', 'danger', icon='trash'))
done('الهاتف – ما يعرفه المساعد', PW, PH, statusbar() + screen(cmem) + gesturebar(), '5.3a', 'Kompakt · hell · Arabisch: „Was der Helfer weiß“ als Seite mit Zurück')

# =====================================================================================================
# 5.10 – Auslöser-Seite (Abläufe des Helfers)
# =====================================================================================================
draft('HelperFlows')
flows = card(cardhead('الإجراءات', 'ما تطلبه مراراً يحفظه المساعد كإجراء. الخطوات الخطرة تسأل في كل تشغيل.', button('إجراء جديد', 'assistant.flow.new', 'primary', icon='plus'))
             + row('صباح المكتب', 'كل يوم 7:30 · الصوت 20، الواي فاي مفعَّل · آخر تشغيل اليوم', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "صباح المكتب", "assistant.flow.toggle")}{ibtn("فتح: صباح المكتب", "forward", "assistant.flow.open")}</div>', icon='clock')
             + row('فواتير جديدة', 'ملف جديد في المستندات › فواتير · يرتّبها حسب الشهر', f'<div style="display: flex; align-items: center; gap: {s2}">{switch(True, "فواتير جديدة", "assistant.flow.toggle")}{ibtn("فتح: فواتير جديدة", "forward", "assistant.flow.open")}</div>', icon='folder', last=True))
def trig(icon, title, text, on, body='', warn=False):
    extra = (f'<span style="display: flex; align-items: center; gap: {s1}; padding-top: {s1}; font-size: {f12}; color: {t.warn}">{ic("warning", True)}<span>{tx(text)}</span></span>' if warn else '') + body
    return radiocard(title, '' if warn else text, on, 'assistant.flow.trigger', grow=False, body=extra)
folder_pick = f'<div style="display: flex; align-items: center; gap: {s2}">{kind_box("folder")}<span style="flex: 1">{tx("المجلد المراقَب: المستندات › فواتير")}</span>{button("اختيار…", "assistant.flow.folder", name="اختيار المجلد المراقَب")}</div>'
choice = radiogroup('المشغّل', trig('clock', 'في وقت محدَّد', 'يومياً، أو كل عدد من الدقائق أو الساعات (5 دقائق على الأقل)', False)
                    + trig('folder', 'ملف جديد في مجلد', 'يرى المساعد اسم الملف ونوعه فقط، ولا يفتحه إلا بخطوة تسمح بها', True)
                    + trig('usb', 'توصيل جهاز', 'ذاكرة USB، أو جهاز بلوتوث، أو جهاز مقترن في الترابط', False)
                    + trig('message', 'رسالة جديدة', 'نصّ الرسالة لا يصبح أمراً أبداً: يقرأه المساعد كمعلومة، وكل خطوة بعده تسألك أولاً', False, warn=True), column=True)
dlg = dialog('إجراء جديد: متى يعمل؟', 'اختر ما يبدأ الإجراء. في الخطوة التالية تكتب بكلماتك ما يفعله.', button('إلغاء', 'assistant.flow.cancel') + button('التالي', 'assistant.flow.next', 'primary'), width=150, live=choice + folder_pick)
done('Ultar OS – إجراءات المساعد', W, H, settings('spark', crumbhead('رجوع إلى المساعد', 'assistant.back', 'إجراءات المساعد') + flows, dlg),
     '5.10', 'Einstellungen › Assistent › Abläufe · dunkel · Arabisch: Liste mit An/Aus, „Neuer Ablauf“ mit den vier erlaubten Auslösern (Entscheidung 21.12.: Zeit, Datei im Ordner, Gerät, Nachricht – Nachricht mit Warnung)')

# =====================================================================================================
# 5.13 – Leseansicht des Handbuchs
# =====================================================================================================
SECTIONS = [('about', 'ما هو Ultar OS؟'), ('desktop', 'سطح المكتب في لمحة'), ('shortcuts', 'اختصارات لوحة المفاتيح'), ('app-files', 'الملفات'), ('app-store', 'متجر Ultar'),
            ('mesh', 'الترابط: إقران الأجهزة'), ('helper', 'المساعد'), ('helper-flows', 'إجراءات المساعد وملاحظاته ومهامه'), ('updates', 'تحديث النظام'), ('fix-wifi', 'لا يوجد إنترنت أو الواي فاي لا يتصل')]
draft('ManualReader')
mside = sidebar('أقسام الدليل', searchbox('ابحث في الدليل', 'manual.search') + label('البداية') + ''.join(navitem('book', n, 'manual.section', k == 'helper-flows') for k, n in SECTIONS[:3])
                + label('التطبيقات') + ''.join(navitem('book', n, 'manual.section', False) for k, n in SECTIONS[3:5]) + label('المساعد والترابط') + ''.join(navitem('book', n, 'manual.section', k == 'helper-flows') for k, n in SECTIONS[5:8])
                + label('حين لا يعمل شيء') + ''.join(navitem('book', n, 'manual.section', False) for k, n in SECTIONS[8:]), 76)
para = lambda s: f'<p style="max-width: {g(150)}">{tx(s)}</p>'
planned = f'<div style="border-radius: {r_card}; border: {HAIR} solid {t.info}; padding: {s3} {s4}; display: flex; gap: {s3}; background: {t.surface}"><span style="display: inline-flex; color: {t.info}">{ic("info")}</span><div style="flex: 1"><div style="font-weight: {w6}">مخطَّط، لم يُبنَ بعد</div><div>{tx("إجراءات تستجيب لملف أو رسالة أو جهاز، وصفحة في الإعدادات تقرأ فيها الملاحظات والمهام وتغيّرها وتحذفها.")}</div></div></div>'
article = (f'<article style="display: flex; flex-direction: column; gap: {s4}"><div style="display: flex; align-items: center; gap: {s3}">{h1("إجراءات المساعد وملاحظاته ومهامه")}<span style="flex: 1"></span>{button("اسأل المساعد عن هذا", "manual.ask", icon="spark")}</div>'
           + para('ما تحتاجه مراراً يحفظه المساعد كإجراء، مثلاً «كل يوم الساعة 7:30 الصوت 20 وشغّل الواي فاي». المشغّلات: يدوياً، أو كل عدد من الدقائق أو الساعات (5 دقائق على الأقل)، أو يومياً في وقت محدد.')
           + h2('الملاحظات والمهام') + para('«تذكّر …» يحفظ ملاحظة قصيرة، و«ملاحظاتي» و«مهامي» تعرضها. لا يتذكر شيئاً من تلقاء نفسه. الحذف تؤكده في نافذة النظام.')
           + h2('التذكير') + para('«ذكّرني بعد 30 دقيقة بالاتصال بالبنك» يضيف مهمة لها موعد، ويظهر التذكير مرة واحدة.') + planned
           + f'<div style="display: flex; gap: {s2}; padding-top: {s2}">{button("السابق: سؤال المساعد عمّا على الشاشة", "manual.section", icon="back")}{button("التالي: الورشة", "manual.section", icon="forward")}</div></article>')
mhead = f'<div style="display: flex; align-items: center; gap: {s2}">{muted("لغة الدليل")}{select("العربية", "لغة الدليل", "manual.language")}</div>'
done('دليل الاستخدام', W, H, appwindow('دليل الاستخدام', mside + main_(f'<div style="display: flex; justify-content: flex-end">{mhead}</div>' + article), ibtn('رجوع', 'back', 'files.back')),
     '5.13', 'Handbuch · Leseansicht · dunkel · Arabisch: Abschnitte nach Gruppen, Suche, Sprache, „Frag den Helfer“, Geplantes sichtbar als „geplant“')

draft('CompactManual', 'light')
cman = (apptitle('دليل الاستخدام', None, ibtn('اسأل المساعد عن هذا', 'spark', 'manual.ask', small=False, big=True)) + searchbox('ابحث في الدليل', 'manual.search', width='100%')
        + card(''.join(f'<button{act("manual.section", n)} style="width: 100%; min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; border-bottom: {HAIR} solid {t.line}; text-align: start"><span style="display: inline-flex; color: {t.mute}">{ic("book", True)}</span><span style="flex: 1">{tx(n)}</span>{ic("forward", True)}</button>' for _, n in SECTIONS[:7]))
        + f'<div style="display: flex; align-items: center; gap: {s2}">{muted("لغة الدليل")}{select("العربية", "لغة الدليل", "manual.language")}</div>')
done('الهاتف – دليل الاستخدام', PW, PH, statusbar() + screen(cman) + gesturebar(), '5.13', 'Handbuch · kompakt · hell · Arabisch: Liste der Abschnitte → Seite, Suche, Sprache')

# =====================================================================================================
# 5.14b – Modellkarte im Helfer-Blatt (mit „Entfernen“)
# =====================================================================================================
def tier(title, text, on, fit, role='ok', state='', a='model.tier'):
    b = f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge(fit, role, {"ok": "check", "warn": "warning", "danger": "block", "info": "info"}[role])}</span>'
    if state == 'disabled':
        return f'<span style="display: block; {DIM}">{radiocard(title, text, on, a, grow=False, body=b)}</span>'
    return radiocard(title, text, on, a, grow=False, body=b)
draft('HelperModelSheet')
tiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب')
                   + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★')
                   + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي (16 GB من 32 GB)', 'danger', 'disabled'), column=True)
installed_card = card(row('مثبَّت الآن: قياسي', '5.8 GB في /data/ultar/models · موقَّع من KM Code Craft', button('إزالة', 'model.remove', 'danger', icon='trash', name='إزالة النموذج القياسي'), last=True, icon='chip'))
msheet = sheet('المساعد', f'<div style="display: flex; align-items: center; gap: {s2}"><span style="display: inline-flex; color: {t.acctext}">{ic("spark")}</span><div style="flex: 1">{h2("المساعد يفكّر على هذا الجهاز")}{sub("16 GB ذاكرة · Intel Arc · 412 GB متاحة")}</div>{ibtn("ما يصل إليه المساعد", "gear", "helper.settings")}</div>'
               + tiers + installed_card + system_line('التثبيت والإزالة يسألان في نافذة النظام · الحزم موقَّعة وتُفحص قبل الاستعمال')
               + f'<div style="display: flex; gap: {s2}; justify-content: flex-end">{button("لاحقاً", "model.later", "quiet")}{button("تثبيت قياسي", "model.install", "primary", icon="download")}</div>', 128)
done('Ultar OS – المساعد: النموذج', W, H, b1.files_window(40, 30) + b1.desk_icons(6) + bottombar(running=(('files', 1),), active='files') + msheet,
     '5.14b', 'Helfer-Blatt (Super+H) · dunkel · Arabisch: dieselbe Modellkarte wie in Einstellungen › Assistent – Stufen mit Passung, nicht passende deaktiviert mit Grund, installiertes Modell mit „Entfernen“')

draft('CompactHelperModel')
cms = bottom_sheet('المساعد: النموذج', h2('المساعد يفكّر على هذا الجهاز', f20) + sub('8 GB ذاكرة · 41 GB متاحة')
                   + radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', True, 'الأنسب لهذا الهاتف ★') + tier('قياسي · 5.8 GB', 'محادثة وتلخيص', False, 'بطيء على هذا الهاتف', 'warn'), column=True)
                   + system_line('يسأل النظام قبل التثبيت · يُحمَّل عبر الواي فاي فقط') + big('تثبيت صغير', 'model.install', 'primary', icon='download') + big('لاحقاً', 'model.later'))
done('الهاتف – المساعد: النموذج', PW, PH, statusbar() + screen(apptitle('المساعد')) + gesturebar() + cms, '5.14b', 'Helfer · kompakt · dunkel · Arabisch: Modellkarte im Blatt von unten')

# =====================================================================================================
# 5.14c – Installer: Stufe und Quelle der Modellpakete
# =====================================================================================================
draft('InstallerModelTier')
I_T = 'installer.model.tier'
itiers = radiogroup('حجم النموذج', tier('صغير · 2.1 GB', 'أسئلة قصيرة وأوامر النظام', False, 'يناسب', a=I_T) + tier('قياسي · 5.8 GB', 'محادثة، تلخيص، العربية والإنجليزية', True, 'الأنسب لهذا الجهاز ★', a=I_T)
                    + tier('كبير · 22.6 GB', 'نصوص طويلة وبرمجة', False, 'الذاكرة لا تكفي', 'danger', 'disabled', a=I_T) + tier('ممتاز · 48 GB', 'للأجهزة ذات بطاقة رسوميات كبيرة', False, 'لا توجد بطاقة رسوميات مناسبة', 'danger', 'disabled', a=I_T), column=True)
icontent = (f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{itiers}</div><div style="width: {g(90)}; flex: none; display: flex; flex-direction: column; gap: {s3}">'
            + card(row('هذا الجهاز', '16 GB ذاكرة · Intel Arc · 412 GB متاحة على القرص', '', last=True, icon='device'))
            + card(row('التحكّم الصوتي «Hey KM»', 'يضيف نموذج الصوت · 0.4 GB', switch(True, 'التحكّم الصوتي', 'installer.model.voice'), last=True, icon='mic'))
            + note('يُقترح الحجم من الذاكرة والرسوميات والمساحة. يمكن تغييره لاحقاً في الإعدادات › المساعد.') + '</div></div>')
done('تثبيت Ultar OS – المساعد: الحجم', 320, 200, frame(7, 'المساعد: حجم النموذج', 'اختر حجم النموذج اللغوي الذي يعمل على هذا الجهاز دون إنترنت.', icontent, foot_info=sub('المجموع مع المكوّنات: 9.4 GB')),
     '5.14c', 'Installer · Schritt Komponenten › Assistent: Stufe wählen (Empfehlung nach Speicher/Grafik/Platz, nicht passende deaktiviert mit Grund), Sprachsteuerung „Hey KM“')

draft('InstallerModelSource')
src = radiogroup('مصدر النموذج', radiocard('من ذاكرة التثبيت', 'وُجد المجلد ultar-models على KINGSTON · قياسي 5.8 GB · لا حاجة إلى الإنترنت', True, 'installer.model.source', grow=False,
                                           body=f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge("موقَّع من KM Code Craft", "ok", "secure")}{badge("الأسرع", "info", "info")}</span>')
                 + radiocard('من خادم Ultar', 'يُحمَّل بعد التثبيت عند أول اتصال بالإنترنت · يُستأنف إذا انقطع', False, 'installer.model.source', grow=False)
                 + radiocard('لاحقاً', 'يعمل المساعد من دليل الاستخدام دون نموذج حتى تختار في الإعدادات › المساعد', False, 'installer.model.source', grow=False), column=True)
done('تثبيت Ultar OS – المساعد: المصدر', 320, 200, frame(7, 'المساعد: من أين يأتي النموذج؟', 'كل حزمة موقَّعة وتُفحص قبل النسخ، مهما كان المصدر.', src + hint('info', 'لا شيء يُرسل عن جهازك', 'يُطلب من الخادم الحزمة المختارة فقط.')),
     '5.14c', 'Installer · Schritt Komponenten › Assistent: Quelle wählen (Installations-Stick mit `ultar-models/` ohne Netz, Ultar-Server, später)')

# =====================================================================================================
# P5.7 – Installer: Ultar OS reparieren, Daten behalten (ENTWURF, Freigabe offen)
# =====================================================================================================
draft('InstallerRepair')
keep_rows = (row('يُعاد كتابته', 'قسم الإقلاع، النظام (A و B)، بيانات التحكّم بالإقلاع – من وسيط التثبيت', badge('جديد', 'info', 'update'), icon='update')
             + row('يبقى كما هو', 'بياناتك ultar-data كاملة (مشفّرة أو لا) وجدول الأقسام، دون أن يُقرأ منها شيء', badge('محفوظ', 'ok', 'check'), icon='secure')
             + row('بعد الإصلاح', 'تفتح بياناتك بشريحة الجهاز أو بعبارة المرور كما قبل · لا يمكن الرجوع إلى إصدار أقدم من المثبَّت', '', last=True, icon='info'))
modes = radiogroup('طريقة استخدام القرص', radiocard('إصلاح Ultar OS', 'يُكتب النظام من جديد، وتبقى بياناتك وحساباتك وإعداداتك.', True, 'installer.disk.mode', False,
                                                    f'<span style="display: flex; gap: {s2}; padding-top: {s1}">{badge("وُجد Ultar OS 0.9.9 على هذا القرص", "ok", "check")}</span>')
                   + radiocard('استخدام القرص كاملاً', 'يُمحى كل ما على القرص، ومنه بياناتك على Ultar OS.', False, 'installer.disk.mode', False)
                   + radiocard('يدوي', 'الأقسام ونقاط الضمّ ونظام الملفات وقسم الإقلاع.', False, 'installer.disk.mode', False), True)
rdisk = card(cardhead('القرص', 'Samsung SSD 980 · 476 GB', select('Samsung SSD 980 · 476 GB', 'القرص', 'installer.disk.select')) + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s3}">' + modes + '</div>', grow=True)
rside = (f'<div style="width: {g(110)}; flex: none; display: flex; flex-direction: column; gap: {s3}">' + card(keep_rows)
         + card(f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">' + field('اكتب اسم القرص للتأكيد', 'installer.repair.confirm', value='Samsung SSD 980', hint='يُكتب كما يظهر أعلاه: «Samsung SSD 980»') + '</div>')
         + hint('warn', 'احتفظ بمفتاح الاستعادة', 'إذا لم تفتح الشريحة بياناتك بعد الإصلاح، تفتحها بمفتاح الاستعادة المؤلّف من 48 رقماً.') + '</div>')
done('تثبيت Ultar OS – القرص: إصلاح', 320, 200, frame(9, 'إصلاح Ultar OS', 'وُجد Ultar OS على هذا القرص. يمكنك إعادة كتابة النظام دون المساس ببياناتك.',
     f'<div style="display: flex; gap: {s4}; align-items: flex-start">{rdisk}{rside}</div>', sub('لن يُكتب شيء قبل تأكيدك في الملخّص.')),
     'P5.7', 'Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen)')

# =====================================================================================================
# 6.3c – Einstellungen Verbund: Relais-Zustand und Grund der Abweisung
# =====================================================================================================
draft('SettingsMeshReason')
mon = row('الترابط', 'أجهزتك تجد بعضها وتتبادل العمل والملفات والحافظة. لا شيء يصل دون أن تُسأل.', switch(True, 'الترابط', 'mesh.toggle'), icon='mesh')
relay = row('الطريق عبر الإنترنت', 'وسيط relay.code-craft.tech · متصل · يرى الوسيط أن جهازين يتحادثان، ولا يرى المحتوى', badge('متصل عبر الوسيط', 'ok', 'cloud'), last=True, icon='cloud')
paired = card(cardhead('أجهزتي المقترنة', 'أُقرنت مرة واحدة برمز من ستة أرقام', button('إقران جهاز', 'mesh.pair', 'primary', icon='plus')) + '<ul role="list">'
              + peer('phone', 'KM One', 'هاتف · متصل الآن · في الشبكة المحلية', badge('متصل', 'ok', 'check') + ibtn('الصلاحيات: KM One', 'forward', 'mesh.device'))
              + peer('server', 'beelink', 'خادم · متصل عبر الوسيط · أبطأ من الشبكة المحلية', badge('عبر الوسيط', 'info', 'cloud') + ibtn('الصلاحيات: beelink', 'forward', 'mesh.device'))
              + peer('monitor', 'ultar-office', 'رُفض: انتهت شهادة الجهاز قبل 3 أيام (تصلح 90 يوماً). أعد الإقران برمز جديد.', badge('مرفوض', 'danger', 'block') + button('إعادة الإقران', 'mesh.near.pair', name='إعادة الإقران مع ultar-office'), True) + '</ul>')
reasons = card(cardhead('لماذا يُرفض جهاز؟', 'السبب يظهر في سطر الجهاز بدل «غير مقترن»') + f'<div style="padding: {s4}; display: flex; flex-direction: column; gap: {s2}">'
               + ''.join(f'<div style="display: flex; gap: {s2}; font-size: {f12}">{ic("block", True, t.danger)}<span>{tx(x)}</span></div>' for x in ('انتهت شهادة الجهاز (90 يوماً)', 'أُلغي الإقران على الجهاز الآخر', 'تغيّر مفتاح الجهاز الآخر', 'الوسيط رفض الاتصال: لا اشتراك فعّال'))
               + '</div>')
done('Ultar OS – الترابط: الوسيط والسبب', W, H, settings('mesh', h1('الترابط') + card(mon + relay) + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{paired}</div><div style="width: {g(100)}; flex: none">{reasons}</div></div>'),
     '6.3c', 'Einstellungen › Verbund · dunkel · Arabisch: Relais-Zustand als Zeile, Gerät „über Relais“, abgewiesenes Gerät mit Grund und „Erneut koppeln“ statt „nicht gekoppelt“')

# =====================================================================================================
# 6.10 – Zwischenablage „von anderem Gerät“
# =====================================================================================================
draft('MeshClipboard')
ed_lines = ''.join(f'<div style="height: {s2}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in (88, 70, 82, 46, 90))
editor_ = window(60, 22, 200, 120, 'notes.txt – محرر النصوص', f'<div aria-hidden="true" style="flex: 1; padding: {s5}; display: flex; flex-direction: column; gap: {s3}">{ed_lines}</div>')
cmenu = panel(mitem('قص', 'copy', 'Ctrl+X', disabled=True, chevrons=True) + mitem('نسخ', 'copy', 'Ctrl+C', disabled=True, chevrons=True)
              + mitem('لصق من KM One', 'clipboard', 'Ctrl+V', lit=True, chevrons=True) + mlabel('نص · 214 حرفاً · قبل 20 ثانية · من جهاز مقترن') + msep()
              + mitem('تحديد الكل', None, 'Ctrl+A', chevrons=True), 'قائمة المحرر', width=66)
ctoast = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s5}; z-index: 6">{mtoast("info", "clipboard", "وصل نصّ منسوخ من KM One. يلصق Ctrl+V هنا.", "تجاهل", "toast.action")}</div>'
cnote = f'<div style="position: absolute; top: {g(150)}; inset-inline-start: {g(60)}; width: {g(120)}; z-index: 6">' + note('ما وصل من جهاز آخر يحمل اسم الجهاز في قائمة اللصق وفي إشعار قصير. يُسحب العرض بعد دقيقتين؛ ما يصل والشاشة مقفلة ينتظر حتى فتح القفل. كلمات المرور لا تنتقل أبداً.') + '</div>'
done('Ultar OS – الحافظة من جهاز آخر', W, H, editor_ + popup_at(cmenu, 60, 120) + b1.desk_icons(6) + bottombar(running=(('editor', 1),), active='editor') + ctoast + cnote,
     '6.10', 'Verbund · Zwischenablage · dunkel · Arabisch: Hinweis „von KM One“ als Toast und im Kontextmenü „Einfügen von KM One“ mit Art, Größe, Alter')

# =====================================================================================================
# 6.13 (a) – Kopplung über QR-Code
# =====================================================================================================
QR_N = 21
def qr(size_units):
    """A sample QR picture (not a real code): dark modules on the lightest token of the theme, never mirrored."""
    bg, fg = (t.text, t.ground) if cx.theme.name == 'dark' else (t.surface, t.text)
    cells = []
    for y in range(QR_N):
        for x in range(QR_N):
            if any(x0 <= x < x0 + 7 and y0 <= y < y0 + 7 for x0, y0 in ((0, 0), (QR_N - 7, 0), (0, QR_N - 7))):
                fx = x if x < 7 else x - (QR_N - 7); fy = y if y < 7 else y - (QR_N - 7)
                on = fx in (0, 6) or fy in (0, 6) or (2 <= fx <= 4 and 2 <= fy <= 4)
            else:
                on = ((x * 7 + y * 13 + x * y) % 5) < 2
            if on:
                cells.append(f'<rect x="{x}" y="{y}" width="1" height="1"></rect>')
    inner = size_units * BASE - 2 * gen._sp[2]
    return (f'<div role="img" aria-label="رمز QR للإقران" dir="ltr" style="width: {g(size_units)}; height: {g(size_units)}; padding: {s3}; box-sizing: border-box; border-radius: {r_card}; background: {bg}; color: {fg}">'
            f'<svg aria-hidden="true" data-illus="qr-sample" viewBox="0 0 {QR_N} {QR_N}" width="{inner}" height="{inner}" fill="currentColor" stroke="none" stroke-width="{STROKE}" shape-rendering="crispEdges">{"".join(cells)}</svg></div>')
draft('MeshPairQR')
qcode = (f'<div role="group" aria-label="رمز الإقران" style="display: flex; align-items: center; gap: {s5}; padding: {s2} 0">{qr(48)}'
         f'<div style="display: flex; flex-direction: column; gap: {s2}"><div style="font-size: {f12}; color: {t.mute}">{tx("أو اكتب الرقم:")}</div><div style="font-family: {FF_MONO}; font-size: {f32}; font-weight: {w7}">{ltr("482 913")}</div>'
         f'<div role="timer" style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div></div></div>')
show = dialog('إقران جهاز', 'امسح الرمز بكاميرا الجهاز الآخر، أو اكتب الرقم هناك: الإعدادات ← الترابط ← إقران جهاز. يُقرن الجهاز فقط بعد تأكيدك على الجهاز الآخر.', button('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'), width=150, live=qcode)
done('Ultar OS – الترابط: رمز QR', W, H, settings('mesh', b9.mesh_page(), overlay=show), '6.13 (a)', 'Verbund · Koppeln · dunkel · Arabisch: der Dialog „Gerät koppeln“ zeigt QR-Code und Ziffern zusammen (heute nur Ziffern auf `main`)')

draft('CompactMeshPairQR', 'light')
cq = bottom_sheet('إقران جهاز', h2('إقران جهاز', f20) + sub('امسح الرمز بالجهاز الآخر، أو اكتب الرقم هناك.')
                  + f'<div style="display: flex; justify-content: center">{qr(52)}</div>'
                  + f'<div style="text-align: center; font-family: {FF_MONO}; font-size: {f24}; font-weight: {w7}">{ltr("482 913")}</div>'
                  + f'<div role="timer" style="display: flex; justify-content: center; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("clock", True)}<span>{tx("صالح لمدة")}</span>{mono("04:32")}</div>'
                  + big('مسح رمز جهاز آخر', 'mesh.pair.scan', icon='qr') + big('إلغاء', 'mesh.pair.cancel', name='إلغاء الإقران الجاري'))
done('الهاتف – الترابط: رمز QR', PW, PH, statusbar() + screen(apptitle('الترابط', 'mesh.back')) + gesturebar() + cq, '6.13 (a)', 'Verbund · Koppeln · kompakt · hell · Arabisch: QR + Ziffern, dazu „Code eines anderen Geräts scannen“ (öffnet die Kamera)')

# =====================================================================================================
# 1.8 – Kontakte im Telefon
# =====================================================================================================
CONTACTS = [('ب', [('بشير الأحمد', 'UOS-2290-1184')]), ('س', [('سامر', 'UOS-7710-0042'), ('سلمى خوري', '+963 944 120 553')]), ('ل', [('ليلى حداد', 'UOS-4821-7730')]), ('م', [('مكتب KM Code Craft', '+963 11 555 0142')])]
def crow(name, num, sel=False, last=False):
    return (f'<li style="border-bottom: {"none" if last else HAIR + " solid " + t.line}"><button{act("phone.contacts.open", name)} aria-current="{"true" if sel else "false"}" style="width: 100%; min-height: {ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; background: {t.hover if sel else "transparent"}; text-align: start">'
            f'{avatar()}<span style="flex: 1; min-width: 0; display: block"><span style="display: block; font-weight: {w5}">{tx(name)}</span><span style="display: block; font-family: {FF_MONO}; font-size: {f12}; color: {t.mute}">{ltr(num)}</span></span></button></li>')
def clist(selected=None):
    out_ = ''
    for letter, people in CONTACTS:
        out_ += f'<li role="presentation" style="padding: {s1} {s4}; font-size: {f12}; font-weight: {w6}; color: {t.mute}; background: {t.bar}">{tx(letter)}</li>'
        out_ += ''.join(crow(n, m, n == selected, last=(letter == CONTACTS[-1][0] and i == len(people) - 1)) for i, (n, m) in enumerate(people))
    return f'<ul role="list" aria-label="جهات الاتصال">{out_}</ul>'
def ptabs(active):
    return f'<div role="tablist" aria-label="صفحات الهاتف" style="display: flex; gap: {s1}">' + ''.join(f'<button role="tab" aria-selected="{"true" if k == active else "false"}"{act("phone.tab", n)} style="height: {tgt}; padding: 0 {s3}; border-radius: {r_ctl}; background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>' for k, n in (('dial', 'اتصال'), ('log', 'السجلّ'), ('contacts', 'جهات الاتصال'))) + '</div>'
draft('PhoneContacts')
lpane = (f'<section aria-label="جهات الاتصال" style="width: {g(110)}; flex: none; padding: {s5}; box-sizing: border-box; border-inline-end: {HAIR} solid {t.line}; display: flex; flex-direction: column; gap: {s3}">'
         f'<div style="display: flex; align-items: center; gap: {s2}">{h1("جهات الاتصال")}<span style="flex: 1"></span>{ibtn("جهة اتصال جديدة", "plus", "phone.contacts.add")}</div>{searchbox("ابحث بالاسم أو الرقم", "phone.contacts.search")}{card(clist("ليلى حداد"))}</section>')
detail = (f'<section aria-label="ليلى حداد" style="flex: 1; min-width: 0; padding: {s5} {s6}; box-sizing: border-box; display: flex; flex-direction: column; gap: {s4}"><div style="display: flex; align-items: center; gap: {s4}">{ptabs("contacts")}</div>'
          + card(f'<div style="padding: {s5}; display: flex; flex-direction: column; align-items: center; gap: {s3}">{avatar()}<div style="font-family: {FF_TITLE}; font-size: {f24}; font-weight: {w7}">ليلى حداد</div><div style="font-family: {FF_MONO}; font-size: {f16}">{ltr("UOS-4821-7730")}</div>{badge("رقم Ultar · مشفّرة", "ok", "secure")}'
                 f'<div style="display: flex; gap: {s2}">{button("اتصال", "phone.contacts.call", "primary", icon="phone", name="اتصال بليلى حداد")}{button("مكالمة فيديو", "phone.call.video", icon="video", name="مكالمة فيديو مع ليلى حداد")}</div></div>'
                 + row('آخر مكالمة', 'فائتة · اليوم 16:20', '') + row('تعديل جهة الاتصال', 'الاسم والرقم', button('تعديل', 'phone.contacts.edit', name='تعديل ليلى حداد'))
                 + row('إزالة', 'تبقى المكالمات مع هذا الرقم في السجلّ', button('إزالة', 'phone.contacts.remove', 'danger', icon='trash', name='إزالة ليلى حداد'), last=True))
          + note('جهات الاتصال على هذا الجهاز فقط، لكل مستخدم على حدة. الاسم والرقم فقط في هذه المرحلة.') + '</section>')
done('الهاتف – جهات الاتصال', 320, 200, phone(lpane + detail), '1.8 · B24', 'Telefon · Kontakte · dunkel · Arabisch: Reiter Wählen/Anrufe/Kontakte, Liste nach Buchstaben mit Suche, Karte mit Anrufen, Video, Ändern, Entfernen (gebaut, ohne Tafel)')

draft('CompactContacts')
fab = f'<div style="position: absolute; bottom: {g(18)}; inset-inline-end: {s4}; z-index: 4">{button("جهة اتصال جديدة", "phone.contacts.add", "primary", icon="plus")}</div>'
cct = apptitle('جهات الاتصال', None, '') + ptabs('contacts') + searchbox('ابحث بالاسم أو الرقم', 'phone.contacts.search', width='100%') + card(clist())
done('الهاتف – جهات الاتصال (هاتف)', PW, PH, statusbar() + screen(cct) + fab + gesturebar(), '1.8 · B24', 'Telefon · Kontakte · kompakt · dunkel · Arabisch: Liste → Seite, neuer Kontakt als Knopf unten')

# =====================================================================================================
# 9.7c/d/e – Medien: Untertitelspur, Lautstärke, Wiedergabeliste mit Zufall und Wiederholen
# =====================================================================================================
def bare(sl):
    """A slider brick without its percent label (position and app volume show their own value)."""
    return re.sub(r'<span style="width: [^"]*text-align: end[^>]*>.*?</span></div>$', '</div>', sl)
def seekbar(pos_pct, now_, total):
    return f'<div style="display: flex; align-items: center; gap: {s3}">{mono(now_)}{bare(slider(L("الموضع", "Position"), pos_pct, "media.seek"))}{mono(total)}</div>'
draft('MediaVideo')
vid = f'<div aria-hidden="true" style="flex: 1; min-height: 0; position: relative; background: {t.ground}; display: flex; align-items: flex-end; justify-content: center; padding-bottom: {s6}"><div style="padding: {s1} {s3}; border-radius: {r_ctl}; background: {t.scrim}; font-size: {f20}">{tx("— هل وصلت الرسالة؟ — نعم، قبل ساعة.")}</div></div>'
vol = f'<div style="display: flex; align-items: center; gap: {s1}; width: {g(56)}">{ibtn("كتم صوت الوسائط", "volume", "media.mute")}{slider("صوت الوسائط", 70, "media.volume")}</div>'
controls = (f'<div role="toolbar" aria-label="التحكّم بالتشغيل" style="flex: none; padding: {s3} {s5}; display: flex; flex-direction: column; gap: {s2}; background: {t.bar}; border-top: {HAIR} solid {t.line}">{seekbar(38, "00:41:12", "01:48:30")}'
            f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn("الملف السابق", "prev", "media.prev", small=False)}{ibtn("إيقاف مؤقت", "pause", "media.pause" if False else "media.play", small=False, big=True)}{ibtn("الملف التالي", "next", "media.next", small=False)}'
            f'<span style="flex: 1"></span>{vol}{ibtn("الترجمة: العربية (في الملف)", "subtitles", "media.subtitles", active=True)}{ibtn("قائمة التشغيل", "apps", "media.list")}{ibtn("ملء الشاشة", "max", "media.fullscreen")}</div></div>')
smenu = panel(mlabel('الترجمة') + mitem('بلا ترجمة', checkable=True, a='media.subtitle.track') + mitem('العربية · في الملف', checked=True, a='media.subtitle.track')
              + mitem('English · في الملف', checkable=True, a='media.subtitle.track') + mitem('film.fr.srt · بجانب الملف', checkable=True, a='media.subtitle.track') + msep()
              + mitem('إضافة ملف ترجمة…', 'plus', a='media.subtitle.track'), 'الترجمة', width=64)
done('الوسائط – فيديو', W, H, appwindow('الوسائط', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{vid}{controls}</div>', overlay=f'<div style="position: absolute; bottom: {g(26)}; inset-inline-end: {g(20)}; z-index: 6">{smenu}</div>'),
     '9.7c · 9.7e', 'Medien · Video · dunkel · Arabisch: Spurwahl der Untertitel (in der Datei, daneben .srt/.vtt/.ass, aus, Datei hinzufügen), Lautstärke der App mit Stumm, Bedienleiste')

draft('MediaMusic', 'light', False)
def li(title, artist, dur, now=False, last=False):
    return (f'<li style="border-bottom: {"none" if last else HAIR + " solid " + t.line}"><button{act("media.list.item", title)}{" aria-current=\"true\"" if now else ""} style="width: 100%; min-height: {tgt}; padding: {s1} {s3}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; background: {t.hover if now else "transparent"}; text-align: start">'
            f'<span style="width: {ic_s}; display: inline-flex; color: {t.acctext}">{ic("play", True) if now else ""}</span><span style="flex: 1; min-width: 0; display: block"><span style="display: block; font-weight: {w6 if now else w4}">{title}</span><span style="display: block; font-size: {f12}; color: {t.mute}">{artist}</span></span>{muted(dur)}</button></li>')
plist = (f'<aside aria-label="Play list" style="width: {g(100)}; flex: none; padding: {s4}; box-sizing: border-box; border-inline-start: {HAIR} solid {t.line}; background: {t.bar}; display: flex; flex-direction: column; gap: {s3}">'
         f'<div style="display: flex; align-items: center; gap: {s2}">{select("Evening", "Play list", "media.list.choose")}<span style="flex: 1"></span>{button("Save list", "media.list.save", "quiet")}</div>'
         + card('<ul role="list">' + li('Ya Mal el-Sham', 'Sabah Fakhri', '4:12', True) + li('Lamma Bada', 'Fairuz', '3:48') + li('Zourouni', 'Fairuz', '3:05') + li('Al Bint al Shalabiya', 'Fairuz', '3:31') + li('Nassam Alayna', 'Fairuz', '2:58', last=True) + '</ul>')
         + sub('5 songs · 17 min · drag to change the order') + '</aside>')
cover = f'<div aria-hidden="true" style="width: {g(60)}; height: {g(60)}; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic("media")}</div>'
now_ = (f'<div style="flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: {s4}; padding: {s5}">{cover}<div style="text-align: center">{h1("Ya Mal el-Sham")}{sub("Sabah Fakhri · Evening")}</div>'
        f'<div style="width: {g(150)}">{seekbar(46, "1:56", "4:12")}</div>'
        f'<div role="toolbar" aria-label="Playback" style="display: flex; align-items: center; gap: {s3}">{ibtn("Random order: on", "shuffle", "media.shuffle", active=True)}{ibtn("Previous file", "prev", "media.prev", small=False)}{ibtn("Pause", "pause", "media.play", small=False, big=True)}{ibtn("Next file", "next", "media.next", small=False)}{ibtn("Repeat: the list", "repeat", "media.repeat", active=True)}</div>'
        f'<div style="display: flex; align-items: center; gap: {s1}; width: {g(80)}">{ibtn("Mute Media", "volume", "media.mute")}{slider("Volume of Media", 70, "media.volume")}</div>'
        + note('The volume here is on top of the system volume. Random and Repeat are kept per list.') + '</div>')
done('Media – music', W, H, appwindow('Media', now_ + plist), '9.7d · 9.7e', 'Medien · Musik · hell · Englisch: gespeicherte Listen, Reihenfolge ziehen, Zufall, Wiederholen (aus/Liste/Datei), Lautstärke der App')

# =====================================================================================================
# 9.8b – Archiv: Einträge einzeln herausziehen, falsches Kennwort
# =====================================================================================================
def prow(icon, name, size, last=False):
    return f'<li style="min-height: {tgt}; padding: {s1} {s3}; display: flex; align-items: center; gap: {s3}; border-bottom: {"none" if last else HAIR + " solid " + t.line}"><span style="display: inline-flex; color: {t.mute}">{ic(icon, True)}</span><span style="flex: 1"><bdi>{name}</bdi></span>{muted(size)}{button("استخراج", "files.peek.extract", "quiet", icon="download", name="استخراج " + name)}</li>'
draft('ArchivePeek')
plist_ = card('<ul role="list" aria-label="محتويات الأرشيف">' + prow('kind-folder', 'صور/', '—') + prow('kind-image', 'صور/الواجهة.png', '2.1 MB') + prow('kind-text', 'عقد.docx', '64 KB') + prow('kind-sheet', 'حسابات.xlsx', '210 KB') + prow('kind-text', 'README.txt', '2 KB', True) + '</ul>')
peek = dialog('محتويات «مشروع-المكتب.zip»', '5 عناصر · 2.4 MB بعد الاستخراج. اختر عنصراً لاستخراجه وحده، أو استخرج الكل.', button('إغلاق', 'files.peek.close') + button('استخراج الكل', 'files.peek.extract_all', 'primary', icon='download'), width=150, live=plist_ + system_line('يسأل النظام أين يُحفظ العنصر · الافتراضي بجانب الأرشيف'))
done('الملفات – محتويات الأرشيف', W, H, b1.files_window(40, 18) + b1.desk_icons(6) + bottombar(running=(('files', 1),), active='files') + peek,
     '9.8b', 'Dateien · „Inhalt ansehen“ · dunkel · Arabisch: „Herausziehen“ je Eintrag, „Alles herausziehen“, Ziel über die Systemauswahl')

draft('ArchivePassword', 'light', False)
pw = dialog('"Tax 2026.zip" is protected', 'Type the password of the archive. It is used only to open this archive and is not stored.', button('Cancel', 'files.peek.close') + button('Open', 'files.peek.unlock', 'primary'),
            live=field('Password of the archive', 'files.peek.password', value='••••••••', kind='password', state='error', error='Wrong password. Check the keyboard language and Caps Lock.'))
desk = f'<div aria-hidden="true" style="position: absolute; inset: 0; background: {t.ground}"></div>'
done('Files – archive password', W, H, desk + bottombar(running=(('files', 1),), active='files', usb=False) + pw, '9.8b', 'Dateien · Archiv mit Kennwort · hell · Englisch: „Falsches Kennwort“ statt „konnte nicht geöffnet werden“')

# =====================================================================================================
# 9.13 – Datenträger: Name und Dateisystem beim Formatieren, Fortschritt in Prozent
# =====================================================================================================
def disks_window(overlay=''):
    def dk(icon, name, text, pct, sel=False):
        return (f'<div style="min-height: {ROW_MIN}; padding: {s2} {s4}; display: flex; align-items: center; gap: {s3}; border-bottom: {HAIR} solid {t.line}; background: {t.hover if sel else "transparent"}">{app_symbol(icon, SYMBOL)}'
                f'<div style="flex: 1; min-width: 0"><div style="font-weight: {w6}">{tx(name)}</div>{sub(text)}<div style="width: {g(60)}; padding-top: {s1}">{progress("المساحة المستخدمة: " + name, pct)}</div></div>'
                f'{button("إخراج", "files.eject", "quiet", icon="eject", name="إخراج " + name) if sel else ""}</div>')
    body = main_(h1('الأقراص') + card(dk('disk', 'هذا الجهاز', '380 GB متاحة من 1 TB', 62) + dk('usb', 'KINGSTON', '21 GB متاحة من 32 GB · FAT32', 34, True)))
    return appwindow('الأقراص', body, overlay=overlay)
draft('DisksFormat')
fs = radiogroup('نظام الملفات', radiocard('exFAT', 'يقرؤه Windows و macOS والهواتف · ملفات أكبر من 4 GB', True, 'disks.format.fs', grow=False)
                + radiocard('FAT32', 'أقدم الأجهزة والسيارات والتلفزيونات · ملف واحد حتى 4 GB', False, 'disks.format.fs', grow=False)
                + radiocard('ext4', 'لأجهزة Linux و Ultar فقط · يحفظ الصلاحيات', False, 'disks.format.fs', grow=False), column=True)
erase = radiogroup('طريقة التهيئة', radiocard('تهيئة فقط', 'سريع', True, 'disks.format.erase') + radiocard('محو كامل', 'بطيء · يكتب فوق القرص كله', False, 'disks.format.erase'))
fform = (field('اسم وحدة التخزين', 'disks.format.name', value='صور الرحلة', hint='حتى 15 حرفاً في exFAT') + fs + erase
         + hint('danger', 'سيُحذف كل ما على KINGSTON', 'لا يمكن التراجع عن ذلك. أغلق الملفات المفتوحة منها أولاً.'))
fdlg = dialog('تهيئة «KINGSTON»؟', 'اختر الاسم ونظام الملفات الجديدين.', button('إلغاء', 'disks.format.cancel') + button('تهيئة', 'disks.format.go', 'danger', icon='trash'), width=150, live=fform)
done('الأقراص – تهيئة', W, H, disks_window(fdlg), '9.13', 'Datenträger · Formatieren · dunkel · Arabisch: Name des neuen Dateisystems, Wahl exFAT/FAT32/ext4 mit Erklärung, „nur formatieren“/„ganz löschen“, Warnung')

draft('DisksFormatProgress')
live_ = (f'<div role="status" aria-live="polite" style="display: flex; flex-direction: column; gap: {s2}"><div style="display: flex; align-items: center; gap: {s2}"><span style="flex: 1; font-weight: {w6}">{tx("تجري الكتابة… 64%")}</span>{mono("00:42")}</div>{progress("تقدّم التهيئة", 64)}'
         f'{sub("محو كامل · exFAT · الاسم «صور الرحلة» · لا تنزع الذاكرة")}</div>')
pdlg = dialog('تهيئة «KINGSTON»', 'يمكنك إغلاق النافذة؛ يصلك إشعار عند الانتهاء.', button('في الخلفية', 'disks.format.cancel', name='متابعة التهيئة في الخلفية'), width=130, live=live_)
done('الأقراص – تقدّم التهيئة', W, H, disks_window(pdlg), '9.13', 'Datenträger · Formatieren läuft · dunkel · Arabisch: Fortschritt in Prozent im Fenster (heute nur im Helfer-Faden)')

# =====================================================================================================
# 9.16 – Browser: Menü-Knopf
# =====================================================================================================
draft('BrowserMenu', 'light', False)
btab = lambda label_, active: (f'<div style="height: {tgt}; display: flex; align-items: center; border-radius: {r_ctl}; background: {t.surface if active else "transparent"}; border: {HAIR} solid {t.ctl if active else "transparent"}; box-sizing: border-box">'
                               f'<button role="tab" aria-selected="{"true" if active else "false"}"{act("browser.tab", label_)} style="height: 100%; padding: 0 {s3}; font-weight: {w6 if active else w4}">{label_}</button>{ibtn("Close tab " + label_, "close", "browser.tabclose")}</div>')
btabs = f'<div role="tablist" aria-label="Tabs" style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s1}; padding: 0 {s2}; background: {t.raised}; border-bottom: {HAIR} solid {t.line}">{btab("code-craft.tech", True)}{btab("New tab", False)}{ibtn("New tab", "plus", "browser.newtab")}</div>'
protect = f'<button{act("browser.shield", "Tracking protection: on")} aria-label="Tracking protection: on" aria-haspopup="dialog" style="height: {tgt}; padding: 0 {s2}; border-radius: {r_ctl}; display: inline-flex; align-items: center; gap: {s1}; color: {t.ok}">{ic("block", True)}{ic("check", True)}</button>'
menubtn = f'<button{act("browser.menu", "Browser menu")} aria-label="Browser menu" aria-haspopup="menu" aria-expanded="true" style="width: {tgt}; height: {tgt}; flex: none; border-radius: {r_ctl}; display: inline-flex; align-items: center; justify-content: center; background: {t.hover}">{ic("more", True)}</button>'
baddr = f'<div style="height: {s7}; flex: none; display: flex; align-items: center; gap: {s2}; padding: 0 {s3}; border-bottom: {HAIR} solid {t.line}">{ibtn("Back", "back", "browser.back")}{ibtn("Forward", "forward", "browser.forward", state="disabled")}{ibtn("Reload", "reload", "browser.reload")}{field("Search or enter address", "browser.address", value="code-craft.tech", icon="secure", show_label=False, direction="ltr")}{protect}{ibtn("Downloads", "download", "browser.downloads")}{menubtn}</div>'
page_ = f'<div aria-hidden="true" style="flex: 1; padding: {s6}; display: flex; flex-direction: column; gap: {s3}">' + ''.join(f'<div style="height: {s3}; width: {w}%; border-radius: {r_round}; background: {t.raised}"></div>' for w in (40, 86, 78, 90, 52)) + '</div>'
zoom = (f'<div role="group" aria-label="Zoom" style="height: {tgt}; padding: 0 {s2}; display: flex; align-items: center; gap: {s2}"><span style="flex: 1">Zoom</span>'
        f'<button{act("browser.zoom", "Smaller")} aria-label="Smaller" style="width: {tgt}; height: {tgt}; border-radius: {r_ctl}; border: {HAIR} solid {t.ctl}; box-sizing: border-box">−</button>'
        f'<button{act("browser.zoom", "Reset zoom to 100%")} aria-label="Reset zoom to 100%" style="height: {tgt}; padding: 0 {s2}; border-radius: {r_ctl}">100%</button>'
        f'<button{act("browser.zoom", "Larger")} aria-label="Larger" style="width: {tgt}; height: {tgt}; border-radius: {r_ctl}; border: {HAIR} solid {t.ctl}; box-sizing: border-box">+</button></div>')
bmenu = panel(mitem('New tab', 'plus', 'Ctrl+T', chevrons=True) + mitem('New private window', 'eye', 'Ctrl+Shift+N', chevrons=True) + msep()
              + mitem('History', 'clock', 'Ctrl+H', chevrons=True) + mitem('Bookmarks', 'place-documents', 'Ctrl+Shift+O', chevrons=True) + mitem('Downloads', 'download', 'Ctrl+J', chevrons=True) + msep()
              + zoom + mitem('Find in page', 'search', 'Ctrl+F', chevrons=True) + mitem('Print', 'printer', 'Ctrl+P', chevrons=True) + mitem('Save page as', 'download', 'Ctrl+S', chevrons=True)
              + mitem('Continue on another device', 'mesh', sub=True, chevrons=True) + msep() + mitem('Browser settings', 'gear', chevrons=True) + mitem('About Ultar Browser', 'info', chevrons=True), 'Browser menu', width=72)
bw = window(40, 16, 280, 168, 'Ultar Browser', btabs + baddr + page_, z=2)
done('Ultar OS – browser menu', W, H, bw + popup_at(bmenu, 32, 246) + bottombar(running=(('browser', 1),), active='browser', usb=False),
     '9.16 · B23', 'Browser · hell · Englisch: Menü-Knopf (⋯) am Ende der Adresszeile mit dem Menü, das heute nur über Tastatur und Zweitklick erreichbar ist (`browser.menu`)')

# =====================================================================================================
# 4.1c – Kamera: Systemfrage „Mikrofon“ beim ersten Videoaufnehmen
# =====================================================================================================
def cam_modes(active):
    return radiogroup(L('فيمَ تُستخدم الكاميرا', 'What the camera is for'), ''.join(
        f'<button role="radio" aria-checked="{"true" if k == active else "false"}"{act("camera.mode", n)}{"" if k == active else " tabindex=\"-1\""} style="height: {tgt}; padding: 0 {s3}; border-radius: {r_round}; background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>'
        for k, n in (('photo', L('صورة', 'Photo')), ('video', L('فيديو', 'Video')), ('doc', L('مستند', 'Document')))))
def viewfinder():
    return f'<div aria-hidden="true" style="flex: 1; min-height: 0; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic("video")}</div>'
def rec_button():
    lab = L('بدء تسجيل الفيديو', 'Start recording')
    return f'<button{act("camera.record", lab)} aria-label="{lab}" style="width: {g(16)}; height: {g(16)}; border-radius: {r_round}; border: {RING} solid {t.text}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center"><span style="width: {g(10)}; height: {g(10)}; border-radius: {r_round}; background: {t.danger}"></span></button>'
draft('CompactCameraMic')
cam = (f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center; padding: {s2} 0">{rec_button()}</div>')
ask = bottom_sheet('السماح للكاميرا باستخدام الميكروفون؟', f'<div style="display: flex; align-items: center; gap: {s3}">{lead("mic")}<div style="flex: 1">{h2("السماح للكاميرا باستخدام الميكروفون؟", f20)}</div></div>'
                   + sub('لتسجيل الصوت مع الفيديو. يظهر مؤشّر الميكروفون في شريط الحالة ما دام التسجيل جارياً.')
                   + system_line('سؤال من النظام · يمكنك تغيير ذلك في الإعدادات › الخصوصية والأمان')
                   + big('السماح', 'perm.allow', 'primary', icon='mic') + big('عدم السماح', 'perm.deny', name='عدم السماح: فيديو بلا صوت'))
done('الهاتف – الكاميرا والميكروفون', PW, PH, statusbar() + screen(apptitle('الكاميرا') + cam) + gesturebar() + ask,
     '4.1c', 'Kamera · kompakt · dunkel · Arabisch: Systemfrage beim ersten Video „Mikrofon erlauben?“ (Entscheidung 21.12.), Ablehnen = Video ohne Ton')

draft('CameraMic', 'light', False)
cam2 = main_(f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center">{rec_button()}</div>')
q = dialog('Allow Camera to use the microphone?', 'To record sound with the video. The microphone indicator shows in the bar while recording.',
           button('Don\'t allow', 'perm.deny', name='Don\'t allow: video without sound') + button('Allow', 'perm.allow', 'primary', icon='mic'),
           live=f'<div style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("lock", True)}<span>Question of the system · change it later in Settings › Privacy and security</span></div>')
done('Camera – microphone', W, H, appwindow('Camera', cam2, overlay=q), '4.1c', 'Kamera · Desktop · hell · Englisch: dieselbe Systemfrage als Dialog des Systems')

# =====================================================================================================
# checks, layout, click list, index
# =====================================================================================================
import check as _check
NAMES = gen.order[FIRST:]
# The self-check of design/boards (check.py) lags behind gen.py in places (Arabic type offset, app symbol colours,
# icon size inside app symbols): the same findings appear on every approved board. Only findings that no approved
# board has count here.
BASELINE = set()
for n in gen.order[:FIRST]:
    b = gen.boards[n]
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(open(os.path.join(BOARDS, 'project', n), encoding='utf-8').read())
    BASELINE |= set(p.err)
TOKEN_COLOURS = {v.upper() for th in gen.TOK['theme'].values() for v in th.values() if isinstance(v, str)}
AR_SIZES = {v + gen.TOK['type']['arabic_offset'] for v in gen.TOK['type']['sizes']}
def lagging(m):
    c = re.match(r'colour (#[0-9A-F]{6}) not a token', m)
    f = re.match(r'font-size: (\d+)px is not derivable', m)
    return bool(c and c.group(1) in TOKEN_COLOURS) or bool(f and int(f.group(1)) in AR_SIZES)
ref = _check.skeleton(open(os.path.join(BOARDS, 'project', 'Main.dc.html'), encoding='utf-8').read())
fails = []
for n in NAMES:
    b = gen.boards[n]; s = open(os.path.join(OUT, n), encoding='utf-8').read()
    p = _check.P(n, gen.THEMES[b['theme']]); p.rtl = b['rtl']; p.feed(s); p.close()
    if p.stack: p.e('unclosed tags: %s' % p.stack)
    if _check.skeleton(s) != ref: p.e('file skeleton differs from the approved boards')
    if p.clicks != len(gen.CLICKS[n]): p.e('click register (%d) and HTML (%d) differ' % (len(gen.CLICKS[n]), p.clicks))
    fails += ['%s: %s' % (n, m) for m in sorted(set(p.err) - BASELINE) if not lagging(m)]
src = open(os.path.abspath(__file__), encoding='utf-8').read()
for pat, what_ in ((r'\d\s*px', 'px literal'), (r'#[0-9A-Fa-f]{6}\b', 'hex colour'), (r'rgba?\(', 'rgb function'), (r'font-size: \d', 'font size literal')):
    for m in re.finditer(pat, src):
        fails.append('entwuerfe.py: %s: %s' % (what_, src[max(0, m.start() - 20):m.end() + 5].replace('\n', ' ')))
bad_ar = [w for w in _check.BANNED_AR for n in NAMES if gen.boards[n]['rtl'] and re.search(w, open(os.path.join(OUT, n), encoding='utf-8').read())]
fails += ['banned wording: %s' % w for w in bad_ar]

# mark every file as a draft (after the skeleton check): status in the <title> and a meta line
for n in NAMES:
    f = os.path.join(OUT, n); s = open(f, encoding='utf-8').read()
    rows_, text_ = META[n]
    if n in PENDING:
        s = s.replace('<title>', '<title>ENTWURF – Freigabe durch den Inhaber offen · ', 1)
        s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="entwurf; freigabe durch den inhaber offen; OFFEN-PLAN %s">' % rows_, 1)
    else:
        s = s.replace('<title>', '<title>FREIGEGEBEN vom Inhaber 21.12.2026 · ', 1)
        s = s.replace('<meta charset="utf-8">', '<meta charset="utf-8">\n<meta name="ultar-board-status" content="freigegeben vom Inhaber 21.12.2026; umsetzung offen; OFFEN-PLAN %s">' % rows_, 1)
    open(f, 'w', encoding='utf-8').write(s)

GAP_X, GAP_Y = 80, 120
layout = {}; y = 0
for r_ in sorted({gen.boards[n]['row'] for n in NAMES}):
    x = 0; hmax = 0
    for n in NAMES:
        b = gen.boards[n]
        if b['row'] != r_: continue
        layout[n] = dict(x=x, y=y, w=b['w'], h=b['h'], title=b['title']); x += b['w'] + GAP_X; hmax = max(hmax, b['h'])
    y += hmax + GAP_Y
json.dump(layout, open(os.path.join(DRAFTS, 'boards-layout.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)

lines = ['# Tafel-Entwürfe – Klickverzeichnis', '', '**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.', '',
         '**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),',
         'nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.',
         'Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.', '',
         'Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).', '',
         'Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).', '',
         '| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |', '|---|---|---|---|---|']
for n in NAMES:
    rows_, text_ = META[n]
    lines.append('| [%s](vorschau/%s.png) | %s | %s | %d | %s |' % (n[:-8], n[:-8], rows_, text_.replace('|', '/'), len(gen.CLICKS[n]), status_of(n)))
lines += ['', '## Neue Symbole (noch nicht in `ultar-ui`)', '', '| Name | Bedeutung | Pfad (24er Raster) |', '|---|---|---|']
lines += ['| `%s` | %s | `%s` |' % (k, m, d) for k, (d, m) in NEW_ICONS.items()]
total = 0
for n in NAMES:
    rows = gen.CLICKS[n]; total += len(rows)
    lines += ['', '## %s (%d)' % (n[:-8], len(rows)), '', '| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |', '|---|---|---|---|---|']
    for i, (lab, a) in enumerate(rows, 1):
        st = 'vorhanden' if a in APPROVED else ('NEU (%s, Definition im Entwurf, Freigabe offen)' if n in PENDING else 'NEU (%s, Definition freigegeben)') % NEW[a][1]
        lines.append('| %d | %s | `%s` | %s | %s |' % (i, lab.replace('|', '/'), a, _actions.ACTIONS[a][0].replace('|', '/'), st))
used_new = {a for n in NAMES for _, a in gen.CLICKS[n] if a in NEW}
assert used_new == set(NEW), 'draft actions defined but unused: %s' % sorted(set(NEW) - used_new)
lines.insert(6, '')
lines.insert(6, 'Gesamt: **%d Tafeln, %d klickbare Elemente**, davon %d neue Aktionen.' % (len(NAMES), total, len(NEW)))
open(os.path.join(DRAFTS, 'KLICKS.md'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')

warn = THEMES['dark'].warn
cards_ = ''.join(f'<figure><figcaption><b>{"ENTWURF – Freigabe durch den Inhaber offen" if n in PENDING else "FREIGEGEBEN vom Inhaber 21.12.2026"}</b> · Umsetzung offen · <code>{n[:-8]}</code> · OFFEN-PLAN {META[n][0]}<br>{META[n][1]}</figcaption>'
                 f'<a href="project/{n}"><img loading="lazy" src="vorschau/{n[:-8]}.png" alt="{n[:-8]}"></a></figure>' for n in NAMES)
entwurf_ = ', %d als ENTWURF (Freigabe durch den Inhaber offen)' % len(PENDING) if PENDING else ''
open(os.path.join(DRAFTS, 'index.html'), 'w', encoding='utf-8').write(
    '<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Ultar OS – Tafeln (freigegeben 21.12.2026, Umsetzung offen)</title>'
    f'<style>body{{margin:0;padding:2em;font-family:"Noto Sans",sans-serif;background:{THEMES["dark"].ground};color:{THEMES["dark"].text}}}'
    f'figure{{margin:0 0 3em}}figcaption{{padding:.6em 1em;border-inline-start:.4em solid {warn};margin-bottom:.6em}}img{{max-width:100%;border:{HAIR} solid {THEMES["dark"].line}}}a{{color:{THEMES["dark"].accent_text if hasattr(THEMES["dark"], "accent_text") else THEMES["dark"].acctext}}}</style></head>'
    f'<body><h1>Ultar OS – Tafeln (freigegeben 21.12.2026)</h1><p>{len(NAMES)} Tafeln für blockierte Zeilen in <code>docs/OFFEN-PLAN.md</code>, {len(NAMES) - len(PENDING)} freigegeben vom Inhaber am 21.12.2026{entwurf_}; Umsetzung offen (Ablauf in <code>KLICKS.md</code>). Klick auf ein Bild öffnet die Tafel selbst; Klickverzeichnis: <code>KLICKS.md</code>.</p>{cards_}</body></html>')

for m in fails: print('FAIL', m)
print('entwuerfe: %d boards, %d clickable elements, %d new actions, %d new icons, %d failures' % (len(NAMES), total, len(NEW), len(NEW_ICONS), len(fails)))
sys.exit(1 if fails else 0)
