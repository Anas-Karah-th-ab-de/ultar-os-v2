//! The phone's system dialogs on the bus: they offer `sysdialog` (permission,
//! authenticate, bt_pair, handoff – the same contract as the desktop's `ultar-sysdialog`),
//! follow the settings service's pending display changes and the Bluetooth service's
//! pairing, ask the authentication service and answer each call.

use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::agent_memory::{AskForget, ForgetReply};
use ultar_bus::messages::auth::{self, Method, Outcome, Secret, UserInfo};
use ultar_bus::messages::bluetooth::{BluetoothState, PairConfirm, PairConfirmReply, PairPhase};
use ultar_bus::messages::docsign::{AskDocSign, DocSignReply};
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_bus::messages::print::{AskPrint, PrintAnswer};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{
    Changed, Confirm, PendingConfirmation, PendingResolved, Revert, Set,
};
use ultar_bus::messages::sysdialog::{
    AskConsent, AskOwner, AskPermission, Authenticate, Decision, PermissionReply,
};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DrivePassword};
use ultar_bus::{Client, ClientOptions, IncomingRequest, TypedSubscription};
use ultar_dialog_core::offer::{waiting_changes, Offer};
use ultar_dialog_core::{Answer, Question};

/// How long one call may take.
const CALL: Duration = Duration::from_secs(3);
/// `auth.verify` may take longer (the hash is slow on purpose).
const VERIFY: Duration = Duration::from_secs(10);

/// What came from the bus in one turn.
#[derive(Default)]
pub struct Incoming {
    /// New questions, with the call to answer (none for "keep?").
    pub questions: Vec<(Question, Option<IncomingRequest>)>,
    /// Display changes the settings service resolved itself.
    pub resolved: Vec<String>,
    /// The Bluetooth service's pairing is no longer running.
    pub pairing_over: bool,
    /// Who came in front, one after another (`None`: nobody).
    pub persons: Vec<Option<String>>,
    /// What the drive service told of the drives last.
    pub drives: Option<VolumesState>,
}

/// The dialog program's bus connection.
pub struct DialogLink {
    client: Client,
    /// The name on the bus; the program ends when nobody needs it ([`Offer::ends`]).
    offer: Offer,
    pending: Option<TypedSubscription<PendingConfirmation>>,
    resolved: Option<TypedSubscription<PendingResolved>>,
    bluetooth: Option<TypedSubscription<BluetoothState>>,
    /// `settings.changed`: the dialogs follow the person's look (`ultar-look`).
    changed: Option<TypedSubscription<Changed>>,
    /// `session.state`: who is in front.
    session: Option<TypedSubscription<SessionState>>,
    /// `volumes.state`: what the drive is called that a question names.
    drives: Option<TypedSubscription<VolumesState>>,
}

impl std::fmt::Debug for DialogLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogLink").finish_non_exhaustive()
    }
}

impl DialogLink {
    /// Connects and offers `sysdialog`; `None` without a bus.
    pub fn connect(path: &Path, name: &str) -> Option<DialogLink> {
        let client = Client::connect(path, ClientOptions::named(name)).ok()?;
        // the topics first, then the name (see `ultar_dialog_core::offer`)
        let (pending, resolved) = (client.subscribe().ok(), client.subscribe().ok());
        let (bluetooth, changed) = (client.subscribe().ok(), client.subscribe().ok());
        let (session, drives) = (client.subscribe().ok(), client.subscribe().ok());
        Some(DialogLink {
            pending,
            resolved,
            bluetooth,
            changed,
            session,
            drives,
            offer: Offer::new(&client),
            client,
        })
    }

    /// The display changes that wait for "keep?" already (at the start).
    pub fn waiting(&self) -> Vec<Question> {
        waiting_changes(&self.client)
    }

    /// Whether the program ends now, `busy` or not.
    pub fn ends(&mut self, busy: bool) -> bool {
        self.offer.ends(busy)
    }

    /// Takes what arrived; methods it does not know are refused.
    pub fn poll(&mut self) -> Incoming {
        let mut out = Incoming::default();
        while let Some(request) = self.offer.next_question() {
            match decode(&request) {
                Some(question) => out.questions.push((question, Some(request))),
                None => {
                    let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
                }
            }
        }
        while let Some(Ok(Some(p))) = self.pending.as_ref().map(|s| s.try_recv()) {
            if p.key.starts_with("display.") {
                let keep = Question::Keep {
                    key: p.key,
                    value: p.value,
                };
                out.questions.push((keep, None));
            }
        }
        while let Some(Ok(Some(r))) = self.resolved.as_ref().map(|s| s.try_recv()) {
            out.resolved.push(r.key);
        }
        while let Some(Ok(Some(state))) = self.session.as_ref().map(|s| s.try_recv()) {
            out.persons.push(state.user);
        }
        while let Some(Ok(Some(told))) = self.drives.as_ref().map(|s| s.try_recv()) {
            out.drives = Some(told);
        }
        while let Some(Ok(Some(b))) = self.bluetooth.as_ref().map(|s| s.try_recv()) {
            out.pairing_over |= !b.pairing.is_some_and(|p| p.phase == PairPhase::Running);
        }
        out
    }

    /// Reads the look once (start).
    pub fn read_look(&self, look: &mut super::look::Follow) {
        look.read(&self.client);
    }

    /// Follows the look; `true` when it changed.
    pub fn poll_look(&self, look: &mut super::look::Follow) -> bool {
        look.poll(&self.changed)
    }

    /// The administrator (the first account with the right), if the service answers.
    pub fn admin(&self) -> Option<UserInfo> {
        let reply = self.client.call(&auth::Users {}, CALL).ok()?;
        reply.users.into_iter().find(|u| u.admin)
    }

    /// The account of the person `in_front`, if the service answers.
    pub fn owner(&self, in_front: Option<&str>) -> Option<UserInfo> {
        let reply = self.client.call(&auth::Users {}, CALL).ok()?;
        ultar_dialog_core::owner_of(reply.users, in_front)
    }

    /// One check off the loop over the same connection (the hash takes its time).
    pub fn verifier(&self) -> impl FnOnce(String, Method, Secret) -> Option<Outcome> + Send {
        let client = self.client.clone();
        move |user, method, secret| {
            let request = auth::Verify {
                user,
                method,
                secret,
            };
            client.call(&request, VERIFY).ok().map(|r| r.outcome)
        }
    }

    /// `settings.confirm` of a display change.
    pub fn confirm(&self, key: &str) {
        let key = Some(key.to_owned());
        let _ = self.client.call(&Confirm { key }, CALL);
    }

    /// `settings.revert` of a display change.
    pub fn revert(&self, key: &str) {
        let key = Some(key.to_owned());
        let _ = self.client.call(&Revert { key }, CALL);
    }

    /// Sets the provisional value again (the settings service's timer restarts).
    pub fn set(&self, key: &str, value: ultar_bus::messages::settings::SettingValue) {
        let key = key.to_owned();
        let _ = self.client.call(&Set { key, value }, CALL);
    }
}

/// The question a call asks; `None` for another method.
fn decode(request: &IncomingRequest) -> Option<Question> {
    let caller = request.caller();
    if let Ok(p) = request.decode::<AskPermission>() {
        Some(Question::Permission(ultar_dialog_core::permission_from(
            p, caller,
        )))
    } else if let Ok(p) = request.decode::<PairConfirm>() {
        Some(Question::BtPair(p))
    } else if let Ok(p) = request.decode::<AskHandoff>() {
        Some(Question::Handoff(p))
    } else if let Ok(p) = request.decode::<AskDocSign>() {
        Some(Question::DocSign(p))
    } else if let Ok(p) = request.decode::<AskPrint>() {
        Some(Question::Print(p))
    } else if let Ok(p) = request.decode::<AskForget>() {
        // only Settings asks this (bus policy); anyone else is refused here as well
        ultar_dialog_core::may_ask_forget(caller).then_some(Question::Forget(p))
    } else if let Ok(a) = request.decode::<AskConsent>() {
        // only the helper asks this; the actions of anyone else need an administrator
        ultar_dialog_core::may_ask_consent(caller).then_some(Question::Consent(a))
    } else if let Ok(a) = request.decode::<AskOwner>() {
        // only voice control doubts who is there
        ultar_dialog_core::may_ask_owner(caller).then_some(Question::Owner(a))
    } else if let Ok(p) = request.decode::<AskDrivePassword>() {
        // the same for a drive's password: the drive service alone
        (caller == ultar_dialog_core::DRIVE_SERVICE).then_some(Question::DrivePassword(p))
    } else if let Ok(a) = request.decode::<Authenticate>() {
        Some(Question::Authenticate(
            ultar_dialog_core::authenticate_from(a, caller),
        ))
    } else {
        None
    }
}

/// Answers `call` with `answer` in the reply type of its method.
pub fn reply(call: IncomingRequest, answer: Answer) {
    let _ = match answer {
        Answer::Permission(decision) => call.reply(&PermissionReply { decision }),
        Answer::Authenticate(reply) => call.reply(&reply),
        Answer::Keep(_) | Answer::Consent(_) => call.reply(&PermissionReply {
            decision: Decision::Deny,
        }),
        Answer::BtPair(accept) => call.reply(&PairConfirmReply {
            accept,
            passkey: None,
        }),
        Answer::BtPasskey(n) => call.reply(&PairConfirmReply {
            accept: true,
            passkey: Some(n),
        }),
        Answer::Handoff(decision) => call.reply(&decision),
        Answer::DocSign(accept) => call.reply(&DocSignReply { accept }),
        Answer::Print(accept) => call.reply(&PrintAnswer { accept }),
        Answer::Forget(forget) => call.reply(&ForgetReply { forget }),
        Answer::DrivePassword(password) => call.reply(&DrivePassword { password }),
    };
}
