//! The tools on the real system: each one is a typed call on the system bus, made with
//! the helper's own identity. What the bus policy does not allow the helper, it cannot do.

use crate::model::{Thinker, MAX_TOKENS, WORKSHOP_TOKENS};
use crate::tools::{self, Call, Outcome, Toolbox};
use std::time::Duration;
use ultar_bus::messages::agent::{Brain, Card, CardState, Progress, StepOutcome};
use ultar_bus::messages::audio::{AudioOutcome, SetMute, SetVolume};
use ultar_bus::messages::launcher::{launcher_id, List, Role, Start};
use ultar_bus::messages::launcher::{FileOfferArm, PickTicket, PICK_CALL_SECONDS};
use ultar_bus::messages::llm::{Complete, CompleteStream, Completion, Piece, Trouble, LOAD_TIME};
use ultar_bus::messages::llm_cloud::CloudComplete;
use ultar_bus::messages::mesh::{HandoffSend, MeshState, SendFile, SendOutcome};
use ultar_bus::messages::mesh_model::Think;
use ultar_bus::messages::mesh_remote::Act;
use ultar_bus::messages::net::{NetOutcome, SetWifi};
use ultar_bus::messages::power::{ActionOutcome, PowerOff, Restart};
use ultar_bus::messages::sysdialog::{self, ActionSubject, AuthResult, Authenticate, Grant};
use ultar_bus::{BusError, Client, ErrorCode, Text, TextArg, TypedSubscription};

pub(crate) const CALL_TIME: Duration = Duration::from_secs(5);
/// How long another device's helper may take.
const REMOTE_TIME: Duration = Duration::from_secs(155);
/// The bus identity of the service that sends files to the person's devices.
const MESH_IDENTITY: &str = "system.mesh";
/// How long a model may take for one answer; this device's model also gets [`LOAD_TIME`].
pub const THINK_TIME: Duration = Duration::from_secs(125);
/// How long a long answer in the workshop may take: the model service's time for 4096 tokens
/// (`ultar-llm-bus` `think_time`, 410 s) and the way there and back.
pub const WORKSHOP_THINK_TIME: Duration = Duration::from_secs(450);
/// The tool that lets the person choose a file and offers it to a paired device.
const SEND_FILE: &str = "send_file";
/// The helper's app id in the trusted dialog.
pub const APP_ID: &str = "org.ultar.helper";

/// The tools on the bus.
pub struct BusTools<'a> {
    /// The helper's connection.
    pub client: &'a Client,
    /// What the helper reaches now, in words for the model.
    pub reach: String,
    /// What the helper did lately, in words for the model.
    pub lately: String,
    /// Number of the request (its card).
    pub id: u64,
    /// What was asked, as the card shows it (empty while incognito).
    pub shown: String,
    /// What the person closed (a flow run from a request stays inside it).
    pub limits: tools::Limits,
    /// Where the flows are kept (`None`: this helper keeps none).
    pub flows: Option<crate::flows::Store>,
    /// The person's notes and tasks (`None`: incognito, or this helper keeps none).
    pub memory: Option<crate::memory::Book>,
    /// Set when the person stopped the request.
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The audit log in the system log service (P6.8; not switched off by incognito).
    pub audit: crate::audit::Audit,
    /// Where the ways back of its changes are kept (S-13; `None`: they are not kept – the
    /// ways back themselves).
    pub undo: Option<crate::undo::Journal>,
}

pub(crate) fn done(ok: bool, told: &str) -> Outcome {
    let outcome = if ok {
        StepOutcome::Done
    } else {
        StepOutcome::Failed
    };
    (outcome, told.to_owned())
}

pub(crate) fn flag(text: &str) -> Option<bool> {
    match text {
        "true" | "on" | "1" => Some(true),
        "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

pub(crate) const BAD: &str = "bad argument";

impl BusTools<'_> {
    fn apps(&self) -> Outcome {
        match self.client.call(&List {}, CALL_TIME) {
            Ok(list) => {
                let ids: Vec<String> = list.apps.into_iter().map(|a| a.app).collect();
                done(true, &ids.join(", "))
            }
            Err(_) => done(false, "the app list is not reachable"),
        }
    }

    fn open(&self, app: &str) -> Outcome {
        let start = Start {
            app: launcher_id(app).to_owned(),
            role: Role::Ui,
            activation_token: None,
            uri: None,
            new_window: false,
        };
        done(self.client.call(&start, CALL_TIME).is_ok(), "")
    }

    fn volume(&self, percent: &str) -> Outcome {
        let Some(percent) = percent.parse::<u8>().ok().filter(|p| *p <= 100) else {
            return done(false, BAD);
        };
        let reply = self.client.call(&SetVolume { percent }, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == AudioOutcome::Done), "")
    }

    fn mute(&self, on: &str) -> Outcome {
        let Some(on) = flag(on) else {
            return done(false, BAD);
        };
        let reply = self.client.call(&SetMute { on }, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == AudioOutcome::Done), "")
    }

    fn wifi(&self, on: &str) -> Outcome {
        let Some(on) = flag(on) else {
            return done(false, BAD);
        };
        let reply = self.client.call(&SetWifi { on }, CALL_TIME);
        done(reply.is_ok_and(|r| r.outcome == NetOutcome::Done), "")
    }

    fn devices(&self) -> Outcome {
        let state = self
            .client
            .subscribe::<MeshState>()
            .and_then(|s| s.recv_timeout(CALL_TIME));
        let Ok(state) = state else {
            return done(false, "the mesh is not reachable");
        };
        let list: Vec<String> = state
            .peers
            .iter()
            .filter(|p| p.paired)
            .map(|p| {
                let how = if p.reachable {
                    "connected"
                } else {
                    "not connected"
                };
                format!("{} = {} ({how})", p.id, p.name)
            })
            .collect();
        done(true, &list.join("; "))
    }

    fn offered(outcome: Result<SendOutcome, ultar_bus::BusError>) -> Outcome {
        match outcome {
            Ok(SendOutcome::Offered { target, .. }) => done(
                true,
                &format!("offered to {}; it asks its person", target.name),
            ),
            Ok(SendOutcome::Choose(targets)) => {
                let list: Vec<String> = targets
                    .iter()
                    .map(|t| format!("{} = {}", t.device, t.name))
                    .collect();
                done(
                    false,
                    &format!("several devices, name one: {}", list.join("; ")),
                )
            }
            Ok(SendOutcome::NoTarget) => done(false, "no paired device can take it now"),
            Ok(SendOutcome::NoActivity) => done(false, "nothing is open that can be handed over"),
            Err(_) => done(false, "the mesh is not reachable"),
        }
    }

    fn continue_on(&self, device: &str) -> Outcome {
        let target = (!device.is_empty()).then(|| device.to_owned());
        // the person asked for it: the launcher lets the file the app in front offered go
        let _ = self.client.call(&FileOfferArm, CALL_TIME);
        Self::offered(self.client.call(&HandoffSend { target }, CALL_TIME))
    }

    /// The helper names no file: the person chooses it in the Files window, and the
    /// launcher's ticket for that choice is all the mesh gets. While the window is open
    /// (up to [`PICK_CALL_SECONDS`]) the card says that the helper waits for the person
    /// (OFFEN-PLAN 5.12); a request the person stopped meanwhile sends nothing.
    fn send_file(&self, device: &str) -> Outcome {
        self.note(&Progress::Waiting(SEND_FILE.to_owned()));
        let pick = PickTicket {
            service: MESH_IDENTITY.to_owned(),
            start: String::new(),
        };
        let wait = Duration::from_secs(PICK_CALL_SECONDS);
        let chosen = match self.client.call(&pick, wait) {
            Ok(reply) => reply.chosen,
            Err(_) => return done(false, crate::toolbox_send::FILES_BUSY),
        };
        let Some(chosen) = chosen else {
            return done(false, "the person chose no file");
        };
        if self.stopped() {
            return done(false, "the person stopped the request");
        }
        let send = SendFile {
            device: device.to_owned(),
            ticket: chosen.ticket,
        };
        Self::offered(self.client.call(&send, CALL_TIME))
    }

    fn ask_device(&self, device: &str, request: &str) -> Outcome {
        let act = Act {
            device: device.to_owned(),
            text: request.to_owned(),
        };
        match self.client.call(&act, REMOTE_TIME) {
            Ok(reply) if reply.ok => {
                let steps: Vec<String> = reply
                    .steps
                    .iter()
                    .map(|s| format!("{} {:?}", s.tool, s.outcome))
                    .collect();
                let all = reply.steps.iter().all(|s| s.outcome == StepOutcome::Done);
                done(all && !steps.is_empty(), &steps.join("; "))
            }
            Ok(_) => done(false, "that device is not connected or does not allow it"),
            Err(_) => done(false, "the mesh is not reachable"),
        }
    }

    /// The person confirms a dangerous action without arguments in the system dialog (an
    /// administrator's password) and the grant is spent at once; without that nothing happens.
    pub(crate) fn confirmed(&self, tool: &str) -> bool {
        let action = ActionSubject::new(tool, &[]);
        self.confirmed_for(&action)
            .is_some_and(|approval| approval.spend(&action))
    }

    /// Asks the person to confirm `action` in the system dialog: the dialog shows the text made
    /// from `action` (the tool and every argument, verbatim) and answers with a grant bound to
    /// its digest. `None`: not confirmed. The grant is spent right before the action runs
    /// ([`Approval::spend`]), with the action as it is then.
    pub(crate) fn confirmed_for(&self, action: &ActionSubject) -> Option<Approval> {
        // whoever watches sees that this step waits for the person
        self.note(&Progress::Waiting(action.tool.clone()));
        let ask = Authenticate {
            app_id: APP_ID.to_owned(),
            app_name: "helper".to_owned(),
            action: action.text(),
            subject: Some(action.clone()),
        };
        let asked_ms = crate::grant::now_ms();
        let wait = Duration::from_millis(sysdialog::CALL_TIMEOUT_MS);
        let reply = self.client.call(&ask, wait).ok()?;
        (reply.result == AuthResult::Authorized).then_some(Approval {
            grant: reply.grant,
            asked_ms,
        })
    }

    fn power(&self, tool: &str) -> Outcome {
        let reply = match tool {
            "restart" => self.client.call(&Restart {}, CALL_TIME),
            _ => self.client.call(&PowerOff {}, CALL_TIME),
        };
        done(reply.is_ok_and(|r| r.outcome == ActionOutcome::Done), "")
    }
}

/// A confirmation the person gave, not yet used.
pub(crate) struct Approval {
    grant: Option<Grant>,
    asked_ms: u64,
}

impl Approval {
    /// Spends the grant for `action`, the action exactly as it runs now: `false` when the
    /// grant is for another action, used already, older than its question or than a minute.
    pub(crate) fn spend(self, action: &ActionSubject) -> bool {
        let now = crate::grant::now_ms();
        crate::grant::ledger()
            .spend(self.grant.as_ref(), action, self.asked_ms, now)
            .is_ok()
    }
}

/// The action `call` of `tool` stands for: the tool and every argument it declares, in that
/// order, as the call carries them – what is confirmed and what runs are made alike from it.
pub(crate) fn subject_of(tool: &tools::Tool, call: &Call) -> ActionSubject {
    let args: Vec<(&str, &str)> = tool.args.iter().map(|a| (*a, call.arg(a))).collect();
    ActionSubject::new(tool.name, &args)
}

impl BusTools<'_> {
    /// The refusal before any dialog (`Err`: the step cannot happen, so nobody is asked to
    /// confirm it): a change of a document needs Ultar Office and a valid change, a message a
    /// number and words. What the dialog then names is [`subject_of`]: every argument of the
    /// tool, in declared order – the receiver and the words of a message, the app, the
    /// document – not only the kind of action.
    fn refused_before_dialog(&self, tool: &tools::Tool, call: &Call) -> Result<(), Outcome> {
        if tool.name == "office_change" {
            if let Some(why) = crate::toolbox_office::refused(call) {
                return Err(done(false, why));
            }
            if !self.office_there() {
                return Err(done(false, tools::OFFICE_AWAY));
            }
        }
        if let Some(refused) = self.appbuilder_before_dialog(tool.name, call) {
            return Err(refused);
        }
        if let Some(refused) = self.docs_before_dialog(tool.name, call) {
            return Err(refused);
        }
        if let Some(why) = crate::toolbox_find::refused(tool.name, call) {
            return Err(done(false, why));
        }
        if let Some(why) = self.memory_refuses(tool.name, call) {
            return Err(done(false, why));
        }
        if let Some(why) = crate::toolbox_send::refused(tool.name, call) {
            return Err(done(false, why));
        }
        Ok(())
    }
}

impl Toolbox for BusTools<'_> {
    fn note(&self, progress: &Progress) {
        let _ = self.client.publish(progress);
        // the card says that the helper waits for the person
        if let Progress::Waiting(tool) = progress {
            let _ = self.client.publish(&Card {
                id: self.id,
                state: CardState::NeedsYou,
                request: self.shown.clone(),
                text: Text::key("agent.says").with(TextArg::Verbatim(tool.clone())),
            });
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn audit(&self, entry: &crate::audit::Entry) -> bool {
        let record = entry.record(self.id);
        if entry.intent {
            self.audit.deliver(record)
        } else {
            self.audit.write(record);
            true
        }
    }

    fn run(&self, call: &Call) -> Outcome {
        let Some(tool) = tools::find(&call.tool) else {
            return (StepOutcome::NotAllowed, "no such tool".to_owned());
        };
        // the badge "Helper" on the app's windows while this step works there
        let _marked = crate::toolbox_marks::Marked::begin(self.client, tool.name);
        if let Err(refused) = self.refused_before_dialog(tool, call) {
            return refused;
        }
        // dangerous in itself, or a change after the request read data from outside (P6.7)
        if crate::untrusted::confirm_reason(tool, call).is_some() {
            let approval = self.confirmed_for(&subject_of(tool, call));
            // a confirmation that arrives after the person stopped the request counts for
            // nothing; one for another action (or a used one) neither
            let Some(approval) = approval.filter(|_| !self.stopped()) else {
                return (
                    StepOutcome::NotConfirmed,
                    "the person did not confirm".to_owned(),
                );
            };
            if !approval.spend(&subject_of(tool, call)) {
                return (
                    StepOutcome::NotConfirmed,
                    "the confirmation does not fit this action".to_owned(),
                );
            }
        }
        // a change that is done is kept with its way back (S-13)
        let before = self.before_change(tool, call);
        let outcome = self.dispatch(tool.name, call);
        self.after_change(tool, call, before, &outcome);
        outcome
    }
}

/// How long the helper waits for the next words before it looks whether the answer is there.
const PIECE_WAIT: Duration = Duration::from_millis(40);

/// A number for one answer that no other caller of the model is likely to use.
fn next_stream() -> u64 {
    static NEXT: std::sync::OnceLock<std::sync::atomic::AtomicU64> = std::sync::OnceLock::new();
    let first = || u64::from_str_radix(&crate::untrusted::nonce(), 16).unwrap_or_default();
    let next = NEXT.get_or_init(|| first().into());
    next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The model on the bus: this device's, or a paired device's through the mesh.
pub struct BusThinker<'a> {
    /// The helper's connection.
    pub client: &'a Client,
    /// Where to think.
    pub brain: Brain,
    /// Why the last answer did not come.
    trouble: std::cell::Cell<Trouble>,
    /// The words of answers being written (`llm.piece`), followed from the first one on.
    pieces: std::cell::OnceCell<Option<TypedSubscription<Piece>>>,
}

impl BusTools<'_> {
    /// Uses the tool `name` – after the confirmation.
    fn dispatch(&self, name: &str, call: &Call) -> Outcome {
        let elsewhere = self
            .run_system(name, call)
            .or_else(|| self.run_update(name))
            .or_else(|| {
                self.run_flows(name, call)
                    .or_else(|| self.run_usual(name, call))
            })
            .or_else(|| self.run_memory(name, call))
            .or_else(|| self.run_send(name, call))
            .or_else(|| self.run_store(name, call))
            .or_else(|| self.run_appbuilder(name, call))
            .or_else(|| self.run_codewerk(name, call))
            .or_else(|| self.run_docs(name, call))
            .or_else(|| self.run_find(name, call))
            .or_else(|| self.run_tasks(name));
        elsewhere.unwrap_or_else(|| self.run_here(name, call))
    }

    /// The tools this device runs itself (apps, sound, radios, the mesh, the screen, the office,
    /// power) – after the confirmation and the other groups.
    fn run_here(&self, name: &str, call: &Call) -> Outcome {
        match name {
            "list_apps" => self.apps(),
            "open_app" => self.open(call.arg("app")),
            "set_volume" => self.volume(call.arg("percent")),
            "mute" => self.mute(call.arg("on")),
            "wifi" => self.wifi(call.arg("on")),
            "devices" => self.devices(),
            "continue_on" => self.continue_on(call.arg("device")),
            SEND_FILE => self.send_file(call.arg("device")),
            "ask_device" => self.ask_device(call.arg("device"), call.arg("request")),
            "bluetooth" => self.bluetooth(call.arg("on")),
            "airplane" => self.airplane(call.arg("on")),
            "media" => self.media(call.arg("button")),
            "screenshot" => self.screenshot(),
            "see_screen" => self.see_screen(),
            "lock" => self.lock(),
            "help" => Self::help(call.arg("topic")),
            "calculate" => Self::calculate(call.arg("expression")),
            "suspend" => self.suspend(),
            "office_tools" => self.office_tools(call.arg("kind")),
            "office_read" => self.office_read(call),
            "office_change" => self.office_change(call),
            "restart" | "power_off" => self.power(name),
            // a tool of the list without a line here does nothing (it must never fall through to
            // the power switch); `tests/inventory.rs` holds every tool against the bus
            _ => done(false, "this tool is not connected"),
        }
    }
}

impl Thinker for BusThinker<'_> {
    fn think(&self, system: &str, prompt: &str) -> Option<String> {
        self.ask(system, prompt, MAX_TOKENS, THINK_TIME)
    }

    fn think_long(&self, system: &str, prompt: &str) -> Option<String> {
        self.ask(system, prompt, WORKSHOP_TOKENS, WORKSHOP_THINK_TIME)
    }

    fn think_shown(
        &self,
        system: &str,
        prompt: &str,
        long: bool,
        show: &mut dyn FnMut(&str),
    ) -> Option<String> {
        let (max_tokens, wait) = if long {
            (WORKSHOP_TOKENS, WORKSHOP_THINK_TIME)
        } else {
            (MAX_TOKENS, THINK_TIME)
        };
        if self.brain != Brain::Local {
            return self.ask(system, prompt, max_tokens, wait);
        }
        let ask = CompleteStream {
            system: system.to_owned(),
            prompt: prompt.to_owned(),
            max_tokens,
            stream: next_stream(),
        };
        self.heard(self.streamed(&ask, wait + LOAD_TIME, show))
    }

    fn trouble(&self) -> Trouble {
        self.trouble.get()
    }
}

impl<'a> BusThinker<'a> {
    /// The model at `brain`.
    pub fn new(client: &'a Client, brain: Brain) -> Self {
        Self {
            client,
            brain,
            trouble: Default::default(),
            pieces: Default::default(),
        }
    }

    /// Asks this device's model and shows its words while it writes. The answer is the reply of
    /// the call; a piece that is missing only ends the showing.
    fn streamed(
        &self,
        ask: &CompleteStream,
        wait: Duration,
        show: &mut dyn FnMut(&str),
    ) -> Result<Completion, BusError> {
        let client = self.client;
        let pieces = self.pieces.get_or_init(|| client.subscribe().ok());
        let Some(pieces) = pieces else {
            return client.call(ask, wait);
        };
        std::thread::scope(|scope| {
            let call = std::thread::Builder::new()
                .name("think".into())
                .spawn_scoped(scope, || client.call(ask, wait));
            let Ok(call) = call else {
                return client.call(ask, wait);
            };
            let (mut words, mut next, mut whole) = (String::new(), 0, true);
            while !call.is_finished() {
                match pieces.recv_timeout(PIECE_WAIT) {
                    Ok(piece) if piece.stream != ask.stream => {}
                    Ok(piece) if whole && piece.seq == next => {
                        next += 1;
                        words.push_str(&piece.text);
                        show(&words);
                    }
                    Err(BusError::Timeout) => {}
                    // one is missing, or the bus is going
                    Ok(_) => whole = false,
                    Err(_) => {
                        whole = false;
                        std::thread::sleep(PIECE_WAIT);
                    }
                }
            }
            call.join().unwrap_or(Err(BusError::Closed))
        })
    }

    /// The model's words, or none – then why is kept for the person.
    fn heard(&self, reply: Result<Completion, BusError>) -> Option<String> {
        let trouble = match reply {
            Ok(said) if said.ok => return Some(said.text),
            Ok(said) => said.trouble,
            Err(BusError::Timeout) => Trouble::Slow,
            // the service that has the model is not on the bus (it ended, it is starting)
            Err(BusError::Remote(ErrorCode::UnknownService)) => Trouble::Gone,
            Err(_) => Trouble::Other,
        };
        self.trouble.set(trouble);
        None
    }

    fn ask(&self, system: &str, prompt: &str, max_tokens: u32, wait: Duration) -> Option<String> {
        let (system, prompt) = (system.to_owned(), prompt.to_owned());
        match &self.brain {
            Brain::Minimal => None,
            Brain::Local => {
                let ask = Complete {
                    system,
                    prompt,
                    max_tokens,
                };
                self.heard(self.client.call(&ask, wait + LOAD_TIME))
            }
            Brain::Cloud => {
                let ask = CloudComplete {
                    system,
                    prompt,
                    max_tokens,
                };
                self.heard(self.client.call(&ask, wait))
            }
            Brain::Mesh(device) => {
                let ask = Think {
                    device: Some(device.clone()),
                    system,
                    prompt,
                    max_tokens,
                };
                let reply = self.client.call(&ask, wait).ok()?;
                reply.ok.then_some(reply.text)
            }
        }
    }
}
