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
//! new one (new code, new app ids). On the disk it lies encrypted under a key of the machine's TPM
//! ([`rest`]); programs that need it read the copy of this start in [`RUN_DIR`].

pub mod anchors;
pub mod app;
pub mod base32;
mod check;
pub mod code;
pub mod durable;
pub mod maker;
pub mod rest;
pub mod secret;
pub mod serial;

pub use anchors::{Anchor, AnchorCheck, AnchorSet};
pub use app::app_id;
pub use check::imei_valid;
pub use code::DeviceCode;
pub use rest::TpmKey;
pub use secret::Secret;
pub use serial::SerialNumber;

/// Folder of the identity files on the device.
pub const STATE_DIR: &str = "/data/ultar/ident";
/// File of the installation secret: this start's copy inside [`RUN_DIR`] (`0640`, the launcher's
/// group), and on a machine without a TPM the lasting one inside [`STATE_DIR`] (`0600`).
pub const SECRET_FILE: &str = "secret";
/// File of the stored anchor hashes, inside [`STATE_DIR`].
pub const ANCHORS_FILE: &str = "anchors";
/// The manufacturer's certificate of a KM device, inside [`STATE_DIR`] ([`maker`]).
pub const CERTIFICATE_FILE: &str = "device.km";
/// Folder of the KM roots in the image (`*.ed25519`); empty until KM makes devices.
pub const ROOTS_DIR: &str = "/etc/ultar/km-roots";
/// The serial number of a KM device whose certificate holds, inside [`RUN_DIR`].
pub const SERIAL_FILE: &str = "serial";
/// Folder of what the boot step publishes: the non-secret results, read by the device service
/// (`devices.identity`), and the secret's copy. Apps never see it.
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
