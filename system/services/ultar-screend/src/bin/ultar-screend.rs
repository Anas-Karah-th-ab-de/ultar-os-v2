//! `ultar-screend` - the screen service (see the library documentation).
//!
//! ```text
//! ultar-screend --bus PATH [--compositor PATH] [--log-socket PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_screend::screen::socket;
use ultar_screend::ScreendService;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-screend", &["compositor"], None, |args, _| {
        let compositor = args.path("compositor").map_err(|_| Msg::BadArguments)?;
        Ok(ScreendService::new(socket(compositor)))
    })
}
