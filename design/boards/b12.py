# Camera · the system's question for the microphone at the first video (OFFEN-PLAN 4.1c, decision of the
# owner 21.12.2026; drafted in TAF-1, approved 21.12.2026): CompactCameraMic (phone, dark, Arabic) and
# CameraMic (desktop, light, English). Two answers – "Allow" (kept, taken back in Settings › Apps) and
# "Don't allow: video without sound" – and no "this time". Only bricks of gen.py, only tokens.
# Code: system/services/ultar-audiod/src/mic_apps.rs (asks), platform/ultar-desktop/src/dialog/view.rs and
# platform/ultar-mobile/src/dialog/questions.rs (the two answers), apps/ultar-camera/src/mic.rs (the sound).
from gen import *
from b8 import statusbar, gesturebar, screen, apptitle, PW, PH
from b9 import bottom_sheet, big, system_line, lead
W, H = 360, 225

def main_(inner):
    return f'<main style="flex: 1; min-width: 0; padding: {s5} {s6}; box-sizing: border-box; overflow: hidden; display: flex; flex-direction: column; gap: {s4}">{inner}</main>'
def cam_modes(active):
    return radiogroup(L('فيمَ تُستخدم الكاميرا', 'What the camera is for'), ''.join(
        f'<button role="radio" aria-checked="{"true" if k == active else "false"}"{act("camera.mode", n)}{"" if k == active else " tabindex=\"-1\""} style="height: {tgt}; padding: 0 {s3}; border-radius: {r_round}; background: {t.hover if k == active else "transparent"}; font-weight: {w6 if k == active else w4}">{tx(n)}</button>'
        for k, n in (('photo', L('صورة', 'Photo')), ('video', L('فيديو', 'Video')), ('doc', L('مستند', 'Document')))))
def viewfinder():
    return f'<div aria-hidden="true" style="flex: 1; min-height: 0; border-radius: {r_card}; background: {t.raised}; border: {HAIR} solid {t.line}; display: flex; align-items: center; justify-content: center; color: {t.mute}">{ic("video")}</div>'
def rec_button():
    lab = L('بدء تسجيل الفيديو', 'Start recording')
    return f'<button{act("camera.record", lab)} aria-label="{lab}" style="width: {g(16)}; height: {g(16)}; border-radius: {r_round}; border: {RING} solid {t.text}; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center"><span style="width: {g(10)}; height: {g(10)}; border-radius: {r_round}; background: {t.danger}"></span></button>'

begin('CompactCameraMic.dc.html')
cam = (f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center; padding: {s2} 0">{rec_button()}</div>')
ask = bottom_sheet('السماح للكاميرا باستخدام الميكروفون؟', f'<div style="display: flex; align-items: center; gap: {s3}">{lead("mic")}<div style="flex: 1">{h2("السماح للكاميرا باستخدام الميكروفون؟", f20)}</div></div>'
                   + sub('تسجيل الصوت مع الفيديو. يظهر مؤشّر الميكروفون في شريط الحالة ما دام التسجيل جارياً.')
                   + system_line('سؤال من النظام · يمكنك تغيير ذلك في الإعدادات › التطبيقات')
                   + big('السماح', 'perm.allow', 'primary', icon='mic') + big('عدم السماح', 'perm.deny', name='عدم السماح: فيديو بلا صوت'))
out('الهاتف – الكاميرا والميكروفون', PW, PH, statusbar() + screen(apptitle('الكاميرا') + cam) + gesturebar() + ask,
    'Kamera · kompakt · dunkel · Arabisch: Systemfrage beim ersten Video „Mikrofon erlauben?“ (4.1c, Entscheidung 21.12.), Ablehnen = Video ohne Ton', 12)

begin('CameraMic.dc.html', 'light', False)
cam2 = main_(f'<div style="display: flex; justify-content: center">{cam_modes("video")}</div>' + viewfinder() + f'<div style="display: flex; justify-content: center">{rec_button()}</div>')
q = dialog('Allow Camera to use the microphone?', 'Record sound with the video. The microphone indicator shows in the bar while recording.',
           button('Don\'t allow', 'perm.deny', name='Don\'t allow: video without sound') + button('Allow', 'perm.allow', 'primary', icon='mic'),
           live=f'<div style="display: flex; align-items: center; gap: {s2}; font-size: {f12}; color: {t.mute}">{ic("lock", True)}<span>Question of the system · change it later in Settings › Apps</span></div>')
out('Camera – microphone', W, H, appwindow('Camera', cam2, overlay=q), 'Kamera · Desktop · hell · Englisch: dieselbe Systemfrage als Dialog des Systems (4.1c)', 12)
