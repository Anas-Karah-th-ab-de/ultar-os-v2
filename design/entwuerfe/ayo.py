# Tafeln Welle 4, Bereich Helfer (Auftrag 24.12.2026): Ringe des Gedächtnisses (5.3a), Vorschlag (5.3b), Rand, Figur und
# Seite am Handy (5.4), Erlauben ohne Kennwort (5.2a, 5.9), „Warst du das?“ (5.6), Prüfmodus (5.16). Jede Tafel ist gebaut;
# „Entwurf Welle 4, Freigabe des Inhabers steht aus“ steht in jeder. Bausteine und Werte wie die freigegebenen Tafeln
# (design/boards/gen.py, b11.py, b12h.py, b8.py); aufgerufen von entwuerfe.py.
from math import cos, pi, sin
from gen import *
from b1 import desk_icons, files_window, terminal_window
from b3 import settings
from b8 import apptitle, banner, gesturebar, home_body, screen, statusbar, PW, PH
from b9 import big, bottom_sheet
from b11 import helper, said, step, steps
from b12h import crumbhead, mem_row

STATUS = 'Entwurf Welle 4, Freigabe des Inhabers steht aus'
W, H = 360, 225       # weit (Desktop 1440 × 900)
MW, MH = 240, 160     # mittel (Fenster 960 × 640)

# name -> (what it does, row of OFFEN-PLAN)
NEW = {
    'assistant.memory.ring': ('Shows in the lists only what is on this ring: open tasks, notes needed in the last 30 days, notes kept in the last 30 days, the rest. Again: everything.', '5.3a'),
    'assistant.memory.ring.all': ('The phone, over the lists: shows every note and task again.', '5.3a'),
    'helper.suggestion.yes': ('The assistant does the one thing it proposed; no second question.', '5.3b'),
    'helper.suggestion.no': ('The proposal goes; it rests for a week, the second time for a month, then for good.', '5.3b'),
    'mobile.helper': ('Opens the page of the assistant (the figure, the button beside the search).', '5.4'),
    'mobile.helper.example': ('Puts the example into the field; the person sends it.', '5.4'),
    'mobile.helper.settings': ('Opens Settings › Assistant.', '5.4'),
    'consent.allow': ('Allows exactly the step named here, once. No password: what deletes, sends, sets up or changes rights asks for one.', '5.9'),
    'consent.deny': ('Nothing is done (has the focus; Escape and no answer do the same).', '5.9'),
    'owner.pin': ('The PIN of the person who is signed in; without a PIN their password. The voice service never sees it.', '5.6'),
    'owner.confirm': ('Checks the PIN; then the next request counts once without the voice check, for two minutes at most.', '5.6'),
    'owner.cancel': ('Closes the question; the voice stays refused.', '5.6'),
    'sharing.apptest.address': ('The address of the application to test.', '5.16'),
    'sharing.apptest.ports': ('More ports to look at, with commas; empty: only the one of the address.', '5.16'),
    'sharing.apptest.start': ('Asks an administrator in the system dialog, which names the names, addresses, ports and limits; only then the test begins.', '5.16'),
    'sharing.apptest.stop': ('Ends the test at once; what was found stays in the report.', '5.16'),
    'sharing.apptest.journal': ('Shows or hides every request of the test and every one that was refused.', '5.16'),
    'sharing.back': ('Back to Settings › Sharing.', '5.16'),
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


def text(s):
    return f'<div>{tx(s)}</div>'


def ground(inner):
    return f'<div style="position: absolute; inset: 0; background: {t.ground}">{inner}</div>'


# ---------- 5.3a: die Ringe ----------
def ring_names():
    return [(L('نشط', 'Active'), L('المهامّ المفتوحة', 'Open tasks'), 'mute', t.acctext),
            (L('أساسي', 'Core'), L('احتاجها المساعد في آخر 30 يوماً', 'Needed in the last 30 days'), 'info', t.info),
            (L('حديث', 'Recent'), L('حُفظت في آخر 30 يوماً', 'Kept in the last 30 days'), 'ok', t.ok),
            (L('الأرشيف', 'Archive'), L('ملاحظات أقدم ومهامّ منجزة', 'Older notes and done tasks'), 'mute', t.mute)]


def picture(counts, side, chosen=None):
    """Four rings around the sign of the assistant, one dot for each entry (ultar-ui `Rings`): the first a little further round on each ring."""
    half = side / 2
    out_ = ''
    for i, n in enumerate(counts):
        radius = (half - 4) * (i + 1) / len(counts)
        looked = chosen == i
        tone = ring_names()[i][3] if chosen is None or looked else t.ctl
        out_ += f'<circle cx="{half:.0f}" cy="{half:.0f}" r="{radius:.1f}" stroke="{tone if looked else t.ctl}" stroke-width="{STROKE if looked else BORDER}"></circle>'
        for k in range(n):
            a = 2 * pi * (0.38 * i + k / n)
            x = half + (-1 if cx.rtl else 1) * radius * sin(a)
            out_ += f'<circle cx="{x:.1f}" cy="{half - radius * cos(a):.1f}" r="4" fill="{tone}" stroke="none"></circle>'
    lab = L('لمحة سريعة', 'At a glance') + ': ' + L('، ', ', ').join(f'{n} {r[0]}' for n, r in zip(counts, ring_names()))
    svg = f'<svg aria-hidden="true" data-illus="rings" width="{side}" height="{side}" viewBox="0 0 {side} {side}" fill="none" stroke="{t.ctl}" stroke-width="{STROKE}">{out_}</svg>'
    return f'<div role="img" aria-label="{plain(lab)}" style="position: relative; display: flex">{svg}<span style="position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; color: {t.acctext}">{ic("spark")}</span></div>'


def rings(counts, chosen=None, compact=False):
    def item(i, name, text, role, n):
        on = chosen == i
        return (f'<button{act("assistant.memory.ring", name)} aria-pressed="{"true" if on else "false"}" style="width: 100%; min-height: {touch if compact else ROW_MIN}; padding: {s2} {s4}; box-sizing: border-box; display: flex; align-items: center; gap: {s3}; text-align: start; background: {t.hover if on else "transparent"}">'
                f'<span style="flex: 1"><span style="display: block; font-weight: {w5}">{tx(name)}</span>{"" if compact else sub(text)}</span>{badge(ltr(str(n)), role)}</button>')
    items = ''.join(item(i, r[0], r[1], r[2], n) for i, (r, n) in enumerate(zip(ring_names(), counts)))
    head = cardhead(L('لمحة سريعة', 'At a glance'), L('كلما اقتربت من الوسط كانت أقرب. اختر حلقة لترى ما عليها فقط.', 'The further in, the nearer. Choose a ring to see only what is on it.'))
    if compact:
        return card(head + f'<div style="display: flex; align-items: center; gap: {s2}; padding: {s3}">{picture(counts, 120, chosen)}<div style="flex: 1">{items}</div></div>')
    return card(head + f'<div style="display: flex; justify-content: center; padding: {s4}">{picture(counts, 240, chosen)}</div>' + items)


@board('5.3a')
def HelperMemoryRings():
    begin_('HelperMemoryRings')
    notes = card(cardhead('الملاحظات', 'حفظها المساعد لأنك طلبت «تذكّر …»')
                 + mem_row('رمز باب المكتب يتغيّر كل شهر', 'حُفظت 18 تشرين الأول · احتاجها المساعد آخر مرة 21 تشرين الثاني')
                 + mem_row('منى تحبّ الشاي', 'حُفظت 20 تشرين الثاني') + mem_row('مقاس ورق الطابعة القديمة A4', 'حُفظت 2 أيلول', last=True))
    tasks = card(cardhead('المهامّ والتذكيرات', 'التذكير يظهر مرة واحدة، لا والشاشة مقفلة ولا في وضع التخفّي')
                 + mem_row('الاتصال بالبنك', 'مستحقّة اليوم 17:30', badge('مفتوحة', 'info', 'clock')) + mem_row('إرسال تقرير الربع الثالث', 'أُنجزت أمس', badge('منجزة', 'ok', 'check'), last=True))
    side = f'<div style="width: {g(96)}; flex: none">{stack(rings((1, 1, 1, 2)), hint("info", "النسيان يسأل في نافذة النظام", "لا يستطيع المساعد نفسه أن يغيّر هذه القائمة أو يحذفها دون طلبك."))}</div>'
    body = (crumbhead('رجوع إلى المساعد', 'assistant.back', 'ما يعرفه المساعد', 'لا يحفظ المساعد شيئاً من تلقاء نفسه. كل شيء هنا يبقى على هذا الجهاز.', button('نسيان الكل', 'assistant.memory.clear', 'danger', icon='trash'))
            + f'<div style="display: flex; gap: {s4}; align-items: flex-start"><div style="flex: 1; min-width: 0">{stack(notes, tasks, gap=s4)}</div>{side}</div>')
    done_('Ultar OS – ما يعرفه المساعد', W, H, settings('spark', body), 'Einstellungen › Assistent › „Was der Assistent weiß“ · dunkel · Arabisch: vier Ringe, innen das Nächste; ein Punkt je Notiz oder Aufgabe, daneben Name und Zahl; ein Ring filtert die Listen')


@board('5.3a')
def CompactHelperMemoryRings():
    begin_('CompactHelperMemoryRings', 'light', False)
    only = card(row('Archive', 'Older notes and done tasks', button('Show everything', 'assistant.memory.ring.all'), last=True))
    entry = lambda text, meta, last=False: row(text, meta, button('Edit', 'assistant.memory.edit', 'quiet', name='Edit: ' + text) + button('Forget', 'assistant.memory.forget', 'quiet', name='Forget: ' + text), last=last)
    body = (apptitle('What the assistant knows', 'assistant.back') + only + card(cardhead('Notes') + entry('Old printer: A4', 'Kept 2 September', last=True))
            + rings((1, 1, 1, 2), chosen=3, compact=True))
    done_('Phone – what the assistant knows', PW, PH, statusbar() + screen(body) + gesturebar(), 'Kompakt · hell · Englisch: die Ringe stehen unter den Listen; ein gewählter Ring führt nach oben, dort steht, was gezeigt wird, und „Alles zeigen“')


# ---------- 5.3b: Vorschlag ----------
def proposal(words, compact=False):
    yes, no = L('نفّذ', 'Do it'), L('ليس الآن', 'Not now')
    acts = button(yes, 'helper.suggestion.yes', 'primary', grow=compact, height=touch if compact else None) + button(no, 'helper.suggestion.no', 'quiet', grow=compact, height=touch if compact else None)
    if not compact:
        return banner('spark', L('المساعد', 'Assistant'), L('الآن', 'now'), L('اقتراح', 'Suggestion'), words, acts)
    return (f'<div role="status" style="position: absolute; inset-inline: 0; bottom: {touch}; z-index: 5; padding: {s3} {s4}; box-sizing: border-box; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; box-shadow: {t.shadow}; display: flex; flex-direction: column; gap: {s2}">'
            f'{muted(L("اقتراح المساعد", "Suggestion of the assistant"))}<div>{tx(words)}</div><div style="display: flex; gap: {s2}">{acts}</div></div>')


@board('5.3b')
def HelperSuggestion():
    begin_('HelperSuggestion')
    card_ = f'<ul role="list" aria-label="إشعارات جديدة" style="position: absolute; top: {s4}; inset-inline-end: {s4}; z-index: 6">{proposal("غالباً ما تفتح «الملفات» في مثل هذا الوقت. هل أفتحه الآن؟")}</ul>'
    done_('Ultar OS – المساعد: اقتراح', W, H, terminal_window(24, 60) + desk_icons(6) + card_ + bottombar(running=(('terminal', 1),), active='terminal'),
          'Hülle · dunkel · Arabisch: ein Vorschlag aus der eigenen Gewohnheit (gezählt nur auf dem Gerät, aus bis eingeschaltet), höchstens einmal je Stunde; geht wie jede Mitteilung nach ein paar Sekunden in die Liste')


@board('5.3b')
def CompactHelperSuggestion():
    begin_('CompactHelperSuggestion', 'light')
    done_('Ultar OS – الهاتف: اقتراح', PW, PH, statusbar() + screen(home_body()) + proposal('غالباً ما تفتح «الملفات» في مثل هذا الوقت. هل أفتحه الآن؟', compact=True) + gesturebar(),
          'Kompakt · hell · Arabisch: der Vorschlag über der Navigationsleiste; auf dem Startbildschirm weichen ihm die Reihen, nichts liegt unter dem Rand')


# ---------- 5.4: Rand, Figur, Seite am Handy ----------
def glow():
    """The still light along the edges while the assistant works (drawn by the compositor)."""
    edge = lambda side, way: f'<div aria-hidden="true" style="position: absolute; {side}; z-index: 7; background: linear-gradient({way}, {t.acctext}, transparent)"></div>'
    return (edge(f'inset-inline: 0; top: 0; height: {s3}', 'to bottom') + edge(f'inset-inline: 0; bottom: 0; height: {s3}', 'to top')
            + edge(f'left: 0; top: 0; bottom: 0; width: {s3}', 'to right') + edge(f'right: 0; top: 0; bottom: 0; width: {s3}', 'to left'))


def figure(place, side=None):
    side = side or s7
    eye = f'<span style="width: {s1}; height: {s2}; border-radius: {r_round}; background: {t.onacc}"></span>'
    return (f'<button{act("mobile.helper" if cx.name.startswith("Compact") else "helper.settings", L("المساعد", "Assistant"))} aria-label="{L("المساعد", "Assistant")}" style="position: absolute; {place}; z-index: 6; width: {touch}; height: {touch}; display: flex; align-items: center; justify-content: center">'
            f'<span style="width: {side}; height: {side}; border-radius: {r_round}; background: {t.acctext}; display: flex; align-items: center; justify-content: center; gap: {s2}">{eye}{eye}</span></button>')


@board('5.4')
def HelperGlow():
    begin_('HelperGlow')
    talk = said('كم المبلغ في فاتورة أيار، وفي أي صفحة؟', True) + steps(step('kind-text', 'المستندات', ltr('rechnung-mai.pdf'), 'info', 'يعمل'))
    done_('Ultar OS – المساعد يعمل', W, H, glow() + helper(talk, True) + files_window(60, 40) + desk_icons(6) + bottombar(running=(('files', 1),), active='files'),
          'Desktop · dunkel · Arabisch: ruhiges Licht am Rand, solange der Helfer zuhört oder arbeitet (Akzentfarbe); nie bei Sperre oder Systemdialog; abschaltbar (assistant.glow)')


@board('5.4')
def CompactHelper():
    begin_('CompactHelper')
    head = apptitle('المساعد', 'mobile.home', ibtn('إعدادات المساعد', 'gear', 'mobile.helper.settings', small=False, big=True))
    ask = f'<div style="display: flex; align-items: flex-end; gap: {s2}">{field("اسأل بكلماتك", "helper.ask.field", hint="اسأل بكلماتك", show_label=False)}{button("إرسال", "helper.ask.send", "primary", height=touch)}</div>'
    talk = stack(said('اجعل المظهر داكناً', True), steps(step('gear', 'الإعدادات', ltr('appearance.dark = true'), 'ok', 'تمّ')), said('أصبح المظهر داكناً.', False))
    done_('Ultar OS – الهاتف: المساعد', PW, PH, statusbar() + screen(head + badge('محليًا · على هذا الهاتف', 'ok', 'chip') + talk + '<div style="flex: 1"></div>' + ask) + gesturebar(),
          'Kompakt · dunkel · Arabisch: die Seite des Helfers mit dem Gespräch, jedem Schritt und dem Feld; während er arbeitet, steht „Stopp“ an der Stelle von „Senden“')


@board('5.4')
def CompactHelperEmpty():
    begin_('CompactHelperEmpty', 'light', False)
    head = apptitle('Assistant', 'mobile.home', ibtn('Assistant settings', 'gear', 'mobile.helper.settings', small=False, big=True))
    examples = stack(*(f'<div style="display: flex">{button(x, "mobile.helper.example", height=touch, grow=True)}</div>' for x in ('Open the settings', 'How full is the battery?', 'Switch to the dark design')), gap=s2)
    ask = f'<div style="display: flex; align-items: flex-end; gap: {s2}">{field("Ask in your own words", "helper.ask.field", hint="Ask in your own words", show_label=False)}{button("Send", "helper.ask.send", "primary", height=touch, state="disabled")}</div>'
    done_('Phone – assistant, empty', PW, PH, statusbar() + screen(head + badge('Local · on this phone', 'ok', 'chip') + sub('Ask about anything on this phone: open an app, change a setting, how full the battery is. Anything dangerous asks you first.') + examples + '<div style="flex: 1"></div>' + ask) + gesturebar(),
          'Kompakt · hell · Englisch: noch keine Frage; drei Beispiele, die ins Feld gehen')


@board('5.4')
def CompactHelperFigure():
    begin_('CompactHelperFigure')
    done_('Ultar OS – الهاتف: شخصية المساعد', PW, PH, statusbar() + screen(home_body()) + figure(f'bottom: {g(62)}; inset-inline-start: {s3}') + gesturebar(),
          'Kompakt · dunkel · Arabisch: die Figur über Startbildschirm und Apps; Tipp öffnet die Seite, Ziehen verschiebt sie, der Platz bleibt je Person')


# ---------- 5.2a, 5.9: erlauben ohne Kennwort · 5.6: Warst du das? ----------
@board('5.2a, 5.9')
def SysHelperConsent():
    begin_('SysHelperConsent')
    ask = dialog('هل تسمح بذلك؟', 'المساعد', button('رفض', 'consent.deny') + button('سماح', 'consent.allow', 'primary'),
                 live=stack(text('تغيير المستند ausgaben.xlsx بواسطة Ultar Office: الخلية D5 = 42، ثم حفظه.'), muted('يسري الإذن على هذه الخطوة وحدها، ومرة واحدة.')))
    done_('Ultar OS', MW, MH, ground(ask), 'Systemdialog · dunkel · Arabisch: ein gewöhnlicher Schritt des Helfers wird mit seinen genauen Angaben erlaubt oder abgelehnt, ohne Kennwort; „Ablehnen“ hat den Fokus. Was löscht, sendet, einrichtet oder Rechte ändert, verlangt weiter das Kennwort')


@board('5.2a, 5.9')
def CompactHelperConsent():
    begin_('CompactHelperConsent', 'light', False)
    ask = bottom_sheet('Do you allow this?', h2('Do you allow this?', f20) + sub('Assistant') + text('Look at the window in front once: its texts and buttons. Passwords are never in it.')
                       + big('Allow', 'consent.allow', 'primary') + big('Deny', 'consent.deny'))
    done_('Phone – may the assistant do this', PW, PH, statusbar() + screen(h1('Ultar OS')) + gesturebar() + ask, 'Handy · hell · Englisch: dieselbe Frage als Blatt von unten')


@board('5.6')
def SysWasItYou():
    begin_('SysWasItYou', 'light', False)
    ask = dialog('Was that you?', 'Voice control heard a request in another voice and did nothing with it. If it was you, confirm it here. Your next request then counts.',
                 button('Cancel', 'owner.cancel') + button('Confirm', 'owner.confirm', 'primary'), live=field('PIN of Layla', 'owner.pin', value='••••', kind='password', state='error', error='Wrong PIN.'))
    done_('Ultar OS', MW, MH, ground(ask), 'Systemdialog · hell · Englisch: nach einer fremden Stimme fragt er die Person vorn nach ihrer PIN; den abgelehnten Wunsch zeigt er nicht')


@board('5.6')
def CompactWasItYou():
    begin_('CompactWasItYou')
    ask = bottom_sheet('هل كنت أنت؟', h2('هل كنت أنت؟', f20) + sub('سمع التحكم الصوتي طلبًا بصوت آخر ولم ينفّذ منه شيئًا. إن كنت أنت المتحدث، فأكّد ذلك هنا، وبعدها يُقبل طلبك التالي.')
                       + field('الرمز PIN لـ ليلى', 'owner.pin', kind='password') + big('تأكيد', 'owner.confirm', 'primary') + big('إلغاء', 'owner.cancel'))
    done_('Ultar OS – الهاتف', PW, PH, statusbar() + screen(h1('Ultar OS')) + gesturebar() + ask, 'Handy · dunkel · Arabisch: dieselbe Frage als Blatt von unten')


# ---------- 5.16: Prüfmodus ----------
def found(role, word, title, text, last=False):
    return row(title, text, badge(word, role, {'danger': 'error', 'warn': 'warning', 'info': 'info', 'mute': None}[role]), last=last)


@board('5.16')
def SettingsAppTest():
    begin_('SettingsAppTest')
    new = card(cardhead('فحص جديد', 'يؤكّد مسؤول الأسماء والعناوين والمنافذ والحدود. الفحص للقراءة فقط: لا تُجرَّب أي كلمة مرور ولا يتغيّر شيء.')
               + f'<div style="padding: {s4}; display: flex; align-items: flex-end; gap: {s3}">{field("عنوان التطبيق", "sharing.apptest.address", value="http://127.0.0.1:8095")}{field("منافذ أخرى (اختياري)", "sharing.apptest.ports", value="8443")}{button("فحص", "sharing.apptest.start", "primary")}</div>')
    last = card(cardhead('آخر فحص', '46 طلبًا، وكل قرار مسجّل', button('السجل', 'sharing.apptest.journal'))
                + found('danger', 'عاجل', 'ملف الإعدادات مكشوف', 'http://127.0.0.1:8095/.env · امنع الوصول إليه وغيّر ما فيه من كلمات مرور')
                + found('warn', 'مهم', 'حقل كلمة مرور دون تشفير', 'http://127.0.0.1:8095/ · استعمل https')
                + found('info', 'مستحسن', 'تنقص رؤوس الحماية', 'Content-Security-Policy، X-Content-Type-Options', last=True))
    body = (crumbhead('رجوع إلى المشاركة', 'sharing.back', 'فحص تطبيقك', 'يبيّن أي منافذ التطبيق مفتوحة وما تكشفه صفحاته.')
            + hint('warn', 'للتطبيقات التي تملكها فقط', 'أو إذا كلّفك مالكها بذلك. فحص حواسيب الآخرين جريمة في بلدان كثيرة. وعلى التطبيق الموجود على الإنترنت أن يعرض رمزك أولًا.') + new + last)
    done_('Ultar OS – فحص تطبيقك', W, H, settings('share', body), 'Einstellungen › Freigaben › „Eigene Anwendung prüfen“ · dunkel · Arabisch: Adresse und Anschlüsse, darunter der letzte Bericht nach Gewicht; geprüft wird nur, was eine verwaltende Person im Systemdialog als eigen bestätigt')


@board('5.16')
def CompactAppTest():
    begin_('CompactAppTest', 'light', False)
    running = card(stack(text('The test is running'), muted('18 of at most 200 requests · 1 finding'), progress('The test is running', 9), big('Stop', 'sharing.apptest.stop')), pad=s4)
    done_('Phone – test your application', PW, PH, statusbar() + screen(apptitle('Test your application', 'sharing.back') + hint('warn', 'Only for applications that are yours', 'Or when the owner asked you to.') + running) + gesturebar(),
          'Kompakt · hell · Englisch: während der Prüfung: gesendete von höchstens erlaubten Anfragen, Befunde, „Stopp“ wirkt sofort')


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
