//! The VPN service on the bus: `vpn.state`, `vpn.import`, `vpn.set`,
//! `vpn.remove`; the tunnels saved below the state directory (one checked
//! file per tunnel, mode 0600, holding its keys); the wish (on, which one)
//! kept across restarts.

use crate::conf::{self, TunnelConf};
use crate::names;
use crate::tunnel::{Tunnel, TunnelError};
use crate::ultar;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use ultar_bus::messages::vpn::{
    Import, ImportOutcome, ImportReply, RemoveVpn, SetVpn, VpnOutcome, VpnProfile, VpnReply,
    VpnState, VpnStatus, VpnUnavailable, MAX_NAME, MAX_PROFILES, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_hal_netlink::tun;
use ultar_service::log::{Level, Record};
use ultar_svckit::store::{self, StoreError};
use ultar_svckit::{Bus, Service};

/// How often the tunnel's numbers are read.
pub const TICK: Duration = Duration::from_secs(2);
/// A handshake younger than this means "up".
pub const UP_WITHIN: Duration = Duration::from_secs(180);
/// Ticks between two attempts to start a wanted tunnel whose server's name was not found (no
/// network yet, as at the start of the device).
const RETRY_TICKS: u32 = 5;
/// A server that has left a handshake without an answer for so long may have another address by now (it
/// is asked every five seconds) …
const SILENT: Duration = Duration::from_secs(20);
/// … and its name is asked for this often until it answers.
const LOOK_EVERY: Duration = Duration::from_secs(30);

/// What is kept across restarts.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq, Debug)]
pub struct Wish {
    /// The tunnel wanted on.
    pub on: bool,
    /// The last tunnel used.
    pub last: Option<String>,
}

/// The VPN service.
pub struct VpnService {
    root: PathBuf,
    dir: PathBuf,
    wish: Wish,
    profiles: BTreeMap<String, TunnelConf>,
    tunnel: Option<Tunnel>,
    active: Option<String>,
    failed: bool,
    /// ticks until the wanted tunnel is tried again (`None`: no attempt is due)
    retry: Option<u32>,
    index: u32,
    last: Option<VpnState>,
    /// where the server is now: the answer comes here
    look: Option<Receiver<Vec<SocketAddr>>>,
    looked: Option<Instant>,
}

/// The wish as it was kept. A file that is there but cannot be read says nothing about what the
/// person wanted: then the VPN counts as wanted – the lock of a full tunnel stays until they switch
/// it off.
fn wish(kept: Result<Wish, StoreError>) -> Wish {
    match kept {
        Ok(w) => w,
        Err(StoreError::Missing) => Wish::default(),
        Err(_) => Wish {
            on: true,
            last: None,
        },
    }
}

/// A name is 1–32 of `[a-z0-9_-]`.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl VpnService {
    /// A service with the TUN device below `root`, its files below `state`.
    pub fn new(root: PathBuf, state: PathBuf) -> VpnService {
        let dir = state.join("tunnels");
        // The service's own directory below the network service's (0700).
        let _ = create_private_dir(&state);
        let mut profiles = BTreeMap::new();
        if let Ok(list) = std::fs::read_dir(&dir) {
            for e in list.flatten().take(MAX_PROFILES) {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name_ok(&name) {
                    continue;
                }
                if let Ok(c) = store::load::<TunnelConf>(&e.path()) {
                    profiles.insert(name, c);
                }
            }
        }
        VpnService {
            wish: wish(store::load(&state.join("vpn"))),
            root,
            dir,
            profiles,
            tunnel: None,
            active: None,
            failed: false,
            retry: None,
            index: std::process::id(),
            last: None,
            look: None,
            looked: None,
        }
    }

    fn wish_file(&self) -> PathBuf {
        self.dir.with_file_name("vpn")
    }

    fn unavailable(&self) -> Option<VpnUnavailable> {
        (!tun::control_path(&self.root).exists()).then_some(VpnUnavailable::NoTun)
    }

    /// The state as published.
    pub fn state(&self) -> VpnState {
        let stats = self.tunnel.as_ref().map(|t| t.stats()).unwrap_or_default();
        let status = match (&self.tunnel, self.failed && self.retry.is_none()) {
            (Some(_), _) if stats.handshake_age.is_some_and(|a| a < UP_WITHIN) => VpnStatus::Up,
            (Some(_), _) => VpnStatus::Connecting,
            (None, true) => VpnStatus::Failed,
            (None, false) if self.retry.is_some() => VpnStatus::Connecting,
            (None, false) => VpnStatus::Off,
        };
        let active = self.active.as_ref().and_then(|n| self.profiles.get(n));
        VpnState {
            available: self.unavailable().is_none(),
            unavailable: self.unavailable(),
            profiles: self
                .profiles
                .iter()
                .map(|(name, c)| VpnProfile {
                    name: name.clone(),
                    endpoint: c.endpoint.to_string(),
                    addresses: c
                        .addresses
                        .iter()
                        .map(|(a, p)| format!("{a}/{p}"))
                        .collect(),
                    full_tunnel: c.full_tunnel(),
                })
                .collect(),
            // (also one that could not start: its lock holds, and only switching it off opens that)
            active: self.active.clone().filter(|_| self.wish.on),
            status,
            handshake_age_secs: stats.handshake_age.map(|a| a.as_secs()),
            rx_bytes: stats.rx,
            tx_bytes: stats.tx,
            dns: match (&self.tunnel, active) {
                // (a name server nobody can ask would hold up every question)
                (Some(t), Some(c)) => {
                    let ok = |d: &&std::net::IpAddr| d.is_ipv4() || t.carries_ipv6();
                    c.dns.iter().filter(ok).map(|d| d.to_string()).collect()
                }
                _ => Vec::new(),
            },
        }
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.state();
        if self.last.as_ref() != Some(&now) {
            bus.retain(&now);
            self.last = Some(now);
        }
    }

    fn save_wish(&self, bus: &Bus<'_, Self>) {
        if store::save(&self.wish_file(), &self.wish).is_err() {
            bus.log(Record::new(Level::Warn, "vpn.not_saved"));
        }
    }

    /// Saves a tunnel from a `.conf` text.
    pub fn import(&mut self, name: &str, text: &str) -> ImportOutcome {
        if self.unavailable().is_some() {
            return ImportOutcome::Unavailable;
        }
        if !name_ok(name) {
            return ImportOutcome::BadName;
        }
        if self.profiles.contains_key(name) {
            return ImportOutcome::Exists;
        }
        if self.profiles.len() >= MAX_PROFILES {
            return ImportOutcome::TooMany;
        }
        let c = match conf::parse(text) {
            Ok(c) => c,
            Err((problem, line)) => return ImportOutcome::Invalid { problem, line },
        };
        if create_private_dir(&self.dir).is_err() || store::save(&self.dir.join(name), &c).is_err()
        {
            return ImportOutcome::Failed;
        }
        self.profiles.insert(name.to_owned(), c);
        ImportOutcome::Done
    }

    /// Switches a tunnel on or off.
    pub fn set(&mut self, on: bool, name: Option<String>) -> VpnOutcome {
        if self.unavailable().is_some() {
            return VpnOutcome::Unavailable;
        }
        self.tunnel = None;
        self.failed = false;
        self.retry = None;
        if !on {
            self.wish.on = false;
            ultar::unlock(&self.root);
            return VpnOutcome::Done;
        }
        let only = (self.profiles.len() == 1)
            .then(|| self.profiles.keys().next().cloned())
            .flatten();
        let Some(name) = name
            .or(self.wish.last.clone())
            .or(only)
            .filter(|n| self.profiles.contains_key(n))
        else {
            return VpnOutcome::NotFound;
        };
        let Some(c) = self.profiles.get(&name) else {
            return VpnOutcome::NotFound;
        };
        self.index = self.index.wrapping_add(1);
        self.wish = Wish {
            on: true,
            last: Some(name.clone()),
        };
        self.active = Some(name);
        match Tunnel::start(&self.root, c, self.index) {
            Ok(t) => {
                self.tunnel = Some(t);
                VpnOutcome::Done
            }
            Err(TunnelError::NoTun) => {
                self.failed = true;
                VpnOutcome::Unavailable
            }
            Err(e) => {
                self.failed = true;
                self.retry = (e == TunnelError::Resolve).then_some(RETRY_TICKS);
                VpnOutcome::Failed
            }
        }
    }

    /// One tick passed: a wanted tunnel whose server was not found is tried again when it is due.
    fn try_again(&mut self) {
        match self.retry {
            Some(0) => {
                self.set(true, None);
            }
            Some(n) => self.retry = Some(n - 1),
            None => {}
        }
    }

    /// The server does not answer: has its name another address by now? Asked on a thread, a name
    /// server may take its time; the answer counts at one of the next calls.
    pub fn look_again(&mut self) {
        match self.look.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(list)) => self.found(&list),
            Some(Err(TryRecvError::Disconnected)) | None => {}
        }
        self.look = None;
        let conf = self.active.as_ref().and_then(|n| self.profiles.get(n));
        let (Some(t), Some(conf)) = (&self.tunnel, conf) else {
            return;
        };
        let stats = t.stats();
        let early = self.looked.is_some_and(|at| at.elapsed() < LOOK_EVERY);
        let named = conf.endpoint.host.parse::<IpAddr>().is_err();
        if early || !named || stats.silent.is_none_or(|s| s < SILENT) {
            return;
        }
        self.looked = Some(Instant::now());
        let (root, at) = (self.root.clone(), conf.endpoint.clone());
        let v6 = stats.server.is_some_and(|s| s.is_ipv6());
        let (tell, heard) = channel();
        let looking = std::thread::Builder::new().name("vpn-name".into());
        let begun = looking.spawn(move || drop(tell.send(names::look_up(&root, &at, v6))));
        self.look = begun.is_ok().then_some(heard);
    }

    /// The server's name has these addresses: if none is the one in use, the tunnel goes on at the first.
    fn found(&mut self, list: &[SocketAddr]) {
        if let (Some(t), Some(first)) = (&mut self.tunnel, list.first()) {
            let stats = t.stats();
            if stats.silent.is_some() && stats.server.is_some_and(|s| !list.contains(&s)) {
                t.move_to(*first);
            }
        }
    }

    /// Deletes a tunnel (switched off first).
    pub fn remove(&mut self, name: &str) -> VpnOutcome {
        if !self.profiles.contains_key(name) {
            return VpnOutcome::NotFound;
        }
        if self.active.as_deref() == Some(name) {
            self.tunnel = None;
            self.active = None;
            self.retry = None;
            self.wish.on = false;
            ultar::unlock(&self.root);
        }
        if self.wish.last.as_deref() == Some(name) {
            self.wish.last = None;
        }
        self.profiles.remove(name);
        match std::fs::remove_file(self.dir.join(name)) {
            Ok(()) => VpnOutcome::Done,
            Err(_) => VpnOutcome::Failed,
        }
    }
}

fn create_private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if !dir.exists() {
        std::fs::DirBuilder::new().mode(0o700).create(dir)?;
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

impl Service for VpnService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        if !self.wish.on {
            // (the lock outlives this service: it may have ended between the wish and the lock)
            ultar::unlock(&self.root);
        } else if self.set(true, None) != VpnOutcome::Done {
            // (also when its tunnel is not there any more: the state says so, nothing is unlocked)
            self.failed = true;
            bus.log(Record::new(Level::Warn, "vpn.not_restored"));
        }
        self.publish(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let answered = match request.method() {
            m if m == Import::METHOD => match request.decode::<Import>() {
                Ok(i) => {
                    let outcome = self.import(&i.name, i.config.expose());
                    if outcome == ImportOutcome::Done {
                        bus.log(Record::new(Level::Notice, "vpn.imported"));
                    }
                    request.reply(&ImportReply { outcome })
                }
                Err(_) => request.fail(ErrorCode::BadPayload),
            },
            m if m == SetVpn::METHOD => match request.decode::<SetVpn>() {
                Ok(s) => {
                    let outcome = self.set(s.on, s.name);
                    self.save_wish(bus);
                    let word = if s.on { "on" } else { "off" };
                    bus.log(Record::new(Level::Info, "vpn.set").word("to", word));
                    request.reply(&VpnReply { outcome })
                }
                Err(_) => request.fail(ErrorCode::BadPayload),
            },
            m if m == RemoveVpn::METHOD => match request.decode::<RemoveVpn>() {
                Ok(r) => {
                    let outcome = self.remove(&r.name);
                    self.save_wish(bus);
                    request.reply(&VpnReply { outcome })
                }
                Err(_) => request.fail(ErrorCode::BadPayload),
            },
            _ => request.fail(ErrorCode::UnknownMethod),
        };
        let _ = answered;
        self.publish(bus);
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.try_again();
        self.look_again();
        self.publish(bus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_no_tun() {
        assert!(name_ok("office-1_x"));
        for bad in ["", "Office", "a b", "../x", &"x".repeat(33)] {
            assert!(!name_ok(bad), "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("vpnd-unit-{}", std::process::id()));
        let mut s = VpnService::new(dir.join("root"), dir.join("state"));
        assert_eq!(s.state().unavailable, Some(VpnUnavailable::NoTun));
        assert!(!s.state().available);
        assert_eq!(s.import("x", ""), ImportOutcome::Unavailable);
        assert_eq!(s.set(true, None), VpnOutcome::Unavailable);
        assert_eq!(s.remove("x"), VpnOutcome::NotFound);
        assert_eq!(s.state().status, VpnStatus::Off);
    }

    #[test]
    fn a_tunnel_that_cannot_start_stays_switched_on() {
        let dir = std::env::temp_dir().join(format!("vpnd-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("root");
        // a device that opens and is no tunnel: the start fails after the lock
        std::fs::create_dir_all(root.join("sys/kernel/ultar")).unwrap();
        std::fs::write(ultar::control(&root), "aus").unwrap();
        let tun = tun::control_path(&root);
        std::fs::create_dir_all(tun.parent().unwrap()).unwrap();
        std::fs::write(&tun, "").unwrap();
        let mut s = VpnService::new(root.clone(), dir.join("state"));
        let text = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.9.0.2/32\n\
                    [Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\n\
                    Endpoint = 192.0.2.7:51820\nAllowedIPs = 0.0.0.0/0\n";
        assert_eq!(s.import("office", text), ImportOutcome::Done);
        assert_ne!(s.set(true, None), VpnOutcome::Done);
        let lock = || std::fs::read_to_string(ultar::control(&root)).unwrap();
        assert_ne!(lock(), "aus", "nothing goes around it");
        let state = s.state();
        assert_eq!(state.status, VpnStatus::Failed);
        assert_eq!(state.active.as_deref(), Some("office"), "the person can switch it off");
        assert_eq!(s.set(false, None), VpnOutcome::Done);
        assert_eq!((s.state().active, lock().as_str()), (None, "aus"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wish_that_cannot_be_read_unlocks_nothing() {
        assert!(!wish(Err(StoreError::Missing)).on, "never used");
        assert!(wish(Err(StoreError::Damaged)).on);
        let kept = Wish {
            on: true,
            last: Some("buero".into()),
        };
        assert_eq!(wish(Ok(kept.clone())), kept);
    }
}
