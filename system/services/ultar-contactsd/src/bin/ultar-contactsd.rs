//! `ultar-contactsd` – the contacts service (see the library documentation).
//!
//! ```text
//! ultar-contactsd --bus PATH --dir DIR [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_contactsd::ContactsService;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-contactsd", &["dir"], None, |args, _| {
        let dir = args.required_path("dir").map_err(|_| Msg::BadArguments)?;
        Ok(ContactsService::new(dir))
    })
}
