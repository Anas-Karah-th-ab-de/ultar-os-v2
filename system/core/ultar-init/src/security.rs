//! What this boot proved, as `security.state` (UI plan §3.3, rule R8: a security sign never
//! lies). ultar-init is the one publisher (bus policy): it knows what the start did and folds
//! in what the services that know report – the kernel's barrier from the network service
//! (`net.firewall`), the updater's state (`update.progress`), the setting for unsigned
//! packages (settingsd). Only what is proven is `Some(true)`; what nobody reported stays
//! `None` (no green mark, no "encrypted").

use ultar_bus::messages::firewall::FirewallState;
use ultar_bus::messages::security::{SecurityFacts, UpdateHint};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_bus::messages::ssh::SshState;
use ultar_bus::messages::update::Progress;
use ultar_bus::{RawEvent, Topic};

/// The setting whose "on" lets packages without a signature in.
pub const UNSIGNED: &str = "privacy.allow_unsigned_packages";
/// The kernel's control file of the encrypted data partition (`none`, `locked`, `open`).
pub const CRYPT_CONTROL: &str = ultar_hal_system::crypt::CONTROL;
/// stage0's description of the verified root (`/ultar/verity.conf`, see `ultar-secure`).
pub const VERITY_CONF: &str = "/ultar/verity.conf";
/// Whether stage0 checks the signature of the root hash before it uses it. Until it does
/// (`ultar-secure` stage0, TODO on-device) a matching hash proves nothing about who made the
/// system: the start chain is never reported as checked.
pub const STAGE0_CHECKS_SIGNATURE: bool = false;

/// Encryption from the kernel's control file: `open` – an encrypted data partition was
/// unlocked at start; `none` – there is none; `locked` – it was not opened. Without the
/// file (another kernel) nothing is claimed.
pub fn encryption(control: Option<&str>) -> Option<bool> {
    match control?.trim() {
        "open" => Some(true),
        "none" | "locked" => Some(false),
        _ => None,
    }
}

/// The start chain from stage0's description and the verity device's status (the output of
/// `veritysetup status ultar-root`, `None` when it is not active). Without a description
/// stage0 started unprotected and claims nothing; a description without an active device,
/// or a device that reports corruption, is a failure.
pub fn boot_chain(described: bool, status: Option<&str>, signed: bool) -> Option<bool> {
    if !described {
        return None;
    }
    let state = status.and_then(|text| {
        text.lines()
            .filter_map(|l| l.trim().strip_prefix("status:"))
            .map(str::trim)
            .next()
    });
    match state {
        Some("verified") if signed => Some(true),
        Some("verified") => None,
        Some(_) | None => Some(false),
    }
}

/// The verity tool stage0 uses (`ultar-secure`).
const VERITYSETUP: &str = "/usr/lib/ultar/veritysetup";
/// The name stage0 gives the verified root.
const VERITY_NAME: &str = "ultar-root";

fn verity_status() -> Option<String> {
    let out = std::process::Command::new(VERITYSETUP)
        .args(["status", VERITY_NAME])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What this start proved (after the data partition was unlocked).
pub fn probe() -> Gather {
    let control = std::fs::read_to_string(CRYPT_CONTROL).ok();
    let described = std::path::Path::new(VERITY_CONF).exists();
    let status = if described { verity_status() } else { None };
    Gather::at_boot(
        encryption(control.as_deref()),
        boot_chain(described, status.as_deref(), STAGE0_CHECKS_SIGNATURE),
    )
}

/// The facts, kept up to date from what the services report.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Gather {
    facts: SecurityFacts,
}

impl Gather {
    /// What the start proved: encryption and the start chain.
    pub fn at_boot(encrypted: Option<bool>, boot_verified: Option<bool>) -> Self {
        Self {
            facts: SecurityFacts {
                encrypted,
                boot_verified,
                ..SecurityFacts::default()
            },
        }
    }

    /// The facts now.
    pub fn facts(&self) -> SecurityFacts {
        self.facts
    }

    /// The setting as settingsd reports it; `true` when the facts changed.
    pub fn unsigned(&mut self, value: Option<&SettingValue>) -> bool {
        let allowed = match value {
            Some(SettingValue::Flag(on)) => Some(*on),
            // not set: the default of the schema forbids them
            None => Some(false),
            Some(_) => None,
        };
        self.set(|f| f.unsigned_allowed = allowed)
    }

    /// Folds in one event of a followed topic; `true` when the facts changed. An event that
    /// does not decode changes nothing it would have proven: its fact goes back to unknown.
    pub fn event(&mut self, event: &RawEvent) -> bool {
        match event.topic.as_str() {
            FirewallState::TOPIC => {
                let state = event.decode::<FirewallState>().ok();
                self.set(|f| {
                    f.firewall = state.map(|s| s.closed());
                    f.firewall_up = state.map(|s| s.up);
                })
            }
            Progress::TOPIC => {
                let hint = event
                    .decode::<Progress>()
                    .ok()
                    .and_then(|p| UpdateHint::of(&p));
                self.set(|f| f.update = hint)
            }
            SshState::TOPIC => {
                // the switch of the developer access (OFFEN-PLAN 7.6): the lock screen names it
                let on = event.decode::<SshState>().ok().map(|s| s.on);
                self.set(|f| f.ssh = on)
            }
            Changed::TOPIC => match event.decode::<Changed>() {
                Ok(c) if c.key == UNSIGNED => self.unsigned(Some(&c.value)),
                _ => false,
            },
            _ => false,
        }
    }

    fn set(&mut self, change: impl FnOnce(&mut SecurityFacts)) -> bool {
        let before = self.facts;
        change(&mut self.facts);
        self.facts != before
    }
}

#[cfg(test)]
#[path = "security_tests.rs"]
mod tests;
