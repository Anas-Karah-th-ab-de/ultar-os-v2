//! Signing out, restarting and switching off end the person's apps. Nothing typed is lost without a
//! word: every app is asked to close first, as by its own button. One with unsaved work asks its own
//! question; on a phone that window may lie behind another, so the person is brought to each app
//! that stays, one after the other. What was asked for happens as soon as the last one is gone. A
//! strip says what waits, with "Stay" and "anyway" (the desktop: `ultar-desktop`, `model/leave.rs`).

use crate::app::Effect;
use crate::click::Click;
use crate::model::session::{self, Ending, Waiting};
use crate::model::{Mobile, Screen, WinAction, Window};

/// How long the apps get to close by themselves before the person is brought to one that stays.
pub const CLOSE_MS: u64 = 700;

/// The power menu's clicks that end something, and the strip's.
pub(crate) fn owns(click: &Click) -> bool {
    matches!(
        click,
        Click::SignOut | Click::PowerRestart | Click::PowerOff | Click::Stay | Click::Anyway
    )
}

/// Carries out one of [`owns`].
pub(crate) fn click(m: &mut Mobile, click: Click, effects: &mut Vec<Effect>) {
    match click {
        Click::SignOut if !session::sign_out(m) => {}
        Click::SignOut => effects.extend(end(m, Ending::SignOut)),
        Click::PowerRestart => effects.extend(end(m, Ending::Restart)),
        Click::PowerOff => effects.extend(end(m, Ending::PowerOff)),
        Click::Anyway => {
            let waiting = m.status.session.waiting.take();
            effects.extend(waiting.map(|w| now(w.ending)));
        }
        _ => m.status.session.waiting = None,
    }
}

fn now(ending: Ending) -> Effect {
    match ending {
        Ending::SignOut => Effect::SignOut,
        Ending::Restart => Effect::Restart,
        Ending::PowerOff => Effect::PowerOff,
    }
}

/// `ending` was asked for: it happens now, or once the open windows closed. The same again asks the
/// apps again.
fn end(m: &mut Mobile, ending: Ending) -> Vec<Effect> {
    m.power_menu = false;
    m.status.session.waiting = None;
    let asked: Vec<u32> = m.windows.iter().map(|w| w.id).collect();
    if asked.is_empty() {
        return vec![now(ending)];
    }
    // the shell's page goes: what the apps ask is seen
    m.go(Screen::Home);
    let close = |id: &u32| Effect::Window(*id, WinAction::Close);
    let effects = asked.iter().map(close).collect();
    m.status.session.waiting = Some(Waiting {
        ending,
        since_ms: m.now_ms,
        asked,
        shown: None,
    });
    effects
}

/// The ending that waits and the app the person was brought to, while that one is open.
pub fn shown(m: &Mobile) -> Option<(Ending, &Window)> {
    let waiting = m.status.session.waiting.as_ref()?;
    let window = m.windows.iter().find(|w| Some(w.id) == waiting.shown)?;
    Some((waiting.ending, window))
}

/// One look at what waits: brings the person to the next app that stays, or lets it happen when
/// none is left.
pub fn look(m: &mut Mobile) -> Vec<Effect> {
    let Some(waiting) = &mut m.status.session.waiting else {
        return Vec::new();
    };
    let Some(top) = m.windows.last().map(|w| w.id) else {
        let ending = waiting.ending;
        m.status.session.waiting = None;
        return vec![now(ending)];
    };
    let open = |id: u32| m.windows.iter().any(|w| w.id == id);
    if waiting.shown.is_some_and(open) || m.now_ms.saturating_sub(waiting.since_ms) < CLOSE_MS {
        return Vec::new();
    }
    waiting.shown = Some(top);
    let mut effects = vec![Effect::Window(top, WinAction::Activate)];
    if !waiting.asked.contains(&top) {
        // it opened meanwhile
        waiting.asked.push(top);
        effects.push(Effect::Window(top, WinAction::Close));
    }
    effects
}
