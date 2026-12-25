//! Devices on a USB4 port that want PCIe: what the kernel says about them, who was allowed, who was asked.
//!
//! The kernel lets nothing on such a port reach memory before somebody said yes; it lists what waits in
//! `/sys/kernel/ultar/usb4` and takes the answers there (`kernel/ultar-kern/src/drivers/usb4_consent.rs`). This module keeps
//! the answers across restarts – the file `external.toml` in the state directory, by the device's own id – and knows
//! which question is open. Asking the person is [`crate::asking`]'s part.
//!
//! A device that gives no id of its own (the firmware connected it before the system started) is allowed by its port
//! and for as long as it stays plugged in; that is not remembered.

use crate::bus::convert::refuse;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use ultar_bus::messages::device_external::{ExternalDevice, ExternalState};
use ultar_bus::messages::device_service::{Refusal, RefusalKind};

/// The kernel's file below the system root.
const CONTROL: &str = "sys/kernel/ultar/usb4";
/// The file with the allowed devices in the state directory.
pub const FILE: &str = "external.toml";
/// Most devices remembered (as many as the kernel takes).
pub const MOST: usize = 64;
/// Longest name kept (characters).
const NAME: usize = 100;

/// The kernel says EBUSY while something on the device is in use.
const EBUSY: i32 = 16;

#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    #[serde(default)]
    device: Vec<SavedDevice>,
}

#[derive(Serialize, Deserialize)]
struct SavedDevice {
    id: String,
    #[serde(default)]
    name: String,
}

/// What a look at the kernel's list brought.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Devices nobody was asked about yet.
    pub ask: Vec<ExternalDevice>,
    /// Questions that are void: the device is gone or was allowed another way.
    pub withdraw: Vec<u64>,
    /// The list is another one than at the last look.
    pub changed: bool,
}

/// The kernel's side: its list and where answers go.
pub trait Kernel: Send {
    /// The list as text; empty when this kernel has none.
    fn list(&self) -> String;
    /// Takes `allow <id>` or `forbid <id>`.
    fn tell(&self, line: &str) -> std::io::Result<()>;
}

/// The control file of the running kernel.
struct ControlFile(PathBuf);

impl Kernel for ControlFile {
    fn list(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap_or_default()
    }

    fn tell(&self, line: &str) -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).open(&self.0)?;
        file.write_all(line.as_bytes())
    }
}

/// The devices and what was said about them.
pub struct External {
    kernel: Box<dyn Kernel>,
    file: PathBuf,
    allowed: BTreeMap<String, String>,
    seen: Vec<ExternalDevice>,
    /// Asked about since they were plugged in; the open question's number, `None` once it was answered.
    asked: BTreeMap<String, Option<u64>>,
}

/// Whether `id` is a device's own id (else it is a port's address).
fn own_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The kernel's lines: `device <id> waits|on <maker:model> <route> <name>`, `port <address> waits|on`.
fn read(text: &str) -> Vec<ExternalDevice> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut words = line.splitn(6, ' ');
        let (what, id, state) = (words.next(), words.next(), words.next());
        let (Some(what @ ("device" | "port")), Some(id), Some(state)) = (what, id, state) else {
            continue;
        };
        let state = match state.trim() {
            "waits" => ExternalState::Waiting,
            "on" => ExternalState::On,
            _ => continue,
        };
        let device = what == "device";
        let hardware = words.next().filter(|_| device).map(str::to_owned);
        let name = words.nth(1).filter(|_| device).unwrap_or_default();
        found.push(ExternalDevice {
            id: id.to_owned(),
            name: name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(NAME)
                .collect(),
            hardware,
            state,
        });
    }
    found
}

impl External {
    /// Reads what was allowed before (below `state`) and tells the kernel of the system at `root`.
    pub fn start(root: &Path, state: &Path) -> Self {
        Self::with(Box::new(ControlFile(root.join(CONTROL))), state)
    }

    /// [`External::start`] with another kernel side.
    pub fn with(kernel: Box<dyn Kernel>, state: &Path) -> Self {
        let file = state.join(FILE);
        let saved: Option<Saved> = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| toml::from_str(&text).ok());
        let devices = saved.map(|s| s.device).unwrap_or_default();
        let external = Self {
            kernel,
            file,
            allowed: devices
                .into_iter()
                .filter(|d| own_id(&d.id))
                .take(MOST)
                .map(|d| (d.id, d.name))
                .collect(),
            seen: Vec::new(),
            asked: BTreeMap::new(),
        };
        for id in external.allowed.keys() {
            // (a kernel without USB4 has no such file: then there is nobody to tell)
            let _ = external.kernel.tell(&format!("allow {id}\n"));
        }
        external
    }

    fn save(&self) -> std::io::Result<()> {
        let device = self.allowed.iter().map(|(id, name)| SavedDevice {
            id: id.clone(),
            name: name.clone(),
        });
        let saved = Saved {
            format: 1,
            device: device.collect(),
        };
        let text = toml::to_string(&saved).map_err(std::io::Error::other)?;
        let dir = self.file.parent().unwrap_or(Path::new("/"));
        std::fs::create_dir_all(dir)?;
        let temp = self.file.with_extension("tmp");
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temp, &self.file)?;
        std::fs::File::open(dir)?.sync_all()
    }

    /// Looks at the kernel's list.
    pub fn look(&mut self) -> Changes {
        let seen = read(&self.kernel.list());
        let mut withdraw = Vec::new();
        self.asked.retain(|id, note| {
            let state = seen.iter().find(|d| d.id == *id).map(|d| d.state);
            if state != Some(ExternalState::Waiting) {
                withdraw.extend(note.take());
            }
            state.is_some()
        });
        let new = |d: &&ExternalDevice| {
            d.state == ExternalState::Waiting && !self.asked.contains_key(&d.id)
        };
        let ask = seen.iter().filter(new).cloned().collect();
        let changed = seen != self.seen;
        self.seen = seen;
        Changes {
            ask,
            withdraw,
            changed,
        }
    }

    /// The person is being asked about `id`: the question has the number `note`.
    pub fn asked(&mut self, id: &str, note: u64) {
        self.asked.insert(id.to_owned(), Some(note));
    }

    /// The question with the number `note` was answered: the device it was about.
    pub fn answered(&mut self, note: u64) -> Option<String> {
        let (id, open) = self.asked.iter_mut().find(|(_, n)| **n == Some(note))?;
        *open = None;
        Some(id.clone())
    }

    /// The answer could not count (the screen was locked): the question is asked again.
    pub fn ask_again(&mut self, id: &str) {
        self.asked.remove(id);
    }

    /// All devices: waiting, in use, remembered.
    pub fn list(&self) -> Vec<ExternalDevice> {
        let mut all = self.seen.clone();
        for (id, name) in &self.allowed {
            if !all.iter().any(|d| d.id == *id) {
                let (name, state) = (name.clone(), ExternalState::Known);
                all.push(ExternalDevice {
                    id: id.clone(),
                    name,
                    hardware: None,
                    state,
                });
            }
        }
        let order = |s: ExternalState| match s {
            ExternalState::Waiting => 0,
            ExternalState::On => 1,
            ExternalState::Known => 2,
        };
        all.sort_by(|a, b| (order(a.state), &a.id).cmp(&(order(b.state), &b.id)));
        all
    }

    fn known(&self, id: &str) -> Option<ExternalDevice> {
        self.list().into_iter().find(|d| d.id == id)
    }

    /// The person allows `id`.
    pub fn allow(&mut self, id: &str) -> Result<(), Refusal> {
        let unknown = || refuse(RefusalKind::UnknownDevice, "devd.error.external-unknown");
        let device = self.known(id).ok_or_else(unknown)?;
        if own_id(id) && !self.allowed.contains_key(id) && self.allowed.len() >= MOST {
            return Err(refuse(
                RefusalKind::WrongPhase,
                "devd.error.external-too-many",
            ));
        }
        self.kernel
            .tell(&format!("allow {id}\n"))
            .map_err(|_| unknown())?;
        self.asked.insert(id.to_owned(), None);
        if own_id(id) {
            self.allowed.insert(id.to_owned(), device.name);
            // it works now; without the file only until the next start
            self.save().map_err(|_| not_kept())?;
        }
        Ok(())
    }

    /// The person takes the yes to `id` back.
    pub fn forbid(&mut self, id: &str) -> Result<(), Refusal> {
        let unknown = || refuse(RefusalKind::UnknownDevice, "devd.error.external-unknown");
        self.known(id).ok_or_else(unknown)?;
        match self.kernel.tell(&format!("forbid {id}\n")) {
            Err(e) if e.raw_os_error() == Some(EBUSY) => {
                return Err(refuse(
                    RefusalKind::WrongPhase,
                    "devd.error.external-in-use",
                ));
            }
            Err(_) if !self.allowed.contains_key(id) => return Err(unknown()),
            _ => {}
        }
        // it stays plugged in and waits again: that was just answered
        self.asked.insert(id.to_owned(), None);
        if self.allowed.remove(id).is_some() {
            self.save().map_err(|_| not_kept())?;
        }
        Ok(())
    }
}

/// The yes or no counts now, but could not be written down for the next start.
fn not_kept() -> Refusal {
    refuse(
        RefusalKind::SystemUnreadable,
        "devd.error.external-not-kept",
    )
}

#[cfg(test)]
#[path = "external_tests.rs"]
mod tests;
