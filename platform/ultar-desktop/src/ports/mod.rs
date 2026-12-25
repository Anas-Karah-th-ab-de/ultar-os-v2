//! The services behind the shell, as traits (so that the logic is tested without them)
//! with bus implementations in [`bus`]: settings, the app launcher, the lock screen and the
//! authentication service.

pub mod bus;
mod bus_calls;
mod bus_faces;
mod bus_mesh;
mod bus_services;
pub mod services;
pub use bus_services::LockCall;

use crate::shell::Opening;
use std::fmt;
use ultar_bus::messages::auth::{Method, Outcome as AuthOutcome, Secret, UserInfo};
use ultar_bus::messages::display_service::Projection;
use ultar_bus::messages::settings::SettingValue;

/// Why a service call did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortError {
    /// The service is not there (not started, not installed, bus down).
    Unavailable,
    /// The service refused (no permission, invalid value).
    Refused,
    /// The service is there but did not answer in time (it may still do what was asked,
    /// e.g. a slow app start the launcher finishes after the call gave up).
    Slow,
    /// The app was not started, and the launcher tells the person why itself.
    NotStarted,
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PortError::Unavailable => f.write_str("service unavailable"),
            PortError::Refused => f.write_str("service refused"),
            PortError::Slow => f.write_str("service did not answer in time"),
            PortError::NotStarted => f.write_str("the app was not started"),
        }
    }
}

impl std::error::Error for PortError {}

/// The settings service (`settings.*`).
pub trait SettingsPort: Send + Sync {
    /// The value in effect.
    fn get(&self, key: &str) -> Result<SettingValue, PortError>;
    /// Changes a value (risky ones become pending, "keep?").
    fn set(&self, key: &str, value: SettingValue) -> Result<(), PortError>;
    /// Keeps a pending value.
    fn confirm(&self, key: &str) -> Result<(), PortError>;
    /// Takes a pending value back.
    fn revert(&self, key: &str) -> Result<(), PortError>;
}

/// The display service (`display.*`, docs/archiv/integration/system-services.md): it alone tells
/// the settings which displays are connected and gives the compositor their arrangement.
pub trait DisplayPort: Send + Sync {
    /// Super+P: how the displays are used (provisional, "keep?" follows).
    fn project(&self, how: Projection) -> Result<(), PortError>;
}

/// The app launcher (`launcher.*`, docs/archiv/integration/ultar-launcher.md).
pub trait LauncherPort: Send + Sync {
    /// Starts an app's window or opens `open` in it (`launcher.start` version 2), with the sign
    /// that lets its window take the focus ([`Opening::token`]). `Refused` when the app does not
    /// declare the URI's scheme or cannot take it while it runs (launcher errors 11 and 12).
    /// `true`: the app was running already (nothing was started).
    fn start(&self, app: &str, open: &Opening) -> Result<bool, PortError>;
    /// Ends the app's window program (`launcher.stop`; the launcher ends it, after its grace time
    /// by force).
    fn stop(&self, app: &str) -> Result<(), PortError>;
    /// The installed apps' ids (`launcher.list`).
    fn installed(&self) -> Result<Vec<String>, PortError>;
    /// The app that opens `uri` by default (`launcher.resolve`: `apps.default.*`, only an
    /// installed app that declares it); `None` when there is none.
    fn resolve(&self, uri: &str) -> Result<Option<String>, PortError>;
}

/// The lock screen (`lock.lock`).
pub trait LockPort: Send + Sync {
    /// Locks now.
    fn lock(&self) -> Result<(), PortError>;
}

/// The authentication service (`auth.*`).
pub trait AuthPort: Send + Sync {
    /// The users that can sign in.
    fn users(&self) -> Result<Vec<UserInfo>, PortError>;
    /// Checks a secret.
    fn verify(&self, user: &str, method: Method, secret: Secret) -> Result<AuthOutcome, PortError>;
}
