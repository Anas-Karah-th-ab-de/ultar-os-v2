//! Contract of the system dialog service `ultar-sysdialog`: questions only
//! the system may ask, shown in the compositor's trusted frame (lock mark,
//! everything else dimmed) – never by the app that wants something.
//!
//! The answer comes when the user decided. A question nobody answers is
//! answered for the user after [`ANSWER_WITHIN_MS`] with the safe choice
//! (deny, cancel) – before the broker forgets the request (60 s). Callers
//! wait at least that long ([`CALL_TIMEOUT_MS`]).
//!
//! The "keep these display settings?" question has no call: the service
//! follows `settings.pending` and answers `settings.confirm` /
//! `settings.revert` itself.

use crate::message::{Call, Message, Text};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "sysdialog";
/// A question is answered for the user (deny / cancel) after this time.
pub const ANSWER_WITHIN_MS: u64 = 55_000;
/// How long a caller waits for the answer.
pub const CALL_TIMEOUT_MS: u64 = 58_000;
/// Questions waiting at once (the rest is answered "deny" / "cancel" at once).
pub const MAX_QUEUED: usize = 8;
/// Longest app id and app name in bytes.
pub const MAX_APP_NAME: usize = 128;

/// What an app asks for (DESKTOP-SPEC §5.3 "Berechtigungsfrage", §8 Apps).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Permission {
    /// The camera.
    Camera,
    /// The microphone.
    Microphone,
    /// The location.
    Location,
    /// Sharing the screen.
    ScreenShare,
    /// Files outside the app's own area.
    Files,
    /// The network.
    Network,
    /// Running in the background.
    Background,
    /// Showing notifications.
    Notifications,
    /// The phone: its state and number, starting calls (apps from other systems).
    Phone,
    /// The person's contacts, to read (apps from other systems).
    Contacts,
    /// Devices in the local network: a printer, a store of files, a camera of the house.
    LocalNetwork,
    /// What is on the screen (a right the app keeps, unlike [`Permission::ScreenShare`]).
    Capture,
    /// Appearing over other windows.
    Overlay,
    /// A window header of its own.
    WindowHeader,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Permission; 14] = [
        Permission::Camera,
        Permission::Microphone,
        Permission::Location,
        Permission::ScreenShare,
        Permission::Files,
        Permission::Network,
        Permission::Background,
        Permission::Notifications,
        Permission::Phone,
        Permission::Contacts,
        Permission::LocalNetwork,
        Permission::Capture,
        Permission::Overlay,
        Permission::WindowHeader,
    ];

    /// Stable lower-case word (i18n keys, settings keys).
    pub const fn word(self) -> &'static str {
        match self {
            Permission::Camera => "camera",
            Permission::Microphone => "microphone",
            Permission::Location => "location",
            Permission::ScreenShare => "screen_share",
            Permission::Files => "files",
            Permission::Network => "network",
            Permission::Background => "background",
            Permission::Notifications => "notifications",
            Permission::Phone => "phone",
            Permission::Contacts => "contacts",
            Permission::LocalNetwork => "local_network",
            Permission::Capture => "capture",
            Permission::Overlay => "overlay",
            Permission::WindowHeader => "window_header",
        }
    }
}

/// The reason of the microphone question for the sound of a video (OFFEN-PLAN 4.1c, board
/// CameraMic): "Record sound with the video". With it the dialog offers two answers, as the
/// board draws them: "Allow" (kept, taken back in Settings › Apps) and "Don't allow: video
/// without sound" – no "this time".
pub const REASON_VIDEO_SOUND: &str = "dialog.permission.video_sound";

/// The reason of a question the person started by switching the right on in Settings › Apps.
pub const REASON_SETTINGS: &str = "dialog.permission.settings";

/// The reason of the browser's question for one address in the home network (OFFEN-PLAN 2.10b):
/// "The browser wants to open 192.168.0.1 in your home network". The browser keeps the answer
/// itself: "this time" lasts until it ends.
pub const REASON_LOCAL_SITE: &str = "dialog.permission.local_site";

/// Whether the question offers only "Allow" (always) and "Don't allow": the sound of a video
/// ([`REASON_VIDEO_SOUND`]), and the rights the launcher keeps for an app
/// (`launcher.ask_right`) – what an app runs with is fixed when it starts, "this time" means
/// nothing there.
pub fn two_choices(ask: &AskPermission) -> bool {
    let site = |r: &Text| r.key == REASON_LOCAL_SITE;
    if ask.reason.as_ref().is_some_and(site) {
        return false;
    }
    let kept = matches!(
        ask.permission,
        Permission::Network
            | Permission::Background
            | Permission::LocalNetwork
            | Permission::Capture
            | Permission::Overlay
            | Permission::WindowHeader
    );
    kept || video_sound(ask)
}

/// Whether it is the question for the sound of a video.
pub fn video_sound(ask: &AskPermission) -> bool {
    let sound = |r: &Text| r.key == REASON_VIDEO_SOUND;
    ask.permission == Permission::Microphone && ask.reason.as_ref().is_some_and(sound)
}

/// `sysdialog.permission` – asks the user whether an app may use something.
/// The caller (the app launcher, a system service) is responsible for the
/// app identity: the dialog names `app_name` as given.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AskPermission {
    /// Application id (`org.ultar.files`).
    pub app_id: String,
    /// Name shown in the trusted frame (data, as the app's manifest names it).
    pub app_name: String,
    /// What it wants.
    pub permission: Permission,
    /// Why, in the app's words from its manifest (optional interface text).
    pub reason: Option<Text>,
}

/// The user's decision.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    /// This time only.
    AllowOnce,
    /// From now on (the caller stores it).
    AllowAlways,
    /// No (also: no answer in time, the dialog could not be shown).
    Deny,
}

/// Answer to [`AskPermission`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct PermissionReply {
    /// The decision.
    pub decision: Decision,
}

/// `sysdialog.authenticate` – asks an administrator's password before an
/// administrative action. The dialog names the action and the app; the
/// password goes from the dialog to `auth.verify`, never to the caller.
///
/// Version 2: with a [`subject`](Self::subject) the dialog shows the text made
/// from the subject ([`Authenticate::shown`], never `action`), and its answer
/// carries a [`Grant`] bound to that subject's digest – one use, one minute.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Authenticate {
    /// Application id of the requester.
    pub app_id: String,
    /// Name shown in the trusted frame.
    pub app_name: String,
    /// What will be done (interface text); not shown when `subject` is set.
    pub action: Text,
    /// The exact action the confirmation is for (`None`: an administrative
    /// action of the caller itself, answered without a grant).
    pub subject: Option<ActionSubject>,
}

impl Authenticate {
    /// The text the dialog shows: made from the subject when there is one, so the
    /// person sees exactly the data the grant is bound to.
    pub fn shown(&self) -> Text {
        match &self.subject {
            Some(subject) => subject.text(),
            None => self.action.clone(),
        }
    }
}

/// The questions of the services that have no contract of their own to carry them (accounts, power).
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-ask", "locales/ask");

/// Every part a question's or a notification's text can come from. Each shell adds them all: a text that is
/// missing there stands on the screen as its key (`accountd.action.create`, seen on a device 24.12.2026).
pub const QUESTION_PARTS: [ultar_i18n::Part; 12] = [
    PART,
    super::agent::PART,
    super::apptest::PART,
    super::calendar::PART,
    super::foreign::PART,
    super::launcher::PART,
    super::model::PART,
    super::settings::PART,
    super::settings::NAMES,
    super::ssh::PART,
    super::tasks::PART,
    super::volumes_disks::PART,
];

/// Key prefix of the text of an action subject (`agent.action.<tool>`).
pub const ACTION_KEY_PREFIX: &str = "agent.action.";
/// Domain tag at the start of the canonical encoding of an action subject.
pub const ACTION_DOMAIN: &[u8] = b"ULTAR-ACTION-1\n";
/// A grant is good for this long after the dialog issued it.
pub const GRANT_LIFETIME_MS: u64 = 60_000;

/// One action of the helper (a tool and its arguments), as data – the one source of
/// both the text the dialog shows and the digest the grant is bound to.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ActionSubject {
    /// The tool (`send_text`, `power_off`, ...).
    pub tool: String,
    /// Its arguments `(name, value)`, in the order the tool declares them; the values
    /// are shown verbatim in that order.
    pub args: Vec<(String, String)>,
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

impl ActionSubject {
    /// An action of `tool` with `args` (`(name, value)`, in declared order).
    pub fn new(tool: &str, args: &[(&str, &str)]) -> Self {
        Self {
            tool: tool.to_owned(),
            args: args
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    /// The canonical encoding: [`ACTION_DOMAIN`], then the tool, the number of
    /// arguments and each name and value – every string as its exact UTF-8 bytes
    /// after a 4-byte big-endian length. No escapes and no Unicode normalisation:
    /// two subjects encode alike only when every byte is alike.
    pub fn canonical(&self) -> Vec<u8> {
        let mut out = ACTION_DOMAIN.to_vec();
        put(&mut out, self.tool.as_bytes());
        let count = u32::try_from(self.args.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&count.to_be_bytes());
        for (name, value) in &self.args {
            put(&mut out, name.as_bytes());
            put(&mut out, value.as_bytes());
        }
        out
    }

    /// SHA-256 of [`Self::canonical`].
    pub fn digest(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        Sha256::digest(self.canonical()).into()
    }

    /// The text the dialog shows: `agent.action.<tool>` with every value verbatim,
    /// in order. A tool with a dot is a whole text key of its caller's catalogue
    /// (the launcher's `launcher.confirm.install`, ...); the helper's tools have none.
    pub fn text(&self) -> Text {
        let key = if self.tool.contains('.') {
            self.tool.clone()
        } else {
            format!("{ACTION_KEY_PREFIX}{}", self.tool)
        };
        self.args.iter().fold(Text::key(&key), |text, (_, value)| {
            text.with(crate::message::TextArg::Verbatim(value.clone()))
        })
    }
}

/// What the dialog gives for one confirmed action: bound to its digest, usable once
/// (the nonce), for [`GRANT_LIFETIME_MS`] after `issued_ms`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grant {
    /// [`ActionSubject::digest`] of the action shown.
    pub digest: [u8; 32],
    /// 128 bits from the system's random source, made by the dialog.
    pub nonce: [u8; 16],
    /// When the dialog issued it, milliseconds since the Unix epoch.
    pub issued_ms: u64,
}

impl Grant {
    /// A grant for `subject`.
    pub fn new(subject: &ActionSubject, nonce: [u8; 16], issued_ms: u64) -> Self {
        Self {
            digest: subject.digest(),
            nonce,
            issued_ms,
        }
    }
}

/// How the authentication ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthResult {
    /// An administrator typed the right password.
    Authorized,
    /// The user cancelled, or nobody answered in time.
    Cancelled,
    /// The account store is not usable (nobody can be authorised).
    Unavailable,
}

/// Answer to [`Authenticate`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct AuthenticateReply {
    /// The result.
    pub result: AuthResult,
    /// With [`AuthResult::Authorized`] and a subject: the grant for exactly that
    /// subject; otherwise `None`.
    pub grant: Option<Grant>,
}

impl AuthenticateReply {
    /// An answer without a grant (cancelled, unavailable, or no subject).
    pub fn plain(result: AuthResult) -> Self {
        Self {
            result,
            grant: None,
        }
    }

    /// The answer to `ask`: a grant only when authorised and `ask` names a subject.
    pub fn to(ask: &Authenticate, result: AuthResult, nonce: [u8; 16], issued_ms: u64) -> Self {
        Self::about(ask.subject.as_ref(), result, nonce, issued_ms)
    }

    /// The same for the question about `subject` ([`AskConsent`] always names one).
    pub fn about(
        subject: Option<&ActionSubject>,
        result: AuthResult,
        nonce: [u8; 16],
        issued_ms: u64,
    ) -> Self {
        let subject = subject.filter(|_| result == AuthResult::Authorized);
        let grant = subject.map(|subject| Grant::new(subject, nonce, issued_ms));
        Self { result, grant }
    }
}

mod consent;
pub mod grant;
mod owner;

pub use consent::AskConsent;
pub use owner::{AskOwner, Doubt};

macro_rules! version {
    ($v:literal: $($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = $v; } )* };
}
version!(1: AskPermission, PermissionReply);
// 2: the action subject and the grant bound to it.
version!(2: Authenticate, AuthenticateReply);

impl Call for AskPermission {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "permission";
    type Reply = PermissionReply;
}

impl Call for Authenticate {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "authenticate";
    type Reply = AuthenticateReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn questions_and_answers_round_trip() {
        for permission in Permission::ALL {
            let ask = AskPermission {
                app_id: "org.ultar.camera".into(),
                app_name: "الكاميرا".into(),
                permission,
                reason: Some(Text::key("app.camera.reason")),
            };
            assert_eq!(
                decode::<AskPermission>(&encode(&ask).unwrap()).unwrap(),
                ask
            );
            assert!(!permission.word().is_empty());
        }
        for decision in [Decision::AllowOnce, Decision::AllowAlways, Decision::Deny] {
            let r = PermissionReply { decision };
            assert_eq!(decode::<PermissionReply>(&encode(&r).unwrap()).unwrap(), r);
        }
        let a = Authenticate {
            app_id: "org.ultar.settings".into(),
            app_name: "Settings".into(),
            action: Text::key("settings.users.add"),
            subject: Some(ActionSubject::new(
                "send_text",
                &[("number", "+49 1"), ("text", "سلام")],
            )),
        };
        assert_eq!(decode::<Authenticate>(&encode(&a).unwrap()).unwrap(), a);
        let r = AuthenticateReply::to(&a, AuthResult::Authorized, [7; 16], 1);
        assert_eq!(
            decode::<AuthenticateReply>(&encode(&r).unwrap()).unwrap(),
            r
        );
        const { assert!(ANSWER_WITHIN_MS < CALL_TIMEOUT_MS && CALL_TIMEOUT_MS < 60_000) };
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn the_canonical_encoding_is_fixed_and_its_digest_is_sha256() {
        let s = ActionSubject::new(
            "send_text",
            &[("number", "+966 50 123"), ("text", "مرحبا، غدًا")],
        );
        // computed independently (Python hashlib) from the encoding described on `canonical`
        assert_eq!(
            hex(&s.canonical()),
            "554c5441522d414354494f4e2d310a0000000973656e645f7465787400000002\
             000000066e756d6265720000000b2b39363620353020313233000000047465787400\
             000015d985d8b1d8add8a8d8a7d88c20d8bad8afd98bd8a7"
        );
        assert_eq!(
            hex(&s.digest()),
            "977cec9436ceaf12873bb8166bb09df0091a95241adc786b94a7f3762bd440bb"
        );
    }

    #[test]
    fn order_of_arguments_counts() {
        let a = ActionSubject::new("t", &[("a", "1"), ("b", "2")]);
        let b = ActionSubject::new("t", &[("b", "2"), ("a", "1")]);
        let c = ActionSubject::new("t", &[("a", "2"), ("b", "1")]);
        assert_ne!(a.digest(), b.digest());
        assert_ne!(a.digest(), c.digest());
        assert_eq!(a.digest(), a.clone().digest());
    }

    #[test]
    fn separators_and_escapes_inside_values_cannot_shift_a_boundary() {
        let pairs: [(ActionSubject, ActionSubject); 5] = [
            (
                ActionSubject::new("t", &[("text", "x;y=z")]),
                ActionSubject::new("t", &[("text", "x"), ("y", "z")]),
            ),
            (
                ActionSubject::new("t", &[("a", "b\0c")]),
                ActionSubject::new("t", &[("a", "b"), ("c", "")]),
            ),
            (
                ActionSubject::new("ab", &[]),
                ActionSubject::new("a", &[("b", "")]),
            ),
            (
                ActionSubject::new("t", &[("a", "\"q\"")]),
                ActionSubject::new("t", &[("a", "\\\"q\\\"")]),
            ),
            (
                ActionSubject::new("t", &[("a", "line\nnext")]),
                ActionSubject::new("t", &[("a", "line\\nnext")]),
            ),
        ];
        for (one, other) in pairs {
            assert_ne!(one.canonical(), other.canonical(), "{one:?} / {other:?}");
            assert_ne!(one.digest(), other.digest());
        }
    }

    #[test]
    fn unicode_is_hashed_as_its_exact_bytes() {
        let arabic = ActionSubject::new("send_text", &[("text", "أرسل إلى أحمد")]);
        // the same letters with an invisible right-to-left mark are another action
        let marked = ActionSubject::new("send_text", &[("text", "أرسل إلى\u{200f} أحمد")]);
        assert_ne!(arabic.digest(), marked.digest());
        // no normalisation: é composed and decomposed differ
        let composed = ActionSubject::new("t", &[("a", "\u{e9}")]);
        let decomposed = ActionSubject::new("t", &[("a", "e\u{301}")]);
        assert_ne!(composed.digest(), decomposed.digest());
        // what is shown is exactly what is hashed: the values, verbatim, in order
        let text = arabic.text();
        assert_eq!(text.key, "agent.action.send_text");
        assert_eq!(
            text.args,
            vec![crate::message::TextArg::Verbatim("أرسل إلى أحمد".into())]
        );
        let ask = Authenticate {
            app_id: "org.ultar.helper".into(),
            app_name: "helper".into(),
            action: Text::key("something.else"),
            subject: Some(arabic.clone()),
        };
        assert_eq!(ask.shown(), arabic.text());
        let r = AuthenticateReply::to(&ask, AuthResult::Authorized, [1; 16], 5);
        assert_eq!(r.grant.map(|g| g.digest), Some(arabic.digest()));
        let no = AuthenticateReply::to(&ask, AuthResult::Cancelled, [1; 16], 5);
        assert_eq!(no.grant, None);
    }

    #[test]
    fn every_question_has_its_text_in_every_language() {
        let german = include_str!("../../locales/ask/de.ftl");
        let keys = |source: &str| -> Vec<String> {
            let lines = source.lines().filter(|l| !l.starts_with('#'));
            (lines.filter_map(|l| l.split_once(" = ").map(|(k, _)| k.to_owned()))).collect()
        };
        assert_eq!(keys(PART.ar).len(), 9);
        assert_eq!(keys(PART.en), keys(PART.ar));
        assert_eq!(keys(german), keys(PART.ar));
        // one key in two parts would show the text of the later one
        let mut all: Vec<String> = QUESTION_PARTS.iter().flat_map(|p| keys(p.ar)).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn a_tool_with_a_dot_is_a_whole_text_key() {
        let s = ActionSubject::new(
            "launcher.confirm.install",
            &[("app", "acme"), ("version", "2")],
        );
        assert_eq!(s.text().key, "launcher.confirm.install");
        assert_eq!(s.text().args.len(), 2);
        assert_eq!(
            ActionSubject::new("power_off", &[]).text().key,
            "agent.action.power_off"
        );
    }
}
