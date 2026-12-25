//! What a refusal of a service says. Every service numbers its own refusals
//! (`ErrorCode::Service(code)`, the meaning is part of its contract): code 5 is "the device lacks
//! this" at the settings service, "the compositor is not connected" at the display service and
//! "the kernel lacks an isolation feature" at the launcher. [`service_text`] reads the code with
//! the table of the service that answered: settings (`app.settings.error.code.*`), display
//! (`display_service::code`), launcher (`launcher::ERROR_*`), updater (its own texts,
//! [`super::update_contract::ERROR_KEYS`]). A code without a text, or a service whose contract
//! has no codes (account, network, Bluetooth, sound, …: they answer with an outcome), says that
//! this service refused – never the text of another service. The outcomes of the Bluetooth
//! service have their texts in [`bt_done`].

use super::update_contract::{self, Check};
use super::{PortError, PortResult};
use ultar_bus::messages::bluetooth::BtOutcome;
use ultar_bus::messages::display_service as disp;
use ultar_bus::messages::launcher;
use ultar_bus::messages::settings::Get;
use ultar_bus::{Call, Text};

/// Highest code of the settings service with a text (`settings_ext::code::BAD_REQUEST`).
const SETTINGS_LAST: u32 = ultar_bus::messages::settings::code::BAD_REQUEST;
/// The text when the service's table has no text for the code.
pub const REFUSED: &str = "app.settings.error.refused";

/// The text of refusal `code` of `service`.
pub fn service_text(service: &str, code: u32) -> Text {
    if service == <Get as Call>::SERVICE && (1..=SETTINGS_LAST).contains(&code) {
        return Text::key(&format!("app.settings.error.code.{code}"));
    }
    let key = if service == <Check as Call>::SERVICE {
        Some(update_contract::error_key(code))
    } else if service == disp::SERVICE {
        display_key(code)
    } else if service == launcher::SERVICE {
        launcher_key(code)
    } else if service == ultar_bus::messages::ssh::SERVICE {
        super::ssh::error_key(code)
    } else {
        None
    };
    Text::key(key.unwrap_or(REFUSED))
}

/// The display service's codes.
pub fn display_key(code: u32) -> Option<&'static str> {
    use disp::code::*;
    Some(match code {
        UNKNOWN_DISPLAY => "app.settings.error.display.unknown_display",
        INVALID => "app.settings.error.display.invalid",
        SETTINGS_UNAVAILABLE => "app.settings.error.display.settings_unavailable",
        NOT_PENDING => "app.settings.error.display.not_pending",
        NO_COMPOSITOR => "app.settings.error.display.no_compositor",
        NO_PROFILE => "app.settings.error.display.no_profile",
        PROFILE_KIND => "app.settings.error.display.profile_kind",
        TOO_MANY_PROFILES => "app.settings.error.display.too_many_profiles",
        UNKNOWN_PROFILE => "app.settings.error.display.unknown_profile",
        STORAGE => "app.settings.error.display.storage",
        _ => return None,
    })
}

/// The launcher's codes.
pub fn launcher_key(code: u32) -> Option<&'static str> {
    use launcher::*;
    Some(match code {
        ERROR_UNKNOWN_APP => "app.settings.error.launcher.unknown_app",
        ERROR_NOT_DECLARED => "app.settings.error.launcher.not_declared",
        ERROR_NOT_GRANTABLE => "app.settings.error.launcher.not_grantable",
        ERROR_PACKAGE_REFUSED => "app.settings.error.launcher.package_refused",
        ERROR_PLATFORM => "app.settings.error.launcher.platform",
        ERROR_LIMIT => "app.settings.error.launcher.limit",
        ERROR_START_FAILED => "app.settings.error.launcher.start_failed",
        ERROR_SHUTTING_DOWN => "app.settings.error.launcher.shutting_down",
        ERROR_STORAGE => "app.settings.error.launcher.storage",
        ERROR_NOT_GRANTED => "app.settings.error.launcher.not_granted",
        ERROR_INVALID => "app.settings.error.launcher.invalid",
        ERROR_NO_OPEN => "app.settings.error.launcher.no_open",
        ERROR_BUSY => "app.settings.error.launcher.busy",
        ERROR_PROTECTED => "app.settings.error.launcher.protected",
        ERROR_DECLINED => "app.settings.error.launcher.declined",
        _ => return None,
    })
}

/// The answer of a change of the Bluetooth service: its outcome said with its own reason.
pub fn bt_done(outcome: BtOutcome) -> PortResult<()> {
    let refused = |key: &str| Err(PortError::Refused(Text::key(key)));
    match outcome {
        BtOutcome::Done => Ok(()),
        BtOutcome::NoDevice => Err(PortError::Unavailable),
        BtOutcome::SwitchOff => refused("app.settings.bt.error.switch_off"),
        BtOutcome::Unsupported => refused("app.settings.bt.error.unsupported"),
        BtOutcome::UnknownDevice => refused("app.settings.bt.error.unknown_device"),
        BtOutcome::Busy => refused("app.settings.bt.error.busy"),
        BtOutcome::Failed => Err(PortError::Failed),
    }
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
