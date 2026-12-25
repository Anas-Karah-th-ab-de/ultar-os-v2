//! The cell of a test program (OFFEN-PLAN 11.21). The judge keeps files, the network and other
//! programs out of a project's logic by its words (`rules.rs`); what runs at `code_test` is held
//! by the kernel as well: the program `ultar-codewerk-zelle` gives up every right of the
//! workshop, may from then on only compute and write to the outputs it was given
//! ([`ultar_sys::sysfilter::NUR_RECHNEN`]), and only then becomes the test program. So a test that got
//! past the judge still reads no document of the person, though the workshop itself may.

use ultar_sys::{Errno, Resource};

/// Most memory of a test program.
const MEMORY: u64 = 1 << 30;

/// Gives up what a test program does not need. An error: a step failed the kernel must have
/// taken, nothing may be started.
pub fn confine() -> Result<(), Errno> {
    let _ = ultar_sys::set_umask(0o077);
    ultar_sys::set_no_new_privileges()?;
    // the Ultar kernel: no right, no internet socket (Linux knows neither: only tests run there)
    if ultar_sys::ultar_rights().is_ok() {
        ultar_sys::ultar_drop_rights(u64::MAX)?;
        ultar_sys::ultar_net_off()?;
    }
    let _ = ultar_sys::set_limit(Resource::Core, 0, 0);
    let _ = ultar_sys::set_limit(Resource::AddressSpace, MEMORY, MEMORY);
    ultar_sys::seccomp::allow_only(&ultar_sys::sysfilter::NUR_RECHNEN)
}
