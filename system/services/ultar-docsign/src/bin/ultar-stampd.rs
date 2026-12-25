//! `ultar-stampd` – the way to the time stamp provider (see the library documentation).
//!
//! ```text
//! ultar-stampd --bus PATH [--provider FILE] [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_docsign::provider::Provider;
use ultar_docsign::StampService;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-stampd", &["provider"], None, |args, _| {
        let file = args.path("provider").map_err(|_| Msg::BadArguments)?;
        Ok(StampService::new(file.as_deref().and_then(Provider::read)))
    })
}
