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
            Call::StopHelper => {
                let stop = ultar_bus::messages::agent::Cancel {};
                let reply = self.client().call(&stop, crate::ports::bus::CALL_TIMEOUT);
                reply
                    .map(|_| Answer::Done)
                    .map_err(|_| PortError::Unavailable)
            }
            Call::AnswerSuggestion(id, yes) => {
                let answer = ultar_bus::messages::agent_suggest::SuggestionAnswer {
                    id: *id,
                    yes: *yes,
                };
                let reply = self.client().call(&answer, crate::ports::bus::CALL_TIMEOUT);
                let taken = reply.map_err(|_| PortError::Unavailable)?.taken;
                Ok(if taken { Answer::Done } else { Answer::NotDone })
            }
            Call::AskHelper(text, _) | Call::AskPassage(text, _) => {
                let mut ask = ultar_bus::messages::agent::Ask::new(text.clone());
                match call {
                    Call::AskHelper(_, mode) => ask.mode = *mode,
                    Call::AskPassage(_, passage) => {
                        ask.mode = ultar_bus::messages::agent::AskMode::Clip;
                        ask.attach.clone_from(passage);
                    }
                    _ => {}
                }
                let reply = self.client().call(&ask, HELPER_TIMEOUT);
                reply
                    .map(Answer::Helper)
                    .map_err(|_| PortError::Unavailable)
            }
            _ => Ok(Answer::NotDone),
        }
    }

    /// `model.install` and `model.remove` (board HelperModelSheet): the model-pack service
    /// answers when the job started or was refused; it asks the administrator itself.
    pub(super) fn model(&self, call: &Call) -> Result<Answer, PortError> {
        use ultar_bus::messages::model::{Install, Remove};
        let started = match call {
            Call::ModelInstall(id) => self.mesh_ask(&Install { id: id.clone() })?,
            Call::ModelRemove(id) => self.mesh_ask(&Remove { id: id.clone() })?,
            _ => return Ok(Answer::NotDone),
        };
        Ok(if started.ok {
            Answer::Done
        } else {
            Answer::NotDone
        })
    }
}
