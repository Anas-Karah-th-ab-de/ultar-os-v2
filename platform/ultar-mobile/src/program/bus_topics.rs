//! The topics of the phone shell beside its own: the device mesh (state, an offer's progress, a
//! file that arrived), the helper's model packs (`model.state`, board CompactHelperModel), the
//! handbook's question about a section (`shell.ask_about`, board CompactManual), and whose
//! session this is (`session.state`, `account.users`). And what the signs are built from.

use crate::model::assistant::Question;
use crate::model::signs::Signs;
use crate::model::{Mobile, Screen};
use ultar_bus::messages::account_local::{LocalUsers, RemovedAccounts, UserKind};
use ultar_bus::messages::agent::Answer;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::mesh;
use ultar_bus::messages::mesh_received::FileReceived;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::model::ModelState;
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::session::{self, SessionState};
use ultar_bus::messages::shell::AskAbout;
use ultar_bus::{Client, Topic, TypedSubscription};
use ultar_i18n::{Arg, Translator};

/// The mesh and the model packs.
pub struct Others {
    mesh: Option<TypedSubscription<mesh::MeshState>>,
    progress: Option<TypedSubscription<mesh::HandoffProgress>>,
    received: Option<TypedSubscription<FileReceived>>,
    models: Option<TypedSubscription<ModelState>>,
    about: Option<TypedSubscription<AskAbout>>,
    helper: super::bus_helper::HelperTopics,
    session: Option<TypedSubscription<SessionState>>,
    accounts: Option<TypedSubscription<LocalUsers>>,
    removed: Option<TypedSubscription<RemovedAccounts>>,
}

fn next<T: Topic>(sub: &Option<TypedSubscription<T>>) -> Option<T> {
    sub.as_ref()?.try_recv().ok().flatten()
}

/// What the signs are built from (system services only, rule R8).
pub struct SignTopics {
    mic: Option<TypedSubscription<MicState>>,
    camera: Option<TypedSubscription<CameraUse>>,
    view: Option<TypedSubscription<ViewState>>,
    facts: Option<TypedSubscription<SecurityFacts>>,
}

impl SignTopics {
    /// Subscribes to each topic.
    pub fn subscribe(client: &Client) -> SignTopics {
        SignTopics {
            mic: client.subscribe().ok(),
            camera: client.subscribe().ok(),
            view: client.subscribe().ok(),
            facts: client.subscribe().ok(),
        }
    }

    /// Takes what arrived; `true` when something did.
    pub fn poll(&self, signs: &mut Signs) -> bool {
        let mut any = false;
        while let Some(m) = next(&self.mic) {
            signs.mic = m;
            any = true;
        }
        while let Some(c) = next(&self.camera) {
            signs.set_camera(c);
            any = true;
        }
        while let Some(v) = next(&self.view) {
            signs.view = v;
            any = true;
        }
        while let Some(f) = next(&self.facts) {
            signs.facts = Some(f);
            any = true;
        }
        any
    }
}

impl Others {
    /// Subscribes to each topic.
    pub fn subscribe(client: &Client) -> Others {
        Others {
            mesh: client.subscribe().ok(),
            progress: client.subscribe().ok(),
            received: client.subscribe().ok(),
            models: client.subscribe().ok(),
            about: client.subscribe().ok(),
            helper: super::bus_helper::HelperTopics::subscribe(client),
            session: client.subscribe().ok(),
            accounts: client.subscribe().ok(),
            removed: client.subscribe().ok(),
        }
    }

    /// The accounts that were removed, when the account service said it anew: what the shell
    /// keeps for them goes.
    pub fn removed(&self) -> Vec<String> {
        next(&self.removed).map_or_else(Vec::new, |accounts| accounts.names)
    }

    /// Takes what arrived; `true` when the model changed.
    pub fn poll(&self, m: &mut Mobile, tr: &Translator) -> bool {
        let mut changed = false;
        while let Some(state) = next(&self.mesh) {
            m.hardware.mesh = true;
            m.mesh.state = Some(state);
            changed = true;
        }
        while let Some(p) = next(&self.progress) {
            m.mesh.progress(&p, m.now_ms);
            changed = true;
        }
        while let Some(f) = next(&self.received) {
            m.mesh.received(f.uri, m.now_ms);
            changed = true;
        }
        while let Some(state) = next(&self.models) {
            m.status.assistant.set(state);
            changed = true;
        }
        while let Some(a) = next(&self.about) {
            changed |= ask_about(m, a, tr);
        }
        while let Some(state) = next(&self.session) {
            m.status.session.front = Some(state.user);
            changed = true;
        }
        while let Some(list) = next(&self.accounts) {
            m.status.session.accounts = list.users.len();
            let admins = list
                .users
                .iter()
                .filter(|u| u.kind == UserKind::Administrator);
            m.status.session.first = admins.min_by_key(|u| u.uid).map(|u| u.name.clone());
            changed = true;
        }
        changed | self.helper.poll(m, tr)
    }
}

/// The handbook asks about a section: only an id of the handbook's shape opens the helper's
/// sheet with the question in the shell's own words – nothing is sent until the person taps.
pub fn ask_about(m: &mut Mobile, about: AskAbout, tr: &Translator) -> bool {
    if !about.is_valid() {
        return false;
    }
    let text = tr.t_args(ASK_ABOUT, &[("section", Arg::Str(&about.section))]);
    m.status.assistant.question = Question::about(about.section, text);
    m.go(Screen::Helper);
    true
}

/// The question's words (`section`: the id as data).
pub const ASK_ABOUT: &str = "mobile.helper.ask_about";

/// How long the helper may think about a request of this phone, and its model load before.
pub const HELPER: std::time::Duration =
    std::time::Duration::from_secs(120).saturating_add(ultar_bus::messages::llm::LOAD_TIME);

/// Sends a request to the helper off the loop (a model thinks for seconds); `done` gets the
/// answer (`None`: it could not be asked).
pub fn ask(client: Client, text: String, done: impl FnOnce(Option<Answer>) + Send + 'static) {
    std::thread::spawn(move || {
        let ask = ultar_bus::messages::agent::Ask::new(text);
        done(client.call(&ask, HELPER).ok());
    });
}

/// Signs the person in front out, off the loop: the answer comes when their apps have ended,
/// and by then this shell is nobody's.
pub fn sign_out(client: Client) {
    std::thread::spawn(move || {
        let wait = std::time::Duration::from_secs(session::SESSION_CALL_SECONDS);
        let _ = client.call(&session::SignOut {}, wait);
    });
}

/// The address of an app's page in the Store; `remove`: its removal dialog.
pub fn store_uri(app: &str, remove: bool) -> String {
    let action = if remove { "?action=remove" } else { "" };
    format!("store://app/{app}{action}")
}

/// Asks the model-pack service to install `id`; the service asks the administrator in the system
/// dialog itself, with the name the pack has in `lang`.
pub fn install_model(client: &Client, id: &str, lang: &str) -> Result<(), ultar_bus::BusError> {
    let install = ultar_bus::messages::model::Install {
        id: id.to_owned(),
        lang: lang.to_owned(),
    };
    client.call(&install, super::bus::CALL).map(|_| ())
}
