//! The device identity the dial pad shows for `*#06#` (docs/archiv/DEVICE-IDENTITY.md §12): the device
//! code and the KM serial number. The app's cell does not see the files `ultar-ident publish`
//! writes, so the device service reads and checks them (`devices.identity`, allowed by the bus
//! policy for this app and Settings only; asked through [`crate::port::BusPort::device_ids`]).
//! What cannot be asked shows as "not available". The IMEI comes from the modem service
//! (`modem.imei`, same two apps) and shows first, as on other phones; without a modem the line
//! is left out.

use std::time::Duration;
use ultar_bus::messages::devices::DeviceIdentityReply;

/// The dial-pad code that shows the device identity, as on other phones.
pub const SHOW_IDS: &str = "*#06#";

/// Longest wait for the modem service's IMEI (without a modem the bus refuses at once).
pub const IMEI_TIMEOUT: Duration = Duration::from_secs(1);

/// What the identity dialog shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceIds {
    /// The device code (`UGK-…`), `None` when not available.
    pub code: Option<String>,
    /// The manufacturer serial number (KM devices only), `None` when not available.
    pub serial: Option<String>,
    /// The IMEI of the modem (checked by the modem service), `None` without a modem.
    pub imei: Option<String>,
}

impl From<DeviceIdentityReply> for DeviceIds {
    fn from(reply: DeviceIdentityReply) -> Self {
        DeviceIds {
            code: reply.code,
            serial: reply.serial,
            imei: None,
        }
    }
}
