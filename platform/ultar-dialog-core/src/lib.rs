//! `ultar-dialog-core` – the state of the system dialogs shared by every device (area 5):
//! what the desktop's `ultar-sysdialog` and the phone's `ultar-mobile-dialog` decide alike.
//! Each brings its own view.
//!
//! The system dialogs (DESKTOP-SPEC §5.3 "Systemdialoge", board SettingsDisplay's "keep?"):
//! one at a time, in the order asked, at most [`MAX_QUEUED`] waiting; a question nobody
//! answers gets the safe answer (deny, cancel, revert) – never "allow".

use ultar_bus::messages::agent_memory::AskForget;
use ultar_bus::messages::auth::{Method, Outcome as AuthOutcome, Secret, UserInfo};
use ultar_bus::messages::bluetooth::PairConfirm;
use ultar_bus::messages::docsign::AskDocSign;
use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
use ultar_bus::messages::print::AskPrint;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{
    ActionSubject, AskConsent, AskOwner, AskPermission, AuthResult, Authenticate,
    AuthenticateReply, Decision, ANSWER_WITHIN_MS, MAX_QUEUED,
};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::volumes_crypt::AskDrivePassword;

mod bt;
mod drive;
pub mod named;
pub mod offer;
mod share;
pub mod shown;

pub use drive::{DriveProblem, DRIVE_SERVICE};
pub use share::{Held, Share, ShareWindow, MAX_WINDOWS, TOKEN_WAIT_MS};

/// Seconds the "keep?" dialog waits (settingsd's `CONFIRM_SECONDS`).
pub const KEEP_SECONDS: u32 = 15;

/// How long after a question left the screen the next one takes no click (ms): a double click
/// (design/tokens.toml `motion.double_click`).
pub const SETTLE_MS: u64 = 500;

/// A question.
#[derive(Debug, Clone, PartialEq)]
pub enum Question {
    /// May an app use something?
    Permission(AskPermission),
    /// An administrator's password for an action.
    Authenticate(Authenticate),
    /// May the helper do this one thing? (`sysdialog.consent`, no password.)
    Consent(AskConsent),
    /// Is it the person in front? (`sysdialog.owner`, their own PIN or password.)
    Owner(AskOwner),
    /// Pair with a Bluetooth device? (`sysdialog.bt_pair`, asked by the Bluetooth service.)
    BtPair(PairConfirm),
    /// Take what another device offers? (`sysdialog.handoff`, asked by the mesh.)
    Handoff(AskHandoff),
    /// Sign a document with the person's signature? (`sysdialog.doc_sign`, asked by the
    /// document signing service.)
    DocSign(AskDocSign),
    /// Add a printer, or print on one? (`sysdialog.print`, asked by the print service.)
    Print(AskPrint),
    /// Forget what the helper keeps – one entry or all? (`sysdialog.memory_forget`, asked by
    /// Settings, boards HelperMemory and CompactHelperMemory.)
    Forget(AskForget),
    /// The password of an encrypted drive, or a new one's? (`sysdialog.drive_password`, asked
    /// by the drive service.)
    DrivePassword(AskDrivePassword),
    /// Keep the new display settings?
    Keep {
        /// Setting key.
        key: String,
        /// The provisional value.
        value: SettingValue,
    },
}

/// The answer to a question.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Permission.
    Permission(Decision),
    /// Authentication. The grant in it is always made here, when the answer leaves
    /// the queue ([`grant_for`]); one passed in is replaced.
    Authenticate(AuthenticateReply),
    /// Allow the helper's action (true) or not (false); leaves the queue as
    /// [`Answer::Authenticate`] with the grant for its subject.
    Consent(bool),
    /// Keep (true) or revert (false).
    Keep(bool),
    /// Pair (true) or not (false).
    BtPair(bool),
    /// The number the person typed for `PairQuestion::Type` (six digits).
    BtPasskey(u32),
    /// Accept the offer or decline it, with what goes with a yes.
    Handoff(HandoffDecision),
    /// Sign (true) or not (false).
    DocSign(bool),
    /// Add the printer or print (true) or not (false).
    Print(bool),
    /// Forget (true) or keep (false).
    Forget(bool),
    /// What was typed for a drive; `None`: cancelled.
    DrivePassword(Option<Secret>),
}

/// Something the dialog service asks of the world.
#[derive(Debug, PartialEq)]
pub enum DialogEffect {
    /// Answer question `id`.
    Reply(u64, Answer),
    /// Check an administrator's password.
    Verify {
        /// User.
        user: String,
        /// What was typed: a password or a PIN.
        method: Method,
        /// The typed secret (wiped when dropped).
        secret: Secret,
    },
    /// Keep the provisional value (`settings.confirm`).
    Confirm(String),
    /// Take it back (`settings.revert`).
    Revert(String),
    /// Restart the settings service's timer (set the provisional value again).
    Again(String, SettingValue),
}

/// One question in the queue.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Id (the caller's request).
    pub id: u64,
    /// What is asked.
    pub question: Question,
    /// Answered for the user at this time.
    pub deadline_ms: u64,
}

/// The dialogs: the one shown first, the rest waiting.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Dialogs {
    /// Questions, the shown one first.
    pub queue: Vec<Entry>,
    /// The administrator whose password is asked.
    pub admin: Option<UserInfo>,
    /// The person in front, whose own secret [`Question::Owner`] asks for.
    pub owner: Option<UserInfo>,
    /// The account name of the person in front, as `session.state` said last.
    pub in_front: Option<String>,
    /// An authentication is being checked.
    pub checking: bool,
    /// Wrong password: shown and retry not before this time.
    pub wrong_until: Option<u64>,
    /// What another device may see, as chosen in the question of the remote view.
    pub share: Share,
    /// An accepted offer that waits for the compositor's token.
    pub held: Option<Held>,
    /// Why the new password of a drive was not taken, and how often.
    pub drive_problem: Option<(DriveProblem, u32)>,
    /// What the drive service told of the drives last ([`Dialogs::drives_are`]); empty before
    /// its first word.
    pub drives: VolumesState,
    /// When a question left the screen last.
    pub gone_ms: Option<u64>,
}

fn safe(question: &Question) -> Answer {
    match question {
        Question::Permission(_) => Answer::Permission(Decision::Deny),
        Question::Authenticate(_) | Question::Owner(_) => {
            Answer::Authenticate(AuthenticateReply::plain(AuthResult::Cancelled))
        }
        Question::Consent(_) => Answer::Consent(false),
        Question::Keep { .. } => Answer::Keep(false),
        Question::BtPair(_) => Answer::BtPair(false),
        Question::Handoff(_) => Answer::Handoff(HandoffDecision::plain(false)),
        Question::DocSign(_) => Answer::DocSign(false),
        Question::Print(_) => Answer::Print(false),
        Question::Forget(_) => Answer::Forget(false),
        Question::DrivePassword(_) => Answer::DrivePassword(None),
    }
}

/// The bus identity of an app (`app.<id>`) as the dialog names it: an app that asks itself
/// (the browser for a site, OFFEN-PLAN 7.11) is named by the identity the broker vouches for,
/// never by a name it wrote into the question. A system service names the app it asks for.
fn caller_app(caller: &str) -> Option<&str> {
    caller.strip_prefix("app.").filter(|id| !id.is_empty())
}

/// The one caller that may ask to forget what the helper keeps: Settings (its page "What the
/// helper knows"); the helper, a paired device or another app never.
pub fn may_ask_forget(caller: &str) -> bool {
    caller == "app.settings"
}

/// The one caller whose actions the person allows without a password: the helper. Everyone
/// else asks for an administrator ([`Question::Authenticate`]).
pub fn may_ask_consent(caller: &str) -> bool {
    caller == "system.agentd"
}

/// The one caller that may doubt who is there: voice control.
pub fn may_ask_owner(caller: &str) -> bool {
    caller == "system.voiced"
}

/// The person in front among the accounts: the one the session names, or the only one there is.
pub fn owner_of(users: Vec<UserInfo>, in_front: Option<&str>) -> Option<UserInfo> {
    let only = users.len() == 1;
    let mut users = users.into_iter();
    match in_front {
        Some(name) => users.find(|user| user.name == name),
        None => users.next().filter(|_| only),
    }
}

/// A permission question as the dialog shows it, asked by `caller`.
pub fn permission_from(mut ask: AskPermission, caller: &str) -> AskPermission {
    if let Some(id) = caller_app(caller) {
        ask.app_id = id.to_owned();
        ask.app_name = caller.to_owned();
    }
    ask
}

/// An administrator question as the dialog shows it, asked by `caller` (see
/// [`permission_from`]).
pub fn authenticate_from(mut ask: Authenticate, caller: &str) -> Authenticate {
    if let Some(id) = caller_app(caller) {
        ask.app_id = id.to_owned();
        ask.app_name = caller.to_owned();
    }
    ask
}

/// The answer to `ask` as it leaves the dialog: with [`AuthResult::Authorized`] and a subject,
/// a grant for exactly that subject's digest, with a fresh nonce (128 bits from the system's
/// random source) and the time it was issued. Without random numbers nobody can be granted
/// anything: the answer is [`AuthResult::Unavailable`].
pub fn grant_for(ask: &Authenticate, result: AuthResult) -> AuthenticateReply {
    grant_about(ask.subject.as_ref(), result)
}

fn grant_about(subject: Option<&ActionSubject>, result: AuthResult) -> AuthenticateReply {
    if result != AuthResult::Authorized || subject.is_none() {
        return AuthenticateReply::plain(result);
    }
    let mut nonce = [0u8; 16];
    if getrandom::getrandom(&mut nonce).is_err() {
        return AuthenticateReply::plain(AuthResult::Unavailable);
    }
    let issued_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    AuthenticateReply::about(subject, result, nonce, issued_ms)
}

impl Dialogs {
    /// The question shown now.
    pub fn current(&self) -> Option<&Entry> {
        self.queue.first()
    }

    /// Whether a click comes too early to mean the question that is shown: another one stood
    /// there a moment ago, and the second press of a double click on its "Allow" would allow
    /// this one too, unread.
    pub fn early(&self, now_ms: u64) -> bool {
        self.gone_ms
            .is_some_and(|gone| now_ms < gone.saturating_add(SETTLE_MS))
    }

    /// Asks a question; a full queue answers it safely at once.
    pub fn ask(&mut self, id: u64, question: Question, now_ms: u64) -> Vec<DialogEffect> {
        if self.queue.len() >= MAX_QUEUED {
            return self.finish_with(id, safe(&question), &question);
        }
        let seconds = match question {
            Question::Keep { .. } => u64::from(KEEP_SECONDS) * 1000,
            _ => ANSWER_WITHIN_MS,
        };
        // A newer "keep?" for the same key replaces the waiting one (one change pending).
        if let Question::Keep { key, .. } = &question {
            self.queue
                .retain(|e| !matches!(&e.question, Question::Keep { key: k, .. } if k == key));
        }
        if matches!(question, Question::Handoff(_)) {
            self.share = Share::default();
        }
        self.queue.push(Entry {
            id,
            question,
            deadline_ms: now_ms.saturating_add(seconds),
        });
        Vec::new()
    }

    fn finish_with(&mut self, id: u64, answer: Answer, question: &Question) -> Vec<DialogEffect> {
        let mut out = Vec::new();
        if let Question::Keep { key, .. } = question {
            let keep = answer == Answer::Keep(true);
            out.push(if keep {
                DialogEffect::Confirm(key.clone())
            } else {
                DialogEffect::Revert(key.clone())
            });
        } else if let (Question::Authenticate(ask), Answer::Authenticate(reply)) =
            (question, &answer)
        {
            let reply = grant_for(ask, reply.result);
            out.push(DialogEffect::Reply(id, Answer::Authenticate(reply)));
        } else if let Question::Consent(ask) = question {
            let allowed = answer == Answer::Consent(true);
            let result = if allowed {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let reply = grant_about(Some(&ask.subject), result);
            out.push(DialogEffect::Reply(id, Answer::Authenticate(reply)));
        } else {
            out.push(DialogEffect::Reply(id, answer));
        }
        out
    }

    /// The user answered the current question.
    pub fn answer(&mut self, answer: Answer) -> Vec<DialogEffect> {
        if self.queue.is_empty() || self.checking {
            return Vec::new();
        }
        let entry = self.queue.remove(0);
        self.wrong_until = None;
        self.drive_problem = None;
        self.finish_with(entry.id, answer, &entry.question)
    }

    /// Esc / close: the safe answer.
    pub fn dismiss(&mut self) -> Vec<DialogEffect> {
        match self.current().map(|e| safe(&e.question)) {
            Some(a) => self.answer(a),
            None => Vec::new(),
        }
    }

    /// "I need more time": the keep question waits 15 s more (once per press).
    pub fn more_time(&mut self, now_ms: u64) -> Vec<DialogEffect> {
        match self.queue.first_mut() {
            Some(e) => match &e.question {
                Question::Keep { key, value } => {
                    e.deadline_ms = now_ms.saturating_add(u64::from(KEEP_SECONDS) * 1000);
                    vec![DialogEffect::Again(key.clone(), value.clone())]
                }
                _ => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    /// Answers every question whose time is over (the shown one and waiting ones).
    pub fn tick(&mut self, now_ms: u64) -> Vec<DialogEffect> {
        let (late, keep): (Vec<Entry>, Vec<Entry>) =
            self.queue.drain(..).partition(|e| e.deadline_ms <= now_ms);
        self.queue = keep;
        if late
            .iter()
            .any(|e| matches!(e.question, Question::Authenticate(_) | Question::Owner(_)))
        {
            // the check and the wrong password belonged to that question, not to the next one
            self.checking = false;
            self.wrong_until = None;
        }
        if !late.is_empty() {
            self.drive_problem = None;
        }
        late.iter()
            .flat_map(|e| self.finish_with(e.id, safe(&e.question), &e.question))
            .collect()
    }

    /// `session.state`: `user` is in front now. When the person who was asked has left, every
    /// question gets the safe answer: nobody answers for somebody else.
    pub fn person(&mut self, user: Option<String>) -> Vec<DialogEffect> {
        let before = std::mem::replace(&mut self.in_front, user);
        if before.is_none() || before == self.in_front {
            return Vec::new();
        }
        self.tick(u64::MAX)
    }

    /// The next deadline.
    pub fn next_deadline(&self) -> Option<u64> {
        self.queue.iter().map(|e| e.deadline_ms).min()
    }

    /// The settings service resolved a change itself (timeout, a newer change): its
    /// question goes without an answer.
    pub fn resolved(&mut self, key: &str) {
        self.queue
            .retain(|e| !matches!(&e.question, Question::Keep { key: k, .. } if k == key));
    }

    /// Whose secret the shown question asks for, and which: an administrator's password, or
    /// the PIN of the person in front (their password when they have none).
    pub fn account(&self) -> Option<(&UserInfo, Method)> {
        match self.current().map(|e| &e.question)? {
            Question::Authenticate(_) => self.admin.as_ref().map(|user| (user, Method::Password)),
            Question::Owner(_) => self.owner.as_ref().map(|user| match user.has_pin {
                true => (user, Method::Pin),
                false => (user, Method::Password),
            }),
            _ => None,
        }
    }

    /// Submit of a dialog that asks for a secret.
    pub fn submit_password(&mut self, secret: Secret, now_ms: u64) -> Vec<DialogEffect> {
        let waiting = self.wrong_until.is_some_and(|t| now_ms < t);
        if self.checking || waiting || secret.is_empty() {
            return Vec::new();
        }
        let Some((user, method)) = self.account() else {
            return Vec::new();
        };
        let user = user.name.clone();
        self.checking = true;
        vec![DialogEffect::Verify {
            user,
            method,
            secret,
        }]
    }

    /// The answer of `auth.verify`.
    pub fn verified(&mut self, outcome: Option<AuthOutcome>, now_ms: u64) -> Vec<DialogEffect> {
        if !self.checking {
            return Vec::new();
        }
        self.checking = false;
        match outcome {
            Some(AuthOutcome::Granted) => self.answer(Answer::Authenticate(
                AuthenticateReply::plain(AuthResult::Authorized),
            )),
            Some(
                AuthOutcome::Denied { retry_after_ms } | AuthOutcome::Throttled { retry_after_ms },
            ) => {
                self.wrong_until = Some(now_ms.saturating_add(retry_after_ms));
                Vec::new()
            }
            Some(AuthOutcome::Unavailable) => self.answer(Answer::Authenticate(
                AuthenticateReply::plain(AuthResult::Unavailable),
            )),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
