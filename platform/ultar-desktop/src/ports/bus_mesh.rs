//! The mesh and helper calls of the shell: the switch of the quick settings, "continue on
//! another device", a request to the helper, and the helper's language model.

use super::bus::BusPorts;
use super::services::Answer;
use super::PortError;
use crate::model::services::Call;
use std::time::Duration;
use ultar_bus::messages::mesh::{
    Activity, HandoffSend, OfferCancel, SendOutcome, SetActivity, SetEnabled,
};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Longest wait for the launcher before a handoff (best effort).
const ARM_TIMEOUT: Duration = Duration::from_secs(1);
/// The helper may think (also on another device) and act in several steps.
const HELPER_TIMEOUT: Duration =
    Duration::from_secs(170).saturating_add(ultar_bus::messages::llm::LOAD_TIME);

impl BusPorts {
    fn send(&self, target: &Option<String>) -> Result<SendOutcome, PortError> {
        let send = HandoffSend {
            target: target.clone(),
        };
        // the person asked to hand over: the launcher lets the file the app in front
        // offered go, once (an activity without a file needs none of this)
        let arm = ultar_bus::messages::launcher::FileOfferArm;
        let _ = self.client().call(&arm, ARM_TIMEOUT);
        self.mesh_ask(&send)
    }

    fn mesh_ask<C: ultar_bus::Call>(&self, request: &C) -> Result<C::Reply, PortError> {
        let reply = self.client().call(request, CALL_TIMEOUT);
        reply.map_err(|_| PortError::Unavailable)
    }

    /// `mesh.set_enabled` and `mesh.handoff_send`; before sending, the shell says which app
    /// and title are in front.
    pub(super) fn mesh(&self, call: &Call) -> Result<Answer, PortError> {
        match call {
            Call::SetMesh(enabled) => {
                let enabled = *enabled;
                let done = self.mesh_ask(&SetEnabled { enabled })?.ok;
                Ok(if done { Answer::Done } else { Answer::NotDone })
            }
            Call::MeshSend(target, front) => {
                // the mesh offers what that app reported, or the app as it is
                if let Some((app, title)) = front {
                    let activity = Activity {
                        app: app.clone(),
                        title: title.clone(),
                        uri: None,
                        file: None,
                    };
                    let set = SetActivity {
                        activity: Some(activity),
                        window: None,
                    };
                    self.mesh_ask(&set)?;
                }
                self.send(target).map(Answer::Sent)
            }
            Call::OfferCancel(offer) => {
                let cancel = OfferCancel { offer: *offer };
                let done = self.mesh_ask(&cancel)?.ok;
                Ok(if done { Answer::Done } else { Answer::NotDone })
            }
            Call::ViewStop => {
                let stop = ultar_bus::messages::mesh_view::ViewStop {};
                self.mesh_ask(&stop)?;
                Ok(Answer::Done)
            }
            _ => self.helper(call),
        }
    }

    /// A request to the helper, "Stop", and the answer to what it proposed.
    fn helper(&self, call: &Call) -> Result<Answer, PortError> {
        use ultar_bus::messages::agent::{Ask, AskMode, Cancel};
        use ultar_bus::messages::agent_suggest::SuggestionAnswer;
        let ask = |ask: Ask| {
            let reply = self.client().call(&ask, HELPER_TIMEOUT);
            reply
                .map(Answer::Helper)
                .map_err(|_| PortError::Unavailable)
        };
        match call {
            Call::StopHelper => {
                self.mesh_ask(&Cancel {})?;
                Ok(Answer::Done)
            }
            Call::AnswerSuggestion(id, yes) => {
                let (id, yes) = (*id, *yes);
                let taken = self.mesh_ask(&SuggestionAnswer { id, yes })?.taken;
                Ok(if taken { Answer::Done } else { Answer::NotDone })
            }
            Call::AskHelper(text, mode) => ask(Ask {
                mode: *mode,
                ..Ask::new(text.clone())
            }),
            Call::AskPassage(text, passage) => ask(Ask {
                mode: AskMode::Clip,
                attach: passage.clone(),
                ..Ask::new(text.clone())
            }),
            _ => Ok(Answer::NotDone),
        }
    }

    /// `model.install` and `model.remove` (board HelperModelSheet): the model-pack service
    /// answers when the job started or was refused; it asks the administrator itself.
    pub(super) fn model(&self, call: &Call) -> Result<Answer, PortError> {
        use ultar_bus::messages::model::{Install, Remove};
        let started = match call {
            Call::ModelInstall(id, lang) => self.mesh_ask(&Install {
                id: id.clone(),
                lang: lang.code().to_owned(),
            })?,
            Call::ModelRemove(id, lang) => self.mesh_ask(&Remove {
                id: id.clone(),
                lang: lang.code().to_owned(),
            })?,
            _ => return Ok(Answer::NotDone),
        };
        Ok(if started.ok {
            Answer::Done
        } else {
            Answer::NotDone
        })
    }
}
