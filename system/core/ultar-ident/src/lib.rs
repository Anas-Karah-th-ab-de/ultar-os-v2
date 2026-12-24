//! Device identification of Ultar OS (`docs/archiv/DEVICE-IDENTITY.md` §12).
//!
//! * [`DeviceCode`] – the readable code of this installation (`UGK-7K3Q-M9XA-2FPD-H`), shown in
//!   Settings → About and with `*#06#`; like an IMEI it names the device, it does not prove it.
//!   Proof stays with the Ed25519 device key of `ultar-cloud` (§3–§5).
//! * [`app_id`] – one id per app, so apps never see the device code or hardware data.
//! * [`anchors`] – keyed hashes of hardware properties (raw values from the kernel via
//!   `ultar-hal-system`) to notice that the identity was copied
//!   onto other hardware.
//! * [`serial`] – the manufacturer serial number of KM Code Craft devices.
//!
//! Everything is derived from one random [`Secret`] per installation; wiping `/data` creates a
//! new one (new code, new app ids).

pub mod anchors;
pub mod app;
pub mod base32;
mod check;
pub mod code;
pub mod secret;
pub mod serial;

pub use anchors::{Anchor, AnchorCheck, AnchorSet};
pub use app::app_id;
pub use check::imei_valid;
pub use code::DeviceCode;
pub use secret::Secret;
pub use serial::SerialNumber;

/// Folder of the identity files on the device.
pub const STATE_DIR: &str = "/data/ultar/ident";
/// File of the installation secret, inside [`STATE_DIR`].
pub const SECRET_FILE: &str = "secret";
/// File of the stored anchor hashes, inside [`STATE_DIR`].
pub const ANCHORS_FILE: &str = "anchors";
/// Manufacturer serial number written at the factory (KM devices only).
pub const SERIAL_FILE: &str = "/etc/ultar/serial";
/// Folder of the published, non-secret results; read by the device service (`devices.identity`),
/// apps never read it directly.
pub const RUN_DIR: &str = "/run/ultar/ident";
/// Published device code, inside [`RUN_DIR`].
pub const CODE_FILE: &str = "code";
/// Published result of the anchor check (`same`, `new`, `part-changed <kinds>`, `foreign <kinds>`).
pub const ANCHOR_STATE_FILE: &str = "anchors";

impl AnchorCheck {
    /// One-line form for [`ANCHOR_STATE_FILE`].
    pub fn line(&self) -> String {
        match self {
            AnchorCheck::New => "new".into(),
            AnchorCheck::Same => "same".into(),
            AnchorCheck::PartChanged(k) => format!("part-changed {}", k.join(",")),
            AnchorCheck::Foreign(k) => format!("foreign {}", k.join(",")),
        }
    }
}
