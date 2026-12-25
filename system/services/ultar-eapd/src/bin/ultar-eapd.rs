//! `ultar-eapd` – the sign-in service (see the library documentation).
//!
//! ```text
//! ultar-eapd --bus PATH [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_eapd::EapService;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-eapd", &[], None, |_, _| Ok(EapService::default()))
}
