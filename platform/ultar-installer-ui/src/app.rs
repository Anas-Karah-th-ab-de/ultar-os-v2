//! The installer app: model, services and widget tree; what each click does (CLICKS.md
//! `installer.*`). Writing to a disk is not done here: [`InstallerApp::take_install`] and
//! [`InstallerApp::take_repair`] hand the confirmed plan to the caller, which runs
//! [`crate::engine::write::execute`] or [`crate::engine::repair::execute`].

use crate::action::Act;
use crate::components::{self, Effect, Scope};
use crate::engine::repair::{RepairConfirmation, RepairPlan};
use crate::engine::PartRole;
use crate::engine::{EngineError, EraseConfirmation, Plan};
use crate::model::Model;
use crate::ports::{Devices, PlanStore};
use crate::secret::Secret;
use crate::view::{self, View};
use crate::wizard::{Encryption, Step, Wizard};
use ultar_bus::{Text, TextArg};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, Response};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::widgets::{Toast, Tone};

/// How the installer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Cancelled: nothing was written; the caller restarts the machine (the medium has no other session).
    Cancelled,
    /// Installed; restart into the new system.
    Restart,
}

/// The installer.
pub struct InstallerApp {
    /// Widget tree.
    pub ui: Ui,
    /// Handles.
    pub view: View,
    /// State.
    pub model: Model,
    devices: Box<dyn Devices>,
    plans: Box<dyn PlanStore>,
    install: Option<(EraseConfirmation, Plan)>,
    repair: Option<(RepairConfirmation, RepairPlan)>,
    exit: Option<Exit>,
    toast: u32,
}

impl std::fmt::Debug for InstallerApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstallerApp")
            .field("model", &self.model)
            .finish()
    }
}

impl InstallerApp {
    /// Builds the first step.
    pub fn new(
        ui: Ui,
        wizard: Wizard,
        devices: Box<dyn Devices>,
        plans: Box<dyn PlanStore>,
    ) -> Result<InstallerApp, UiError> {
        let mut app = InstallerApp {
            ui,
            view: View::default(),
            model: Model {
                wizard,
                ..Model::default()
            },
            devices,
            plans,
            install: None,
            repair: None,
            exit: None,
            toast: 0,
        };
        app.model.wizard.prefs.lang = crate::i18n::languages()
            .iter()
            .position(|l| *l == app.ui.env().lang)
            .unwrap_or(0);
        app.rebuild()?;
        Ok(app)
    }

    /// Rebuilds the window from the model.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        self.model.wizard.name_disk(self.ui.translator());
        view::build(&mut self.ui, &self.model, &mut self.view)
    }

    /// Feeds one input event.
    pub fn handle(&mut self, event: Event) -> Result<Response, UiError> {
        let response = self.ui.handle(event);
        self.actions(response.actions.clone())?;
        Ok(response)
    }

    /// Handles toolkit actions.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            self.action(a)?;
        }
        Ok(())
    }

    /// How the installer ended, once it did.
    pub fn exit(&self) -> Option<Exit> {
        self.exit
    }

    /// The window's close request: the same question as "Cancel installation" – the installer is the only
    /// window of its session, closing it without one left an empty screen (device G1, 2026-12-23).
    pub fn ask_cancel(&mut self) -> Result<(), UiError> {
        if self.model.wizard.step >= Step::Install || self.model.cancel_dialog {
            return Ok(());
        }
        self.model.cancel_dialog = true;
        self.rebuild()
    }

    /// The confirmed installation, once (the caller writes it).
    pub fn take_install(&mut self) -> Option<(EraseConfirmation, Plan)> {
        self.install.take()
    }

    /// The confirmed repair, once (the caller writes it).
    pub fn take_repair(&mut self) -> Option<(RepairConfirmation, RepairPlan)> {
        self.repair.take()
    }

    /// Progress of the writing.
    pub fn progress(&mut self, done: u64, total: u64) -> Result<(), UiError> {
        self.model.progress = (done, total);
        if let Some(bar) = self.view.progress {
            let v = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            self.ui.set_progress(bar, Some(v.clamp(0.0, 1.0)))?;
        }
        Ok(())
    }

    /// The writing ended.
    pub fn finished(&mut self, result: Result<(), EngineError>) -> Result<(), UiError> {
        match result {
            Ok(()) => self.model.wizard.finished(),
            Err(e) => self.model.failure = Some(Text::key(e.key())),
        }
        self.rebuild()
    }

    fn say(&mut self, tone: Tone, text: Text) -> Result<(), UiError> {
        self.toast = self.toast.wrapping_add(1);
        let label = crate::i18n::label(&text, self.ui.translator());
        self.ui.show_toast(Toast::new(self.toast, tone, label))
    }

    fn action(&mut self, a: Action) -> Result<(), UiError> {
        if Some(a.node) == self.view.steps {
            if let ActionKind::Selected(i) = a.kind {
                if let Some(&step) = self.view.step_items.get(i) {
                    if self.model.wizard.jump(step) {
                        return self.entered();
                    }
                }
                return self.rebuild();
            }
            return Ok(());
        }
        let Some(act) = self.view.registry.act(a.node) else {
            return Ok(());
        };
        self.act(act, a.kind, a.node)
    }

    fn act(
        &mut self,
        act: Act,
        kind: ActionKind,
        node: ultar_ui::ui::NodeId,
    ) -> Result<(), UiError> {
        use ActionKind::{Activated, Toggled};
        let w = &mut self.model.wizard;
        match (act, kind) {
            (Act::Cancel, Activated) => {
                self.model.cancel_dialog = true;
                self.rebuild()
            }
            (Act::CancelNo, Activated) => {
                self.model.cancel_dialog = false;
                self.rebuild()
            }
            (Act::CancelYes, Activated) => {
                self.exit = Some(Exit::Cancelled);
                Ok(())
            }
            (Act::Prev, Activated) => {
                w.prev();
                self.entered()
            }
            (Act::Next, Activated) => self.next(),
            (Act::Edit(step), Activated) => {
                w.edit(step);
                self.entered()
            }
            (Act::Confirm, Toggled(on)) => {
                w.erase_confirmed = on;
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            (Act::Restart, Activated) => {
                self.exit = Some(Exit::Restart);
                Ok(())
            }
            (Act::DriversPlan(row), Activated) => self.plan(row),
            (Act::DriversAlt(row), ActionKind::Selected(i)) if i > 0 => self.try_driver(row, i - 1),
            (Act::DriversTest(row), Activated) => self.test(row),
            (Act::Component(c), Toggled(on)) => self.component(c, on),
            (Act::ModelTier | Act::ModelVoice | Act::ModelSource, _) => self.model_entry(act, kind),
            _ => self.entry(act, kind, node),
        }
    }

    /// Step 8 › Assistant: the size (one that does not fit cannot be chosen), voice control,
    /// the source.
    fn model_entry(&mut self, act: Act, kind: ActionKind) -> Result<(), UiError> {
        let a = &mut self.model.wizard.prefs.assistant;
        match (act, kind) {
            (Act::ModelTier, ActionKind::Selected(i)) if a.choose(i) => self.rebuild(),
            (Act::ModelVoice, ActionKind::Toggled(on)) => {
                a.voice = on;
                Ok(())
            }
            (Act::ModelSource, ActionKind::Selected(i)) => {
                a.choose_source(i);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Entries of the pages (choices, switches, fields).
    fn entry(
        &mut self,
        act: Act,
        kind: ActionKind,
        node: ultar_ui::ui::NodeId,
    ) -> Result<(), UiError> {
        use ActionKind::{Selected, ValueChanged};
        let w = &mut self.model.wizard;
        match (act, kind) {
            (Act::Scope, Selected(i)) => {
                w.scope = Scope::ALL.get(i).copied().unwrap_or_default();
                w.components = components::of_scope(w.scope, &w.components);
                self.rebuild()
            }
            (Act::DiskSelect, Selected(i)) => {
                w.offer_disk(i);
                self.rebuild()
            }
            (Act::DiskMode, Selected(i)) => {
                if let Some(mode) = w.modes().get(i) {
                    w.set_mode(*mode);
                }
                self.rebuild()
            }
            (Act::RepairName, ActionKind::TextChanged) => {
                let typed = self.ui.text(node).map(str::to_owned).unwrap_or_default();
                w.layout.repair.typed = typed;
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            (Act::DiskShare, ValueChanged(v)) => {
                w.layout.share = v.round().clamp(0.0, 100.0) as u8;
                w.replan();
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            (Act::EncMode, Selected(i)) => {
                w.encryption = Encryption::offered(w.machine.tpm)
                    .get(i)
                    .copied()
                    .unwrap_or(Encryption::Passphrase);
                // PIN and passphrase share the two fields: a mode change starts them empty
                w.secrets.passphrase = Default::default();
                // encrypted data needs room for the LUKS2 metadata: plan again
                w.replan();
                self.rebuild()
            }
            _ => self.typed_entry(act, kind, node),
        }
    }

    /// Manual partitioning, passphrases and the user's password.
    fn typed_entry(
        &mut self,
        act: Act,
        kind: ActionKind,
        node: ultar_ui::ui::NodeId,
    ) -> Result<(), UiError> {
        use ActionKind::Selected;
        let w = &mut self.model.wizard;
        match (act, kind) {
            (Act::ManualRole(p), Selected(i)) => {
                if let Some(role) = PartRole::ALL.get(i) {
                    w.manual_assign(p, *role);
                }
                self.rebuild()
            }
            (Act::ManualDelete(p), ActionKind::Activated) => {
                w.manual_delete(p);
                self.rebuild()
            }
            (Act::ManualCreate, ActionKind::Activated) => {
                let mib = self
                    .view
                    .manual_size
                    .and_then(|n| self.ui.text(n).ok())
                    .and_then(|t| t.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                if !self.model.wizard.manual_create(mib) {
                    self.say(Tone::Warning, Text::key("installer.manual.no_room"))?;
                }
                self.rebuild()
            }
            (Act::EncPass(i), ActionKind::TextChanged) => {
                let text = self.ui.text(node).map(str::to_owned).unwrap_or_default();
                if let Some(slot) = self.model.wizard.secrets.passphrase.get_mut(i) {
                    *slot = Secret::new(&text);
                }
                self.passphrases()?;
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            (Act::EncShow, ActionKind::Activated) => {
                self.view.shown = !self.view.shown;
                for n in self.view.passes.clone() {
                    self.ui.set_password_shown(n, self.view.shown)?;
                }
                Ok(())
            }
            (Act::Password(i), ActionKind::TextChanged) => {
                let text = self.ui.text(node).map(str::to_owned).unwrap_or_default();
                if let Some(slot) = self.model.wizard.secrets.password.get_mut(i) {
                    *slot = Secret::new(&text);
                }
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            _ => self.prefs_entry(act, kind, node),
        }
    }

    /// Entries of the steps without a board (language … time zone, account).
    fn prefs_entry(
        &mut self,
        act: Act,
        kind: ActionKind,
        node: ultar_ui::ui::NodeId,
    ) -> Result<(), UiError> {
        use ActionKind::{Selected, TextChanged, Toggled};
        let w = &mut self.model.wizard;
        match (act, kind) {
            (Act::Lang, Selected(i)) => self.language(i),
            (Act::Access(i) | Act::Extra(i), Toggled(on)) => {
                let slots = if matches!(act, Act::Access(_)) {
                    &mut w.prefs.access
                } else {
                    &mut w.prefs.extras
                };
                if let Some(slot) = slots.get_mut(i) {
                    *slot = on;
                }
                Ok(())
            }
            (Act::Keyboard, Selected(i)) => {
                w.prefs.keyboard = i;
                Ok(())
            }
            (Act::TimeZone, Selected(i)) => {
                w.prefs.timezone = i;
                Ok(())
            }
            (Act::TryOrInstall, Selected(i)) => {
                w.prefs.install = i == 1;
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            (Act::Kind, Selected(i)) => {
                w.prefs.server = i == 1;
                Ok(())
            }
            (Act::AccountField(i), TextChanged) => {
                let text = self.ui.text(node).map(str::to_owned).unwrap_or_default();
                if let Some(slot) = self.model.wizard.account.get_mut(i) {
                    *slot = text;
                }
                view::footer_state(&mut self.ui, &self.model, &self.view)
            }
            _ => Ok(()),
        }
    }

    fn next(&mut self) -> Result<(), UiError> {
        let w = &mut self.model.wizard;
        if w.step == Step::TryOrInstall && !w.prefs.install {
            self.exit = Some(Exit::Cancelled);
            return Ok(());
        }
        if w.step == Step::Summary {
            let confirmed = match w.repairs() {
                true => w.confirm_repair().map(|repair| self.repair = Some(repair)),
                false => w.confirm_install().map(|new| self.install = Some(new)),
            };
            return match confirmed {
                Ok(()) => self.rebuild(),
                Err(reason) => self.say(Tone::Warning, Text::key(reason)),
            };
        }
        match w.advance() {
            Ok(()) => self.entered(),
            Err(reason) => self.say(Tone::Warning, Text::key(reason)),
        }
    }

    /// A step was entered: load what it shows.
    fn entered(&mut self) -> Result<(), UiError> {
        let w = &mut self.model.wizard;
        match w.step {
            Step::Drivers => self.load_devices(),
            Step::Disk if w.disk.is_none() && !w.disks.is_empty() => w.offer_disk(0),
            _ => {}
        }
        self.rebuild()
    }

    /// Reads the device list (step 7).
    pub fn load_devices(&mut self) {
        match self.devices.list() {
            Ok(list) => {
                self.model.devices = list;
                self.model.devices_error = None;
            }
            Err(e) => self.model.devices_error = Some(e.text()),
        }
    }

    fn component(&mut self, c: components::Component, on: bool) -> Result<(), UiError> {
        let w = &mut self.model.wizard;
        w.scope = Scope::Custom;
        let effect = components::toggle(&mut w.components, c, on);
        self.rebuild()?;
        match effect {
            Effect::RemovedFirefox => {
                self.say(Tone::Info, Text::key("installer.hint.firefox_removed"))
            }
            Effect::AddedLinux => self.say(Tone::Info, Text::key("installer.hint.linux_added")),
            Effect::None => Ok(()),
        }
    }

    fn passphrases(&mut self) -> Result<(), UiError> {
        if let [a, b] = self.view.passes[..] {
            let differ = self.ui.text(a).ok() != self.ui.text(b).ok()
                && !self.ui.text(b).unwrap_or("").is_empty();
            let error = differ.then(|| ultar_ui::widgets::Label::key("installer.enc.differ"));
            self.ui.set_error(b, error)?;
        }
        Ok(())
    }

    fn language(&mut self, i: usize) -> Result<(), UiError> {
        let lang = crate::i18n::languages().get(i).copied().unwrap_or(Lang::Ar);
        self.model.wizard.prefs.lang = i;
        self.ui.set_lang(lang);
        self.ui.set_direction(lang.direction());
        self.rebuild()
    }

    fn plan(&mut self, row: Option<usize>) -> Result<(), UiError> {
        let devices: Vec<_> = match row {
            Some(i) => self.model.devices.get(i).cloned().into_iter().collect(),
            None => self.model.devices.clone(),
        };
        let mut text = format!("# {} hardware plan\nformat = 1\n", ultar_brand::PRODUCT);
        for d in &devices {
            let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            text.push_str(&format!(
                "\n[[device]]\naddress = \"{}\"\nhardware_id = \"{}\"\n",
                q(&d.address),
                q(&d.hardware_id)
            ));
            if let Some(l) = &d.label {
                text.push_str(&format!("label = \"{}\"\n", q(l)));
            }
        }
        let name = match row {
            Some(i) => format!("hardware-plan-{i}.toml"),
            None => "hardware-plan.toml".to_owned(),
        };
        match self.plans.save(&name, text.as_bytes()) {
            Ok(path) => self.say(
                Tone::Success,
                Text::key("installer.drivers.plan.saved").with(TextArg::Verbatim(path)),
            ),
            Err(e) => self.say(Tone::Danger, e.text()),
        }
    }

    fn try_driver(&mut self, row: usize, alt: usize) -> Result<(), UiError> {
        let Some(d) = self.model.devices.get(row).cloned() else {
            return Ok(());
        };
        let active = d.active.as_ref().map(|a| a.id.clone());
        let Some(target) = d
            .alternatives
            .iter()
            .filter(|a| Some(&a.id) != active.as_ref())
            .nth(alt)
            .cloned()
        else {
            return Ok(());
        };
        match self.devices.switch(&d.address, &target.id, &target.version) {
            Ok(info) => {
                self.model.devices[row] = info;
                self.rebuild()?;
                self.say(Tone::Success, Text::key("installer.drivers.tried"))
            }
            Err(e) => self.say(Tone::Danger, e.text()),
        }
    }

    fn test(&mut self, row: usize) -> Result<(), UiError> {
        let Some(address) = self.model.devices.get(row).map(|d| d.address.clone()) else {
            return Ok(());
        };
        match self.devices.test(&address) {
            Ok(info) => {
                let (tone, key) = crate::view::drivers_badge(&info);
                self.model.devices[row] = info;
                self.rebuild()?;
                self.say(tone, Text::key(key))
            }
            Err(e) => self.say(Tone::Danger, e.text()),
        }
    }
}
