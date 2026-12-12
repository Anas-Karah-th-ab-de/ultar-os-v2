//! The seat's device nodes (compositor review N14): the event nodes of input
//! devices and the display nodes get owner root, the group `seat` and mode
//! `0660`, so the compositor (a member of that group) opens them and no other
//! user does; `/dev/uinput` stays root-only (`0600`). Devices made by software
//! (`uinput`, below `/devices/virtual/` in sysfs) get the seat group only when
//! their name is on the allow-list of the configuration; otherwise, and
//! whenever a node cannot be traced to its device, the node is made root-only
//! (fail closed).
//!
//! This part runs as its own small program (`ultar-devd-seat`), apart from the
//! daemon (user 804, no rights): on the Ultar kernel as its own user (848) with
//! the single right `device_nodes` – group and mode of device nodes below
//! `/dev`, nothing else, and never to its own gain; on Linux (Galaxy A30),
//! where rights do not survive the change of user, still as root. It has no
//! bus and reads only `/sys` and its configuration.
//!
//! Kernels differ: Linux and the Ultar kernel (since the compositor gap round,
//! `docs/integration/kernel-compositor-gaps.md`) keep owner and mode of device
//! nodes; older Ultar kernels refused `chown`/`chmod` below `/dev` and gated
//! the nodes by the right `raw_device` only. Which one runs is detected from
//! the result of the change, never assumed, and written to the state file
//! [`STATE_FILE`] for the compositor.

mod apply;
mod events;
pub mod light;
mod run;

pub use apply::{apply_node, scan, write_state, Applied, DeviceModes, NodeReport};
pub use events::{DeviceEvent, EventSocket};
pub use run::run;

use serde::Deserialize;
use std::path::Path;
use ultar_hal_system::seat_nodes;

/// Name of the state file in the state directory: one word, see [`DeviceModes`].
pub const STATE_FILE: &str = "modes";
/// Most names on the allow-list of software input devices.
pub const MAX_VIRTUAL: usize = 16;
/// Longest device name compared (sysfs `name`).
pub const MAX_NAME: usize = 80;

/// `/etc/ultar/devd-seat.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatConfig {
    /// Group id of the seat (`seat`, 812); never 0.
    pub group: u32,
    /// Names of software input devices that may join the seat (on-screen
    /// keyboards of the system); empty by default.
    #[serde(default)]
    pub virtual_allowed: Vec<String>,
    /// User ids whose software input devices join the seat (the Bluetooth service's keyboards
    /// and mice). The Ultar kernel names the maker of each device (`device/ultar_creator`, set by
    /// the kernel, not by the maker); without that file no device passes by owner.
    #[serde(default)]
    pub virtual_owners: Vec<u32>,
    /// Group that gets the torch's control file (`light.rs`); none: left alone.
    #[serde(default)]
    pub torch_group: Option<u32>,
    /// Group that gets the vibration motor's control files (`light.rs`); none: left alone.
    #[serde(default)]
    pub vibrator_group: Option<u32>,
    /// `ion` open to every user (`0666`), as Android has it: on the TV box the video unit's
    /// decoder in the browser's pages takes its picture memory there (`ultarmppdec`). Each
    /// buffer stays with the processes holding its descriptor. Off: `ion` belongs to the seat.
    #[serde(default)]
    pub shared_ion: bool,
}

/// Why a configuration was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Not readable.
    Read(String),
    /// Not TOML, unknown key or wrong type.
    Syntax(String),
    /// Group 0, too many or bad names.
    Bound(&'static str),
}

impl ConfigError {
    /// Key of the message for the operator.
    pub const fn key(&self) -> &'static str {
        match self {
            Self::Read(_) => "seat.config.read",
            Self::Syntax(_) => "seat.config.syntax",
            Self::Bound(_) => "seat.config.bound",
        }
    }

    /// Detail for the message (no secret is ever part of it).
    pub fn detail(&self) -> &str {
        match self {
            Self::Read(text) | Self::Syntax(text) => text,
            Self::Bound(what) => what,
        }
    }
}

impl SeatConfig {
    /// Parses and checks a configuration.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: SeatConfig =
            toml::from_str(text).map_err(|e| ConfigError::Syntax(e.message().to_owned()))?;
        if config.group == 0 {
            return Err(ConfigError::Bound("group"));
        }
        if config.virtual_allowed.len() > MAX_VIRTUAL {
            return Err(ConfigError::Bound("virtual_allowed"));
        }
        let bad = |name: &String| {
            name.trim().is_empty() || name.len() > MAX_NAME || name.chars().any(char::is_control)
        };
        if config.virtual_allowed.iter().any(bad) {
            return Err(ConfigError::Bound("virtual_allowed"));
        }
        if config.virtual_owners.len() > MAX_VIRTUAL || config.virtual_owners.contains(&0) {
            return Err(ConfigError::Bound("virtual_owners"));
        }
        Ok(config)
    }

    /// Reads and checks the file at `path` (at most 64 KiB).
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = apply::read_small(path, 64 * 1024).map_err(ConfigError::Read)?;
        Self::parse(&text)
    }
}

/// Owner, group and mode a node should have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    /// Owner.
    pub uid: u32,
    /// Group.
    pub gid: u32,
    /// Permission bits.
    pub mode: u32,
    /// Why (key of the reason).
    pub reason: Reason,
}

/// Why a node gets its owner and mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// An input device with real hardware behind it.
    SeatInput,
    /// A display node (DRM card, framebuffer).
    SeatDisplay,
    /// A software input device on the allow-list.
    AllowedVirtual,
    /// A software input device not on the allow-list: root only.
    RefusedVirtual,
    /// An event node whose device could not be found in sysfs: root only.
    Untraced,
    /// `/dev/uinput`: creating input devices stays with root.
    Uinput,
    /// `ion` for every user (`shared_ion`).
    SharedIon,
}

impl Reason {
    /// Word for journal lines and the `--once` listing.
    pub const fn word(self) -> &'static str {
        match self {
            Self::SeatInput => "seat-input",
            Self::SeatDisplay => "seat-display",
            Self::AllowedVirtual => "allowed-virtual",
            Self::RefusedVirtual => "refused-virtual",
            Self::Untraced => "untraced",
            Self::Uinput => "uinput",
            Self::SharedIon => "shared-ion",
        }
    }
}

/// True for a name below `/dev` this program looks after: `uinput`,
/// `input/event<n>`, `dri/card<n>`, `fb<n>`, and `ion` (the Exynos buffer
/// allocator the compositor's DECON output needs on the Galaxy A30).
pub fn is_seat_node(devname: &str) -> bool {
    let digits = |rest: &str| {
        !rest.is_empty() && rest.len() <= 4 && rest.bytes().all(|b| b.is_ascii_digit())
    };
    devname == "uinput"
        || devname == "ion"
        || devname.strip_prefix("input/event").is_some_and(digits)
        || devname.strip_prefix("dri/card").is_some_and(digits)
        || devname.strip_prefix("fb").is_some_and(digits)
}

/// What node `devname` (relative to `/dev`) should look like; `None` for nodes
/// this program leaves alone. `root` is the root of the tree (`/`; a prepared
/// tree in tests).
pub fn wanted(root: &Path, devname: &str, config: &SeatConfig) -> Option<Wanted> {
    if !is_seat_node(devname) {
        return None;
    }
    let root_only = |reason| Wanted {
        uid: 0,
        gid: 0,
        mode: 0o600,
        reason,
    };
    let seat = |reason| Wanted {
        uid: 0,
        gid: config.group,
        mode: 0o660,
        reason,
    };
    if devname == "uinput" {
        return Some(root_only(Reason::Uinput));
    }
    if devname == "ion" && config.shared_ion {
        return Some(Wanted {
            uid: 0,
            gid: config.group,
            mode: 0o666,
            reason: Reason::SharedIon,
        });
    }
    let Some(event) = devname.strip_prefix("input/") else {
        return Some(seat(Reason::SeatDisplay));
    };
    let class = seat_nodes::input_class(root, event);
    let Ok(device) = std::fs::canonicalize(&class) else {
        return Some(root_only(Reason::Untraced));
    };
    if !seat_nodes::is_virtual_device(&device) && !seat_nodes::declares_virtual_bus(&class) {
        return Some(seat(Reason::SeatInput));
    }
    let name = apply::read_small(&seat_nodes::input_name(&class), 256).unwrap_or_default();
    let name = name.trim();
    let by_owner =
        seat_nodes::input_creator(&class).is_some_and(|uid| config.virtual_owners.contains(&uid));
    let allowed =
        by_owner || (!name.is_empty() && config.virtual_allowed.iter().any(|n| n.trim() == name));
    Some(if allowed {
        seat(Reason::AllowedVirtual)
    } else {
        root_only(Reason::RefusedVirtual)
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
