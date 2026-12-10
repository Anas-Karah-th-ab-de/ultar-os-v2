//! `ultar-printd` – the print service (see the library documentation).
//!
//! ```text
//! ultar-printd --bus PATH --dir DIR [--log-socket PATH] [--token-file PATH] [--allow-loopback yes]
//! ```
//!
//! `--allow-loopback yes` lets a printer on this device be used – for tests only; the shipped
//! service file never has it.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_print::PrintService;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main(
        "ultar-printd",
        &["dir", "allow-loopback"],
        None,
        |args, _| {
            let dir = args.required_path("dir").map_err(|_| Msg::BadArguments)?;
            let loopback = args.option("allow-loopback") == Some("yes");
            Ok(PrintService::new(dir, loopback))
        },
    )
}
