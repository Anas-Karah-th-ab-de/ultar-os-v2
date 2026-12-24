//! 32 bytes that only this machine's TPM holds (`ultar_loader::idkey`, OFFEN-PLAN 7.17): asked for once, while the
//! firmware still runs, and given out in `/proc/ultar/ident_key` to root alone (`0400`, perm.rs). `ultar-ident`
//! encrypts the installation secret on `/data` under them (docs/DEVICE-IDENTITY.md §12 "At rest"). They never reach
//! the log; a machine without a TPM, or one whose TPM refuses, has an empty file and starts as before.

use super::floor::firmware_tpm;
use super::SystemTable;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU8, Ordering};
use spin::Mutex;
use ultar_loader::idkey::{obtain, Fail, LEN};

/// The file (served by procfs.rs, mode from perm.rs).
pub const PFAD: &str = "/proc/ultar/ident_key";

static KEY: Mutex<Option<[u8; LEN]>> = Mutex::new(None);
/// What the TPM said: 0 none there, 1 key, 2 foreign index, 3 refused.
static STATE: AtomicU8 = AtomicU8::new(0);

/// Asks the TPM. Not from an installation medium: nothing is defined in a TPM before Ultar lives on the machine.
///
/// # Safety
/// Firmware phase; `st` as the firmware passed it.
// SAFETY: (contract) see `# Safety`; the protocol pointer is checked for null in `firmware_tpm`.
pub(super) unsafe fn firmware_phase(st: *mut SystemTable) {
    let Some(mut tpm) = firmware_tpm(st) else { return };
    let state = match obtain(&mut tpm) {
        Ok(key) => {
            *KEY.lock() = Some(key);
            1
        }
        Err(Fail::Foreign) => 2,
        Err(Fail::Rc(_)) => 3,
    };
    STATE.store(state, Ordering::Relaxed);
}

/// One line for the kernel log: whether there is one, never the key itself.
pub fn melden() {
    match STATE.load(Ordering::Relaxed) {
        1 => crate::kprintln!("[tpm] device key for the installation secret"),
        2 => crate::kprintln!("[tpm] NV index of the device key holds something else - installation secret not bound"),
        3 => crate::kprintln!("[tpm] no device key (refused) - installation secret not bound"),
        _ => {}
    }
}

/// Contents of the file: 64 hexadecimal digits, or nothing.
pub fn text() -> String {
    match *KEY.lock() {
        Some(key) => key.iter().map(|b| format!("{b:02x}")).chain([String::from("\n")]).collect(),
        None => String::new(),
    }
}
