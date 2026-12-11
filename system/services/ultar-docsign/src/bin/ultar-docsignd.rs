//! `ultar-docsignd` – the document signing service (see the library documentation).
//!
//! ```text
//! ultar-docsignd --bus PATH --dir DIR [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_docsign::{DocSignService, Keys};
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-docsignd", &["dir"], None, |args, _| {
        let dir = args.required_path("dir").map_err(|_| Msg::BadArguments)?;
        Ok(DocSignService::new(Keys::new(dir)))
    })
}
