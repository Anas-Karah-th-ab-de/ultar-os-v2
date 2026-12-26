# Boards of the Explorer, media, archives, disks and the browser menu (round 12, UI-9).
# Approved by the owner on 21.12.2026 (drafts of TAF-1 in design/entwuerfe); taken over unchanged in look.
import re
from gen import *
import b1
from b1 import item
from b7 import panel, mitem, msep
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, system_line, mono
W, H = 360, 225       # wide (desktop 1440 x 900)
MW, MH = 240, 160     # medium (window 960 x 640)
ROW = 12


def fin(title, w, h, body_, rows, text):
    """One board of this round; `rows` = rows of docs/OFFEN-PLAN.md (kept in the canvas title)."""
    out(title, w, h, body_, text + ' (OFFEN-PLAN ' + rows + ')', ROW)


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
def fside(active, width=60, areas=True, trash=True):
    """The places at the side; trash=False: the last one lies below the edge of a low window."""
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
    inner += hr() + (p('bin', L('سلة المحذوفات', 'Trash'), 'trash', 'files.trashplace') if trash else '')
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
begin('ExplorerStart.dc.html')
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
fin('الملفات – البداية', W, H, appwindow('الملفات', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{ex_body}</div>', ibtn('رجوع', 'back', 'files.back')),
     '9.3', 'Explorer D2 · weit · dunkel · Arabisch: Reiter, Krümelpfad, Start (angeheftet + zuletzt), Seitenleiste mit Orten, Bereichen, Gemeinsam, Verbund; Vorschau als Seitenbereich')

# --- weit, hell, Englisch: Dieses Gerät mit Belegungskacheln und Bereiche ---
begin('ExplorerDevice.dc.html', 'light', False)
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
fin('Files – This device', W, H, appwindow('Files', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{ex2}</div>', ibtn('Back', 'back', 'files.back')),
     '9.3', 'Explorer D2 · weit · hell · Englisch: „Dieses Gerät“ mit Belegungskacheln (intern, Partition, USB, SD, Handy am Kabel) und „Bereiche“ mit Schalter „Alle Daten zeigen“')

# --- mittel, dunkel, Arabisch: zwei Seiten nebeneinander ---
begin('ExplorerTwoSides.dc.html')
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
fin('الملفات – جهتان', MW, MH, appwindow('الملفات', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{two}</div>'),
     '9.3', 'Explorer D2 · mittel (960×640) · dunkel · Arabisch: zwei Seiten mit eigenen Reitern und Pfaden, aktive Seite mit Goldrand, Tasten F6/Umschalt+F5/F6 (gebaut 9.4, Tafel fehlte)')

# --- mittel, hell, Englisch: Kontextmenü „Senden an ▸“ (6.1d, B9) mit mehreren Dateien ---
begin('ExplorerSendTo.dc.html', 'light', False)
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
fin('Files – Send to', MW, MH, appwindow('Files', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{sbody}</div>', overlay=popup_at(menu1 + f'<div style="padding-top: {g(12)}">{menu2}</div>', 66, 70)),
     '9.3 · 6.1d · B9', 'Explorer · mittel · hell · Englisch: Kontextmenü für mehrere Dateien mit „Senden an ▸“ (Bereiche, Laufwerke, Verbund-Geräte; nicht verbundenes Gerät deaktiviert)')

# --- kompakt, dunkel, Arabisch: Orte als Startseite, Aktionen im Blatt von unten ---
begin('CompactExplorer.dc.html')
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
fin('الهاتف – الملفات', PW, PH, statusbar() + screen(cbody) + gesturebar() + csheet,
     '9.3', 'Explorer · kompakt 360×800 · dunkel · Arabisch: Speicher als Startseite, zuletzt benutzt, langes Drücken öffnet die Aktionen im Blatt von unten')

# =====================================================================================================
# 9.7c/d/e – Medien: Untertitelspur, Lautstärke, Wiedergabeliste mit Zufall und Wiederholen
# =====================================================================================================
def bare(sl):
    """A slider brick without its percent label (position and app volume show their own value)."""
    return re.sub(r'<span style="width: [^"]*text-align: end[^>]*>.*?</span></div>$', '</div>', sl)
def seekbar(pos_pct, now_, total):
    return f'<div style="display: flex; align-items: center; gap: {s3}">{mono(now_)}{bare(slider(L("الموضع", "Position"), pos_pct, "media.seek"))}{mono(total)}</div>'
begin('MediaVideo.dc.html')
vid = f'<div aria-hidden="true" style="flex: 1; min-height: 0; position: relative; background: {t.ground}; display: flex; align-items: flex-end; justify-content: center; padding-bottom: {s6}"><div style="padding: {s1} {s3}; border-radius: {r_ctl}; background: {t.scrim}; font-size: {f20}">{tx("— هل وصلت الرسالة؟ — نعم، قبل ساعة.")}</div></div>'
vol = f'<div style="display: flex; align-items: center; gap: {s1}; width: {g(56)}">{ibtn("كتم صوت الوسائط", "volume", "media.mute")}{slider("صوت الوسائط", 70, "media.volume")}</div>'
controls = (f'<div role="toolbar" aria-label="التحكّم بالتشغيل" style="flex: none; padding: {s3} {s5}; display: flex; flex-direction: column; gap: {s2}; background: {t.bar}; border-top: {HAIR} solid {t.line}">{seekbar(38, "00:41:12", "01:48:30")}'
            f'<div style="display: flex; align-items: center; gap: {s2}">{ibtn("الملف السابق", "prev", "media.prev", small=False)}{ibtn("إيقاف مؤقت", "pause", "media.pause" if False else "media.play", small=False, big=True)}{ibtn("الملف التالي", "next", "media.next", small=False)}'
            f'<span style="flex: 1"></span>{vol}{ibtn("الترجمة: العربية (في الملف)", "subtitles", "media.subtitles", active=True)}{ibtn("قائمة التشغيل", "apps", "media.list")}{ibtn("ملء الشاشة", "max", "media.fullscreen")}</div></div>')
smenu = panel(mlabel('الترجمة') + mitem('بلا ترجمة', checkable=True, a='media.subtitle.track') + mitem('العربية · في الملف', checked=True, a='media.subtitle.track')
              + mitem('English · في الملف', checkable=True, a='media.subtitle.track') + mitem('film.fr.srt · بجانب الملف', checkable=True, a='media.subtitle.track') + msep()
              + mitem('إضافة ملف ترجمة…', 'plus', a='media.subtitle.track'), 'الترجمة', width=64)
fin('الوسائط – فيديو', W, H, appwindow('الوسائط', f'<div style="flex: 1; display: flex; flex-direction: column; min-width: 0">{vid}{controls}</div>', overlay=f'<div style="position: absolute; bottom: {g(26)}; inset-inline-end: {g(20)}; z-index: 6">{smenu}</div>'),
     '9.7c · 9.7e', 'Medien · Video · dunkel · Arabisch: Spurwahl der Untertitel (in der Datei, daneben .srt/.vtt/.ass, aus, Datei hinzufügen), Lautstärke der App mit Stumm, Bedienleiste')

begin('MediaMusic.dc.html', 'light', False)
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
fin('Media – music', W, H, appwindow('Media', now_ + plist), '9.7d · 9.7e', 'Medien · Musik · hell · Englisch: gespeicherte Listen, Reihenfolge ziehen, Zufall, Wiederholen (aus/Liste/Datei), Lautstärke der App')

# =====================================================================================================
# 9.8b – Archiv: Einträge einzeln herausziehen, falsches Kennwort
# =====================================================================================================
def prow(icon, name, size, last=False):
    return f'<li style="min-height: {tgt}; padding: {s1} {s3}; display: flex; align-items: center; gap: {s3}; border-bottom: {"none" if last else HAIR + " solid " + t.line}"><span style="display: inline-flex; color: {t.mute}">{ic(icon, True)}</span><span style="flex: 1"><bdi>{name}</bdi></span>{muted(size)}{button("استخراج", "files.peek.extract", "quiet", icon="download", name="استخراج " + name)}</li>'
begin('ArchivePeek.dc.html')
plist_ = card('<ul role="list" aria-label="محتويات الأرشيف">' + prow('kind-folder', 'صور/', '—') + prow('kind-image', 'صور/الواجهة.png', '2.1 MB') + prow('kind-text', 'عقد.docx', '64 KB') + prow('kind-sheet', 'حسابات.xlsx', '210 KB') + prow('kind-text', 'README.txt', '2 KB', True) + '</ul>')
peek = dialog('محتويات «مشروع-المكتب.zip»', '5 عناصر · 2.4 MB بعد الاستخراج. اختر عنصراً لاستخراجه وحده، أو استخرج الكل.', button('إغلاق', 'files.peek.close') + button('استخراج الكل', 'files.peek.extract_all', 'primary', icon='download'), width=150, live=plist_ + system_line('يسأل النظام أين يُحفظ العنصر · الافتراضي بجانب الأرشيف'))
fin('الملفات – محتويات الأرشيف', W, H, b1.files_window(40, 18) + b1.desk_icons(6) + bottombar(running=(('files', 1),), active='files') + peek,
     '9.8b', 'Dateien · „Inhalt ansehen“ · dunkel · Arabisch: „Herausziehen“ je Eintrag, „Alles herausziehen“, Ziel über die Systemauswahl')

begin('ArchivePassword.dc.html', 'light', False)
pw = dialog('"Tax 2026.zip" is protected', 'Type the password of the archive. It is used only to open this archive and is not stored.', button('Cancel', 'files.peek.close') + button('Open', 'files.peek.unlock', 'primary'),
            live=field('Password of the archive', 'files.peek.password', value='••••••••', kind='password', state='error', error='Wrong password. Check the keyboard language and Caps Lock.'))
desk = f'<div aria-hidden="true" style="position: absolute; inset: 0; background: {t.ground}"></div>'
fin('Files – archive password', W, H, desk + bottombar(running=(('files', 1),), active='files', usb=False) + pw, '9.8b', 'Dateien · Archiv mit Kennwort · hell · Englisch: „Falsches Kennwort“ statt „konnte nicht geöffnet werden“')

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
begin('DisksFormat.dc.html')
fs = radiogroup('نظام الملفات', radiocard('exFAT', 'يقرؤه Windows و macOS والهواتف · ملفات أكبر من 4 GB', True, 'disks.format.fs', grow=False)
                + radiocard('FAT32', 'أقدم الأجهزة والسيارات والتلفزيونات · ملف واحد حتى 4 GB', False, 'disks.format.fs', grow=False)
                + radiocard('ext4', 'لأجهزة Linux و Ultar فقط · يحفظ الصلاحيات', False, 'disks.format.fs', grow=False), column=True)
erase = radiogroup('طريقة التهيئة', radiocard('تهيئة فقط', 'سريع', True, 'disks.format.erase') + radiocard('محو كامل', 'بطيء · يكتب فوق القرص كله', False, 'disks.format.erase'))
fform = (field('اسم وحدة التخزين', 'disks.format.name', value='صور الرحلة', hint='حتى 15 حرفاً في exFAT') + fs + erase
         + hint('danger', 'سيُحذف كل ما على KINGSTON', 'لا يمكن التراجع عن ذلك. أغلق الملفات المفتوحة منها أولاً.'))
fdlg = dialog('تهيئة «KINGSTON»؟', 'اختر الاسم ونظام الملفات الجديدين.', button('إلغاء', 'disks.format.cancel') + button('تهيئة', 'disks.format.go', 'danger', icon='trash'), width=150, live=fform)
fin('الأقراص – تهيئة', W, H, disks_window(fdlg), '9.13', 'Datenträger · Formatieren · dunkel · Arabisch: Name des neuen Dateisystems, Wahl exFAT/FAT32/ext4 mit Erklärung, „nur formatieren“/„ganz löschen“, Warnung')

begin('DisksFormatProgress.dc.html')
live_ = (f'<div role="status" aria-live="polite" style="display: flex; flex-direction: column; gap: {s2}"><div style="display: flex; align-items: center; gap: {s2}"><span style="flex: 1; font-weight: {w6}">{tx("تجري الكتابة… 64%")}</span>{mono("00:42")}</div>{progress("تقدّم التهيئة", 64)}'
         f'{sub("محو كامل · exFAT · الاسم «صور الرحلة» · لا تنزع الذاكرة")}</div>')
pdlg = dialog('تهيئة «KINGSTON»', 'يمكنك إغلاق النافذة؛ يصلك إشعار عند الانتهاء.', button('في الخلفية', 'disks.format.cancel', name='متابعة التهيئة في الخلفية'), width=130, live=live_)
fin('الأقراص – تقدّم التهيئة', W, H, disks_window(pdlg), '9.13', 'Datenträger · Formatieren läuft · dunkel · Arabisch: Fortschritt in Prozent im Fenster (heute nur im Helfer-Faden)')

# =====================================================================================================
# 9.16 – Browser: Menü-Knopf
# =====================================================================================================
begin('BrowserMenu.dc.html', 'light', False)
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
fin('Ultar OS – browser menu', W, H, bw + popup_at(bmenu, 32, 246) + bottombar(running=(('browser', 1),), active='browser', usb=False),
     '9.16 · B23', 'Browser · hell · Englisch: Menü-Knopf (⋯) am Ende der Adresszeile mit dem Menü, das heute nur über Tastatur und Zweitklick erreichbar ist (`browser.menu`)')

