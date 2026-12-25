//! `ultar-stampd` – the way to the time stamp provider (see the library documentation).
//!
//! ```text
//! ultar-stampd --bus PATH [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_docsign::StampService;

fn main() -> ExitCode {
    ultar_svckit::main(
        "ultar-stampd",
        &[],
        None,
        |_, _| Ok(StampService::default()),
    )
}
