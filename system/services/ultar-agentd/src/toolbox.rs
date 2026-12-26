//! The tools on the real system: each one is a typed call on the system bus, made with
//! the helper's own identity. What the bus policy does not allow the helper, it cannot do.

use crate::clock::Now;
use crate::tools::{self, Call, Outcome, Toolbox};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;
use ultar_bus::messages::agent::{Card, CardState, Progress, StepOutcome};
use ultar_bus::messages::audio::{AudioOutcome, SetMute, SetVolume};
use ultar_bus::messages::launcher::{launcher_id, List, Role, Start};
use ultar_bus::messages::launcher::{FileOfferArm, PickTicket};
use ultar_bus::messages::mesh::{HandoffSend, MeshState, SendFile, SendOutcome};
use ultar_bus::messages::mesh_remote::{Act, ACT_TIME};
use ultar_bus::messages::net::{NetOutcome, SetWifi};
use ultar_bus::messages::power::{ActionOutcome, PowerOff, Restart};
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::{Client, Text, TextArg};

pub(crate) const CALL_TIME: Duration = Duration::from_secs(5);
/// How long another device's helper may take (the mesh says earlier when the device is gone).
const REMOTE_TIME: Duration = ACT_TIME.saturating_add(CALL_TIME);
/// The bus identity of the service that sends files to the person's devices.
const MESH_IDENTITY: &str = "system.mesh";
/// The tool that lets the person choose a file and offers it to a paired device.
const SEND_FILE: &str = "send_file";
/// The helper's app id in the trusted dialog.
pub const APP_ID: &str = "org.ultar.helper";
/// What `open_app` tells for an id nobody has; the ids there are follow.
pub const NO_SUCH_APP: &str = "no app with this id could be opened; the installed ids: ";

/// What the steps of one request led to so far, as far as it decides about the next one.
#[derive(Default)]
pub struct SoFar {
    /// Steps in a row that failed although the person had agreed to them ([`tools::IN_VAIN`]).
    pub vain: std::sync::atomic::AtomicU8,
    /// The person named a sheet that their workbook has not: the sentence that says so, and how
    /// often another one was tried all the same.
    pub no_sheet: std::sync::Mutex<Option<(Text, u32)>>,
}

/// The tools on the bus.
pub struct BusTools<'a> {
    /// The helper's connection.
    pub client: &'a Client,
    /// What the helper reaches now, in words for the model.
    pub reach: String,
    /// What the helper did lately, in words for the model.
    pub lately: String,
    /// When the request came (`None`: nothing in it asks a model, or the clock is not set).
    pub now: Option<Now>,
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
    /// What the steps of this request led to so far.
    pub sofar: SoFar,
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

    /// Opens an app, or `uri` in it. What the person at this device asked for comes to the front
    /// with the keyboard (the shell's sign); what a flow or another device asked for opens behind
    /// what somebody works with here (docs/archiv/integration/ultar-agentd.md).
    pub(crate) fn show(&self, app: &str, uri: Option<String>) -> bool {
        let start = Start {
            app: launcher_id(app).to_owned(),
            role: Role::Ui,
            activation_token: None,
            uri,
            new_window: false,
        };
        let start = if self.limits.from_outside {
            start
        } else {
            start.signed(self.client)
        };
        self.client.call(&start, CALL_TIME).is_ok()
    }

    /// `open_app`. An id the launcher does not start is answered with those there are: a small
    /// model made one up („open the camera“ → "12345", 25.12.2026) and would stop there.
    fn open_app(&self, app: &str) -> Outcome {
        if self.show(app, None) {
            return done(true, "");
        }
        match self.apps() {
            (StepOutcome::Done, ids) => done(false, &format!("{NO_SUCH_APP}{ids}")),
            _ => done(false, ""),
        }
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
                let kind = crate::toolbox_device::kind_told(p);
                format!("{} = {} ({how}{kind})", p.id, p.name)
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
    /// (up to `PICK_WAIT`) the card says that the helper waits for the person
    /// (OFFEN-PLAN 5.12); a request the person stopped meanwhile sends nothing.
    fn send_file(&self, device: &str) -> Outcome {
        self.note(&Progress::Waiting(SEND_FILE.to_owned()));
        let pick = PickTicket {
            service: MESH_IDENTITY.to_owned(),
            start: String::new(),
        };
        let chosen = match self.client.call(&pick, crate::toolbox_send::PICK_WAIT) {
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

    fn power(&self, tool: &str) -> Outcome {
        let reply = match tool {
            "restart" => self.client.call(&Restart {}, CALL_TIME),
            _ => self.client.call(&PowerOff {}, CALL_TIME),
        };
        done(reply.is_ok_and(|r| r.outcome == ActionOutcome::Done), "")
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
    /// confirm it): a setting must be there and take the value, a change of a document needs Ultar
    /// Office, arguments that fit its tool and a document that opens, a message a number and
    /// words. What the dialog then names is [`Self::subject`]: every argument of the tool, in
    /// declared order – the receiver and the words of a message, the app, the document – not only
    /// the kind of action.
    pub(crate) fn refused_before_dialog(
        &self,
        tool: &tools::Tool,
        call: &Call,
    ) -> Result<(), Outcome> {
        if let Some(refused) = self.values_refused(tool, call) {
            return Err(refused);
        }
        if tool.name == "office_change" {
            if let Some(why) = self.office_refuses(call, true) {
                return Err(done(false, &why));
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
        self.stop.load(SeqCst)
    }

    fn mend(&self, call: Call) -> Call {
        self.mended(call)
    }

    fn no_way(&self) -> Option<(Text, bool)> {
        let (text, tries) = self.sofar.no_sheet.lock().ok()?.clone()?;
        Some((text, tries > 1))
    }

    fn now(&self) -> Option<Now> {
        self.now.clone()
    }

    fn may_recall(&self, request: &str) -> bool {
        let book = self.memory.as_ref();
        book.is_some_and(|book| book.may_answer(request))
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
        // the device by the name the person uses; none like that: nobody is asked for anything
        let device = match self.meant_device(call) {
            Ok(device) => device,
            Err(refused) => return refused,
        };
        let (call, shown) = device
            .as_ref()
            .map_or((call, call), |d| (&d.call, &d.shown));
        // the badge "Helper" on the app's windows while this step works there
        let _marked = crate::toolbox_marks::Marked::begin(self.client, tool.name);
        if let Err(refused) = self.refused_before_dialog(tool, call) {
            return refused;
        }
        // dangerous in itself, or a change after the request read data from outside (P6.7); a
        // flow asks by itself, once every step of it was looked at
        let reason = crate::untrusted::confirm_reason(tool, call);
        let reason = reason.filter(|_| tool.name != crate::toolbox_flows::SAVE);
        if let Some(reason) = reason {
            if self.sofar.vain.load(SeqCst) >= tools::IN_VAIN {
                return done(false, tools::ASKED_ENOUGH);
            }
            if let Err(refused) = self.agreed(&self.subject(tool, shown), reason) {
                return refused;
            }
        }
        // a change that is done is kept with its way back (S-13)
        let before = self.before_change(tool, call);
        let outcome = self.dispatch(tool.name, call);
        self.after_change(tool, call, before, &outcome);
        if reason.is_some() {
            let failed = outcome.0 == StepOutcome::Failed;
            let vain = &self.sofar.vain;
            let count = if failed { vain.load(SeqCst) + 1 } else { 0 };
            vain.store(count, SeqCst);
        }
        outcome
    }
}

impl BusTools<'_> {
    /// The person agrees to exactly `action`; `Err`: they did not.
    pub(crate) fn agreed(
        &self,
        action: &ActionSubject,
        reason: crate::untrusted::Confirm,
    ) -> Result<(), Outcome> {
        let no = |told: &str| Err((StepOutcome::NotConfirmed, told.to_owned()));
        // a confirmation that arrives after the person stopped the request counts for
        // nothing; one for another action (or a used one) neither
        let approval = self.confirmed_for(action, reason.why());
        let Some(approval) = approval.filter(|_| !self.stopped()) else {
            return no("the person did not confirm");
        };
        if !approval.spend(action) {
            return no("the confirmation does not fit this action");
        }
        Ok(())
    }
}

impl BusTools<'_> {
    /// Uses the tool `name` – after the confirmation.
    fn dispatch(&self, name: &str, call: &Call) -> Outcome {
        let elsewhere = self
            .run_system(name, call)
            .or_else(|| self.run_update(name))
            .or_else(|| self.run_flows(name, call))
            .or_else(|| self.run_usual(name, call))
            .or_else(|| self.run_memory(name, call))
            .or_else(|| self.run_send(name, call))
            .or_else(|| self.run_store(name, call))
            .or_else(|| self.run_appbuilder(name, call))
            .or_else(|| self.run_codewerk(name, call))
            .or_else(|| self.run_apptest(name, call))
            .or_else(|| self.run_docs(name, call))
            .or_else(|| self.run_find(name, call))
            .or_else(|| self.run_sight(name, call))
            .or_else(|| self.run_tasks(name));
        elsewhere.unwrap_or_else(|| self.run_here(name, call))
    }

    /// The tools this device runs itself (apps, sound, radios, the mesh, the screen, the office,
    /// power) – after the confirmation and the other groups.
    fn run_here(&self, name: &str, call: &Call) -> Outcome {
        match name {
            "list_apps" => self.apps(),
            "open_app" => self.open_app(call.arg("app")),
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
