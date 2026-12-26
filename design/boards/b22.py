# Personen (1.6): Abmelden und Benutzer wechseln am Rechner und am Handy, die gesperrte Sitzung, das Bereitstellen der Dateien.
# Grundlage: Login (b2.py) und CompactLock (b8.py).
# Vom Inhaber freigegeben am 25.12.2026.
from gen import *
from b1 import files_window, terminal_window, desk_icons
from b2 import user
from b8 import statusbar, gesturebar, screen, home_body, apptitle, PW, PH

W, H = 360, 225       # weit (Desktop 1440 × 900)
board = boards_of(22)


def named(*apps):
    """The open apps, one line each: symbol and name."""
    line = lambda icon, name: f'<li style="display: flex; align-items: center; gap: {s3}"><span style="display: inline-flex; color: {t.mute}">{ic(icon)}</span><span>{tx(name)}</span></li>'
    return f'<ul style="display: flex; flex-direction: column; gap: {s2}">{"".join(line(*a) for a in apps)}</ul>'


def centred(label, inner):
    return f'<main aria-label="{label}" style="position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: {s5}">{inner}</main>'


def brand():
    return f'<div style="display: flex; align-items: center; gap: {s3}">{mark()}<span style="font-family: {FF_TITLE}; font-size: {f24}; font-weight: {w7}">Ultar OS</span></div>'


def avatar(size=None):
    side = size or s7
    return f'<span style="width: {side}; height: {side}; border-radius: {r_round}; background: {t.raised}; border: {HAIR} solid {t.ctl}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center">{ic("user")}</span>'


def corner_tools():
    """Input language, accessibility and power, as on the board Login."""
    return (f'<div style="position: absolute; bottom: {s5}; inset-inline: {s5}; display: flex; justify-content: flex-end; gap: {s2}">{kbd_button()}'
            + ibtn(L('تسهيلات الاستخدام', 'Accessibility'), 'access', 'login.access') + ibtn(L('خيارات الطاقة', 'Power options'), 'power', 'qs.power') + '</div>')


def password(label, shown, name, width):
    show = ibtn(L('إظهار كلمة المرور', 'Show password'), 'eye', 'login.show')
    return f'<div style="width: {width}; display: flex; align-items: flex-end; gap: {s2}">{field(label, "login.password", kind="password", value=shown)}{show}</div>'


# ---------- Rechner ----------
@board('1.6')
def LeaveSession():
    begin_('LeaveSession')
    ask = dialog('تبديل المستخدم؟', 'ستُغلق هذه التطبيقات. التطبيق الذي فيه عمل غير محفوظ يسأل أولاً.',
                 button('إلغاء', 'desk.leave.cancel') + button('تبديل المستخدم', 'desk.leave.confirm', 'primary'), width=110,
                 live=named(('folder', 'الملفات'), ('terminal', 'الطرفية')), above_bar=True)
    done_('Ultar OS – سطح المكتب', W, H, ask + files_window(88, 18) + terminal_window(40, 132) + desk_icons(6) + bottombar(running=(('files', 1), ('terminal', 1)), active='files'),
          'Desktop · dunkel · Arabisch: „Abmelden“ und „Benutzer wechseln“ (Menü Ein/Aus) beenden die Apps – die Frage nennt die offenen; ohne offene App entfällt sie. „Abbrechen“ hat den Fokus')


@board('1.6')
def LockedOthers():
    begin_('LockedOthers', 'light', False)
    who = f'<div style="display: flex; flex-direction: column; align-items: center; gap: {s2}">{avatar()}<span style="font-size: {f16}; font-weight: {w6}">Anas</span>{sub("Others sign in after Anas has signed out.")}</div>'
    done_('Ultar OS – Sign in', W, H, centred('Sign in', brand() + who + password('Password of Anas', '', 'Anas', g(84)) + button('Sign in', 'login.submit', 'primary') + button('Use PIN', 'login.method', 'quiet')) + corner_tools(),
          'Anmeldebildschirm · hell · Englisch: die gesperrte Sitzung gehört Anas; andere Konten werden nicht angeboten, eine Zeile sagt warum')


@board('1.6')
def LoginOpening():
    begin_('LoginOpening')
    people = radiogroup('المستخدمون', user('أنس', False) + user('ليلى', True) + user('سامر', False))
    done_('Ultar OS – تسجيل الدخول', W, H, centred('تسجيل الدخول', brand() + people + password('كلمة مرور ليلى', '••••••••', 'ليلى', g(84)) + button('تسجيل الدخول', 'login.submit', 'primary', state='loading')
          + sub('يجري تجهيز الملفات …')) + corner_tools(),
          'Anmeldebildschirm · dunkel · Arabisch: nach dem Abmelden stehen alle Konten da; erst wenn Dateien und App-Daten der neuen Person liegen, geht der Schirm auf – misslingt das, bleibt er mit dem Grund stehen')


@board('1.6')
def LoginByName():
    begin_('LoginByName', 'light', True)
    name = f'<div style="width: {g(84)}">{field("اسم المستخدم", "login.name", value="ليلى")}</div>'
    done_('Ultar OS – تسجيل الدخول', W, H, centred('تسجيل الدخول', brand() + name + password('كلمة المرور', '', '', g(84)) + button('تسجيل الدخول', 'login.submit', 'primary') + button('استخدام الرمز PIN', 'login.method', 'quiet')) + corner_tools(),
          'Anmeldebildschirm · hell · Arabisch: sind die Konten nicht gelistet (Einstellung „Benutzer bei der Anmeldung zeigen“ aus), tippt man den Namen; „PIN“ steht immer da und verrät nichts')


# ---------- Handy ----------
@board('1.6')
def CompactSignOut():
    begin_('CompactSignOut')
    stack = f'<div style="flex: 1; display: flex; flex-direction: column; gap: {s2}">{button("تسجيل الخروج", "mobile.power.signout", "primary", height=touch)}{button("إلغاء", "mobile.power.cancel", "quiet", height=touch)}</div>'
    ask = dialog('تسجيل الخروج؟', 'ستُغلق هذه التطبيقات. التطبيق الذي فيه عمل غير محفوظ يسأل أولاً.', stack, width=PW - 12, live=named(('browser', 'المتصفح'), ('editor', 'محرر النصوص')))
    done_('Ultar OS – الهاتف: تسجيل الخروج', PW, PH, ask + statusbar() + screen(home_body()) + gesturebar(),
          'Kompakt · dunkel · Arabisch: „Abmelden“ im Menü Ein/Aus (nur, wenn noch jemand ein Konto hat) nennt die offenen Apps und fragt')


@board('1.6')
def CompactLeaving():
    begin_('CompactLeaving')
    said = f'<span style="font-weight: {w6}">{tx("ما زال «محرر النصوص» مفتوحاً")}</span>'
    both = f'<div style="display: flex; gap: {s2}">{button("البقاء", "mobile.leaving.stay", "quiet", height=touch)}{button("تسجيل الخروج على أي حال", "mobile.leaving.anyway", grow=True, height=touch)}</div>'
    strip = f'<section aria-label="تسجيل الخروج ينتظر" style="position: absolute; top: {s6}; inset-inline: {s2}; z-index: 9; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; padding: {s2} {s3}; display: flex; flex-direction: column; gap: {s2}">{said}{both}</section>'
    choices = f'<div style="flex: 1; display: flex; flex-direction: column; gap: {s2}">{button("حفظ", "editor.closing", "primary", height=touch)}{button("عدم الحفظ", "editor.closing", height=touch)}{button("إلغاء", "editor.closing", "quiet", height=touch)}</div>'
    ask = dialog('حفظ التغييرات في «notizen.md»؟', 'إن لم تحفظ تضيع التغييرات.', choices, width=PW - 12)
    done_('Ultar OS – الهاتف: تسجيل الخروج ينتظر', PW, PH, strip + ask + statusbar() + screen(apptitle('notizen.md')) + gesturebar(),
          'Kompakt · dunkel · Arabisch: Abmelden, Neustart und Ausschalten warten auf die Apps. Die mit Ungespeichertem kommt nach vorn und fragt selbst, eine nach der anderen; der Streifen sagt, was wartet')


@board('1.6')
def CompactSignIn():
    begin_('CompactSignIn', 'light', False)
    others = f'<div role="group" aria-label="Other people" style="display: flex; flex-wrap: wrap; justify-content: center; gap: {s2}">{button("Anas", "mobile.signin.user", "quiet", icon="user", height=touch)}{button("Samer", "mobile.signin.user", "quiet", icon="user", height=touch)}</div>'
    inner = (f'<div style="align-self: flex-start">{ibtn("Back", "back", "mobile.signin.back", small=False, big=True)}</div>'
             + f'<div style="display: flex; flex-direction: column; align-items: center; gap: {s4}; padding: {s6} {s4}">{avatar(g(16))}<span style="font-family: {FF_TITLE}; font-size: {f20}; font-weight: {w6}">Layla</span>{others}'
             + password('Password of Layla', '••••••', 'Layla', '100%') + f'<div style="align-self: stretch; display: flex">{button("Sign in", "login.submit", "primary", grow=True, height=touch)}</div>'
             + button('Use PIN', 'login.method', 'quiet') + '</div>')
    done_('Ultar OS – Phone: sign in', PW, PH, statusbar(lock=True) + screen(inner, bottom=False),
          'Kompakt · hell · Englisch: nach dem Abmelden wählt man, wer sich anmeldet; an einer gesperrten Sitzung stehen die anderen nicht')
