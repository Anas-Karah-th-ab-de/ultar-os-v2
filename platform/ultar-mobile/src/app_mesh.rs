//! The clicks of the sheets over the home screen: continuing an app on another device (board
//! CompactMeshSend) and the helper's sheet with the model card (board CompactHelperModel).

use crate::app::Effect;
use crate::click::Click;
use crate::model::mesh::Act;
use crate::model::quick::Toggle;
use crate::model::{Mobile, Screen};

/// `true` for the clicks of the device choice and its notice.
pub fn owns(click: &Click) -> bool {
    matches!(
        click,
        Click::ToggleMore(Toggle::Mesh)
            | Click::MeshSend(_)
            | Click::MeshChoose(_)
            | Click::MeshConfirm
            | Click::MeshCancel
            | Click::MeshBack
            | Click::MeshOfferCancel
            | Click::MeshRetry
            | Click::MeshOpen
            | Click::MeshNoticeClose
    )
}

/// The device mesh clicks: send the app in front or a recent one, choose a device, confirm.
pub fn click(m: &mut Mobile, click: Click, effects: &mut Vec<Effect>) {
    match click {
        Click::ToggleMore(Toggle::Mesh) => match m
            .front()
            .map(|w| w.app.clone())
            .or_else(|| m.recents.first().cloned())
        {
            Some(app) if m.mesh.can_send() => effects.push(Effect::MeshSend { app, device: None }),
            _ => {}
        },
        Click::MeshSend(app) => {
            if m.mesh.can_send() {
                effects.push(Effect::MeshSend { app, device: None });
            }
        }
        Click::MeshChoose(i) => {
            if let Some(c) = m.mesh.choice.as_mut() {
                c.chosen = i.min(c.targets.len().saturating_sub(1));
            }
        }
        Click::MeshConfirm => {
            if let Some(c) = m.mesh.choice.take() {
                let device = c.targets.get(c.chosen).map(|t| t.device.clone());
                effects.push(Effect::MeshSend { app: c.app, device });
            }
            m.go(Screen::Home);
        }
        Click::MeshCancel | Click::MeshBack => m.go(Screen::Home),
        Click::MeshOfferCancel => {
            if let Some(Act::Cancel(offer)) = m.mesh.take_act() {
                effects.push(Effect::MeshCancel(offer));
            }
        }
        Click::MeshRetry => {
            if let (Some(Act::Retry), Some((app, device))) =
                (m.mesh.take_act(), m.mesh.last.clone())
            {
                effects.push(Effect::MeshSend { app, device });
            }
        }
        Click::MeshOpen => {
            if let Some(Act::Open(uri)) = m.mesh.take_act() {
                effects.push(Effect::Open(uri));
            }
        }
        Click::MeshNoticeClose => m.mesh.notice = None,
        _ => {}
    }
}

/// The helper's sheet (board CompactHelperModel): voice search opens it while the helper has no
/// model of its own; choose a size, install, later. `None` for every other click.
pub fn assistant(m: &mut Mobile, click: &Click, effects: &mut Vec<Effect>) -> Option<bool> {
    let card = &mut m.status.assistant;
    Some(match click {
        Click::Voice if card.wanted() => {
            m.go(Screen::Helper);
            true
        }
        Click::ModelTier(i) => card.choose(*i),
        Click::ModelInstall => {
            if let Some(p) = card.choice().filter(|_| !card.busy()) {
                effects.push(Effect::ModelInstall(p.id.clone()));
            }
            false
        }
        Click::AskSend => {
            let q = &mut card.question;
            if q.section.is_some() && !q.sent {
                q.sent = true;
                effects.push(Effect::AskHelper(q.text.clone()));
            }
            true
        }
        Click::ModelLater => {
            card.later = true;
            m.go(Screen::Home);
            true
        }
        _ => return None,
    })
}
