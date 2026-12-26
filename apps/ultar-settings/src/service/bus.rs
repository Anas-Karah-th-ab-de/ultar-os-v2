//! Bus implementations of the ports – the only place of the app with bus calls.

use super::update_contract::{Apply, Check, Download, Offline, Progress};
use super::BtCall;
use super::{
    AccountPort, AccountRequest, ClipboardPort, DevicesPort, DisplayPort, FilesPort, PortError,
    PortResult, SettingsPort, StatusPort, UpdatePort,
};
use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use ultar_bus::messages::account_service as acc;
use ultar_bus::messages::audio::AudioState;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::device_service as dev;
use ultar_bus::messages::display_service as disp;
use ultar_bus::messages::docsign::{ForgetProvider, PROVIDER_SETTING};
use ultar_bus::messages::launcher::LocalesChanged;
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::settings::{
    Changed, Get, ListRequest, PanelInfo, PendingResolved, Set, SettingValue, WriteState,
};
use ultar_bus::{BusError, Call, Client, ErrorCode, TypedSubscription};

/// How long a call may take before the app reports it failed.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Calls that probe hardware (rescan, detect, driver switch) may take longer.
pub const SLOW_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest wait for a retained topic right after subscribing.
const RETAINED_WAIT: Duration = Duration::from_millis(300);

/// Maps an error of a call of `service` to what the user is told: a refusal with the service's
/// own code is read with that service's table ([`super::errors::service_text`]).
pub fn port_error(service: &str, error: BusError) -> PortError {
    match error {
        BusError::Remote(
            ErrorCode::UnknownService
            | ErrorCode::UnknownMethod
            | ErrorCode::PermissionDenied
            | ErrorCode::ServiceGone
            | ErrorCode::ServiceDown
            | ErrorCode::VersionMismatch,
        )
        | BusError::NotConnected
        | BusError::Closed => PortError::Unavailable,
        BusError::Remote(ErrorCode::Service(code)) => {
            PortError::Refused(super::errors::service_text(service, code))
        }
        _ => PortError::Failed,
    }
}

/// A call; its errors as [`port_error`] of the called service says them.
pub(crate) fn call<C: Call>(
    client: &Client,
    message: &C,
    timeout: Duration,
) -> PortResult<C::Reply> {
    client
        .call(message, timeout)
        .map_err(|e| port_error(C::SERVICE, e))
}

/// `settingsd` over the bus.
pub struct BusSettings {
    client: Client,
    changed: Option<TypedSubscription<Changed>>,
    resolved: Option<TypedSubscription<PendingResolved>>,
    locales: Option<TypedSubscription<LocalesChanged>>,
    security: Retained<ultar_bus::messages::security::SecurityFacts>,
    written: Option<TypedSubscription<WriteState>>,
    /// The last write failed, as last told.
    unsaved: bool,
    reader: Retained<ultar_bus::messages::reader::ReaderState>,
}

impl std::fmt::Debug for BusSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusSettings")
    }
}

impl BusSettings {
    /// Follows `settings.changed` and `settings.pending_resolved`.
    pub fn new(client: Client) -> BusSettings {
        BusSettings {
            changed: client.subscribe::<Changed>().ok(),
            resolved: client.subscribe::<PendingResolved>().ok(),
            locales: client.subscribe::<LocalesChanged>().ok(),
            security: Retained::new(&client),
            written: client.subscribe::<WriteState>().ok(),
            reader: Retained::new(&client),
            unsaved: false,
            client,
        }
    }
}

impl SettingsPort for BusSettings {
    fn reader(&mut self) -> PortResult<ultar_bus::messages::reader::ReaderState> {
        self.reader.get()
    }

    fn changed(&mut self) -> bool {
        let mut any = false;
        if let Some(sub) = &self.changed {
            while let Ok(Some(_)) = sub.try_recv() {
                any = true;
            }
        }
        if let Some(sub) = &self.resolved {
            while let Ok(Some(_)) = sub.try_recv() {
                any = true;
            }
        }
        any
    }

    fn locales_changed(&mut self) -> bool {
        let mut any = false;
        if let Some(sub) = &self.locales {
            while let Ok(Some(_)) = sub.try_recv() {
                any = true;
            }
        }
        any
    }

    fn unsaved(&mut self) -> bool {
        while let Some(Ok(Some(state))) = self.written.as_ref().map(|s| s.try_recv()) {
            self.unsaved = state.failed;
        }
        self.unsaved
    }

    fn list(&mut self, panel: Option<&str>) -> PortResult<Vec<PanelInfo>> {
        let request = ListRequest {
            panel: panel.map(str::to_owned),
        };
        Ok(call(&self.client, &request, CALL_TIMEOUT)?.panels)
    }

    fn get(&mut self, key: &str) -> PortResult<Option<SettingValue>> {
        let get = Get {
            key: key.to_owned(),
        };
        Ok(call(&self.client, &get, CALL_TIMEOUT)?.value)
    }

    fn set(&mut self, key: &str, value: SettingValue) -> PortResult<()> {
        let set = Set {
            key: key.to_owned(),
            value,
        };
        let result = call(&self.client, &set, CALL_TIMEOUT).map(|_| ());
        // one line per change for the log (`app-settings`): which key and whether settingsd took
        // it (or the key of its refusal) - never the value
        let verdict = match &result {
            Ok(()) => "ok".to_owned(),
            Err(e) => e.text().key,
        };
        eprintln!("ultar-settings: set {key} {verdict}");
        if result.is_ok() && key == PROVIDER_SETTING {
            // entered, also once more: the next time stamp may lead to another authority
            let told = call(&self.client, &ForgetProvider {}, CALL_TIMEOUT).is_ok();
            eprintln!("ultar-settings: signing service told of the provider: {told}");
        }
        result
    }

    fn history(&mut self) -> PortResult<Vec<ultar_bus::messages::settings_history::HistoryEntry>> {
        use ultar_bus::messages::settings_history::History;
        Ok(call(&self.client, &History {}, CALL_TIMEOUT)?.entries)
    }

    fn undo(&mut self, id: u64) -> PortResult<ultar_bus::messages::settings_history::UndoOutcome> {
        use ultar_bus::messages::settings_history::Undo;
        Ok(call(&self.client, &Undo { id }, CALL_TIMEOUT)?.outcome)
    }

    fn security(&mut self) -> PortResult<ultar_bus::messages::security::SecurityFacts> {
        self.security.get()
    }
}

/// The display service over the bus.
pub struct BusDisplay {
    client: Client,
    outputs: Option<TypedSubscription<disp::Outputs>>,
    last: Option<Vec<disp::Output>>,
}

impl std::fmt::Debug for BusDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusDisplay")
    }
}

impl BusDisplay {
    /// Subscribes to `display.outputs`.
    pub fn new(client: Client) -> BusDisplay {
        let outputs = client.subscribe::<disp::Outputs>().ok();
        BusDisplay {
            client,
            outputs,
            last: None,
        }
    }
}

impl DisplayPort for BusDisplay {
    fn outputs(&mut self) -> PortResult<Vec<disp::Output>> {
        let sub = self.outputs.as_ref().ok_or(PortError::Unavailable)?;
        if self.last.is_none() {
            if let Ok(first) = sub.recv_timeout(RETAINED_WAIT) {
                self.last = Some(first.outputs);
            }
        }
        while let Ok(Some(next)) = sub.try_recv() {
            self.last = Some(next.outputs);
        }
        let mut list = self.last.clone().ok_or(PortError::Unavailable)?;
        list.truncate(disp::MAX_OUTPUTS);
        Ok(list)
    }

    fn identify(&mut self, order: Vec<String>) -> PortResult<u32> {
        Ok(call(&self.client, &disp::Identify { order }, CALL_TIMEOUT)?.shown)
    }

    fn detect(&mut self) -> PortResult<disp::DetectReply> {
        call(&self.client, &disp::Detect {}, SLOW_TIMEOUT)
    }
}

/// The device daemon over the bus.
pub struct BusDevices(pub Client);

impl std::fmt::Debug for BusDevices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusDevices")
    }
}

fn outcome(reply: dev::OperationReply) -> PortResult<dev::DeviceInfo> {
    match reply.outcome {
        dev::Outcome::Done(info) => Ok(*info),
        dev::Outcome::Refused(refusal) => Err(PortError::Refused(refusal.reason)),
    }
}

impl DevicesPort for BusDevices {
    fn identity(&mut self) -> super::ident::Identity {
        let mut identity = call(
            &self.0,
            &ultar_bus::messages::devices::DeviceIdentity {},
            CALL_TIMEOUT,
        )
        .map(super::ident::Identity::from)
        .unwrap_or_default();
        let imei = ultar_bus::messages::modem::ModemImei;
        identity.imei = call(&self.0, &imei, super::ident::IMEI_TIMEOUT)
            .ok()
            .and_then(|r| r.imei);
        identity
    }

    fn list(&mut self) -> PortResult<dev::ListReply> {
        call(&self.0, &dev::List {}, CALL_TIMEOUT)
    }

    fn switch(
        &mut self,
        address: &str,
        driver: &str,
        version: &str,
    ) -> PortResult<dev::DeviceInfo> {
        let switch = dev::Switch {
            address: address.to_owned(),
            driver: driver.to_owned(),
            version: version.to_owned(),
        };
        outcome(call(&self.0, &switch, SLOW_TIMEOUT)?)
    }

    fn rollback(&mut self, address: &str) -> PortResult<dev::DeviceInfo> {
        let rollback = dev::Rollback {
            address: address.to_owned(),
        };
        outcome(call(&self.0, &rollback, SLOW_TIMEOUT)?)
    }

    fn rescan(&mut self) -> PortResult<Vec<dev::DeviceInfo>> {
        let reply = call(&self.0, &dev::Rescan { address: None }, SLOW_TIMEOUT)?;
        reply.devices.map_err(|r| PortError::Refused(r.reason))
    }
}

/// The updater over the bus.
pub struct BusUpdate {
    client: Client,
    progress: Option<TypedSubscription<Progress>>,
    last: Option<Progress>,
}

impl std::fmt::Debug for BusUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusUpdate")
    }
}

impl BusUpdate {
    /// Subscribes to `update.progress`.
    pub fn new(client: Client) -> BusUpdate {
        let progress = client.subscribe::<Progress>().ok();
        BusUpdate {
            client,
            progress,
            last: None,
        }
    }
}

/// A call of the updater: its refusals carry the updater's own codes, said with the updater's
/// texts (`update.error.*`, [`super::errors::service_text`]) – never as a code of the settings
/// service.
fn update_call<C: Call>(client: &Client, message: &C) -> PortResult<()> {
    call(client, message, CALL_TIMEOUT).map(|_| ())
}

impl UpdatePort for BusUpdate {
    fn check(&mut self) -> PortResult<()> {
        update_call(&self.client, &Check {})
    }

    fn download(&mut self) -> PortResult<()> {
        let download = Download {
            allow_metered: true,
        };
        update_call(&self.client, &download)
    }

    fn apply(&mut self) -> PortResult<()> {
        update_call(&self.client, &Apply {})
    }

    fn offline(&mut self, path: &str) -> PortResult<()> {
        let offline = Offline {
            path: path.to_owned(),
            allow_downgrade: false,
        };
        update_call(&self.client, &offline)
    }

    fn progress(&mut self) -> Option<(String, Option<String>)> {
        if let Some(sub) = &self.progress {
            while let Ok(Some(next)) = sub.try_recv() {
                self.last = Some(next);
            }
        }
        self.last
            .as_ref()
            .map(|p| (p.phase.key().to_owned(), p.error_key.clone()))
    }
}

/// The account service over the bus.
pub struct BusAccount(pub Client);

impl std::fmt::Debug for BusAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusAccount")
    }
}

fn account_reply(reply: acc::Reply) -> PortResult<acc::AccountState> {
    reply.outcome.map_err(|r| PortError::Refused(r.reason))
}

impl AccountPort for BusAccount {
    fn state(&mut self) -> PortResult<acc::AccountState> {
        account_reply(call(&self.0, &acc::Status {}, CALL_TIMEOUT)?)
    }

    fn request(&mut self, request: AccountRequest) -> PortResult<acc::AccountState> {
        let c = &self.0;
        let t = SLOW_TIMEOUT;
        let reply = match request {
            AccountRequest::SignIn { user, password } => {
                call(c, &acc::SignIn { user, password }, t)
            }
            AccountRequest::PortalStart { user, password } => {
                call(c, &acc::PortalStart { user, password }, t)
            }
            AccountRequest::PortalCancel => call(c, &acc::PortalCancel {}, t),
            AccountRequest::SignOut => call(c, &acc::SignOut {}, t),
            AccountRequest::SetServer(server) => call(c, &acc::SetServer { server }, t),
            AccountRequest::SetService(service, on) => call(c, &acc::SetService { service, on }, t),
            AccountRequest::ChangePassword { old, new } => {
                call(c, &acc::ChangePassword { old, new }, t)
            }
            AccountRequest::Delete(password) => call(c, &acc::Delete { password }, t),
            AccountRequest::DeviceSignOut(device) => call(c, &acc::DeviceSignOut { device }, t),
            AccountRequest::DeviceRemove(device) => call(c, &acc::DeviceRemove { device }, t),
        }?;
        account_reply(reply)
    }
}

/// The user's documents folder (saving is atomic: temp file, fsync, rename).
#[derive(Debug, Clone)]
pub struct DocumentsFiles {
    /// The folder.
    pub dir: PathBuf,
}

impl FilesPort for DocumentsFiles {
    fn save(&mut self, name: &str, bytes: &[u8]) -> PortResult<String> {
        let safe = !name.is_empty()
            && name.len() <= 128
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !name.starts_with('.');
        if !safe {
            return Err(PortError::Failed);
        }
        let target = self.dir.join(name);
        let temp = self.dir.join(format!(".{name}.tmp"));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            let mut file = std::fs::File::create(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            std::fs::rename(&temp, &target)?;
            std::fs::File::open(&self.dir)?.sync_all()
        };
        write().map_err(|_| {
            let _ = std::fs::remove_file(&temp);
            PortError::Failed
        })?;
        Ok(target.display().to_string())
    }
}

/// Text waiting to be offered on the clipboard by the window loop.
#[derive(Debug, Clone, Default)]
pub struct ClipboardQueue(pub Rc<RefCell<Option<String>>>);

impl ClipboardPort for ClipboardQueue {
    fn copy(&mut self, text: &str) -> PortResult<()> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }
}

/// Network, Bluetooth and sound state over the bus: the services' retained topics.
pub struct BusStatus {
    client: Client,
    net: Retained<NetState>,
    bluetooth: Retained<BluetoothState>,
    audio: Retained<AudioState>,
    power: Retained<ultar_bus::messages::power::PowerState>,
    modem: Retained<ultar_bus::messages::modem::ModemSummary>,
    /// The changes of the Wi-Fi, Network and Sound pages.
    pub(crate) connect: super::connect::BusConnect,
}

impl std::fmt::Debug for BusStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusStatus")
    }
}

/// The last value of a retained topic (the service sends it on subscribe). Only the first
/// read waits for it: a topic nobody publishes (no modem) does not hold up every later look.
pub(crate) struct Retained<T: ultar_bus::Topic> {
    sub: Option<TypedSubscription<T>>,
    last: Option<T>,
    waited: bool,
}

impl<T: ultar_bus::Topic + Clone> Retained<T> {
    pub(crate) fn new(client: &Client) -> Self {
        Retained {
            sub: client.subscribe::<T>().ok(),
            last: None,
            waited: false,
        }
    }

    pub(crate) fn get(&mut self) -> PortResult<T> {
        let sub = self.sub.as_ref().ok_or(PortError::Unavailable)?;
        if self.last.is_none() && !self.waited {
            self.waited = true;
            if let Ok(first) = sub.recv_timeout(RETAINED_WAIT) {
                self.last = Some(first);
            }
        }
        while let Ok(Some(next)) = sub.try_recv() {
            self.last = Some(next);
        }
        self.last.clone().ok_or(PortError::Unavailable)
    }
}

impl BusStatus {
    /// Subscribes to `net.state`, `bluetooth.state`, `audio.state` and `power.state`.
    pub fn new(client: &Client) -> BusStatus {
        BusStatus {
            client: client.clone(),
            net: Retained::new(client),
            bluetooth: Retained::new(client),
            audio: Retained::new(client),
            power: Retained::new(client),
            modem: Retained::new(client),
            connect: super::connect::BusConnect::new(client.clone()),
        }
    }
}

impl StatusPort for BusStatus {
    fn net(&mut self) -> PortResult<NetState> {
        self.net.get()
    }

    fn bluetooth(&mut self) -> PortResult<BluetoothState> {
        self.bluetooth.get()
    }

    fn audio(&mut self) -> PortResult<AudioState> {
        self.audio.get()
    }

    fn power(&mut self) -> PortResult<ultar_bus::messages::power::PowerState> {
        self.power.get()
    }

    fn modem(&mut self) -> PortResult<ultar_bus::messages::modem::ModemSummary> {
        self.modem.get()
    }

    fn bt_devices(&mut self) -> PortResult<Vec<ultar_bus::messages::bluetooth::Device>> {
        use ultar_bus::messages::bluetooth::{BtOutcome, Devices};
        let r = call(&self.client, &Devices {}, CALL_TIMEOUT)?;
        match r.outcome {
            BtOutcome::Done => Ok(r.devices),
            _ => Err(PortError::Unavailable),
        }
    }

    fn bt_call(&mut self, c: BtCall) -> PortResult<()> {
        use ultar_bus::messages::bluetooth::{Connect, Disconnect, Forget, Pair, Scan, Set};
        let r = match c {
            BtCall::Scan(on) => call(&self.client, &Scan { on }, CALL_TIMEOUT)?,
            BtCall::Pair(id) => call(&self.client, &Pair { id }, CALL_TIMEOUT)?,
            BtCall::Connect(id, true) => call(&self.client, &Connect { id }, SLOW_TIMEOUT)?,
            BtCall::Connect(id, false) => call(&self.client, &Disconnect { id }, CALL_TIMEOUT)?,
            BtCall::Forget(id) => call(&self.client, &Forget { id }, CALL_TIMEOUT)?,
            BtCall::Power(on) => call(&self.client, &Set { on }, CALL_TIMEOUT)?,
        };
        super::errors::bt_done(r.outcome)
    }
}
