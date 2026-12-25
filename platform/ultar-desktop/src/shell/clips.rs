//! The clipboard's history (Super+V, OFFEN-PLAN 11.14): what its sheet does. The entries and
//! their bounds are the model's ([`crate::model::clips`]); the compositor's side – reading a
//! copy, offering one again, having it pasted – runs in the app (`app/desktop/clips.rs`).

use super::{Effect, Outcome, Shell};
use crate::model::clips::{Content, SETTING};
use crate::model::Open;
use crate::view::Target;
use ultar_bus::messages::settings::SettingValue;
use ultar_ui::event::{ActionKind, Key};

/// A copy arrived; an open sheet shows it.
pub(super) fn copied(s: &mut Shell, content: Content) -> Outcome {
    let now = s.clock.now_ms();
    s.d.overview.clips.add(content, now);
    if s.d.open == Open::Clips {
        return Outcome::surfaces();
    }
    Outcome::none()
}

/// The clicks of the sheet.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    if s.d.open != Open::Clips || *kind != ActionKind::Activated {
        return None;
    }
    let kept = |s: &Shell, id: u32| s.d.overview.clips.get(id).is_some_and(|c| c.pinned);
    Some(match *target {
        Target::Clip(id) => {
            s.d.overview.clips.get(id)?;
            s.d.open = Open::None;
            Outcome::effect_and_close(Effect::PasteClip(id))
        }
        Target::ClipPin(id) => {
            let on = !kept(s, id);
            if !s.d.overview.clips.pin(id, on) {
                return Some(say(s, "desk.clips.full"));
            }
            changed(true)
        }
        Target::ClipForget(id) => {
            let pinned = kept(s, id);
            s.d.overview.clips.remove(id);
            changed(pinned)
        }
        Target::ClipsClear => {
            s.d.overview.clips.clear();
            changed(false)
        }
        Target::ClipsOn => {
            let on = SettingValue::Flag(true);
            Outcome::effect(Effect::Setting(SETTING.into(), on))
        }
        _ => return None,
    })
}

/// The list changed; with a pinned entry touched the kept file follows.
fn changed(pinned: bool) -> Outcome {
    let mut out = Outcome::surfaces();
    out.effects.extend(pinned.then_some(Effect::KeepClips));
    out
}

fn say(s: &mut Shell, key: &str) -> Outcome {
    let now = s.clock.now_ms();
    s.d.notes.post_notice("org.ultar.shell", key, now);
    Outcome::surfaces()
}

/// Delete on an entry that has the keys forgets it, as its button does.
pub(super) fn on_key(s: &mut Shell, key: &Key, focused: Option<&Target>) -> Option<Outcome> {
    match (s.d.open, key, focused) {
        (Open::Clips, Key::Delete, Some(Target::Clip(id))) => {
            on_popup(s, &Target::ClipForget(*id), &ActionKind::Activated)
        }
        _ => None,
    }
}
