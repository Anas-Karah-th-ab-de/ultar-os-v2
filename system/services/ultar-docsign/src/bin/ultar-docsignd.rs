//! `ultar-docsignd` – the document signing service (see the library documentation).
//!
//! ```text
//! ultar-docsignd --bus PATH --dir DIR [--provider FILE] [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_docsign::provider::Provider;
use ultar_docsign::{DocSignService, Keys};
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-docsignd", &["dir", "provider"], None, |args, _| {
        let dir = args.required_path("dir").map_err(|_| Msg::BadArguments)?;
        let file = args.path("provider").map_err(|_| Msg::BadArguments)?;
        let provider = file.as_deref().and_then(Provider::read);
        Ok(DocSignService::new(Keys::new(dir), provider.as_ref()))
    })
}
