//! `ultar-modeld` – the model packs of the helper on the system bus (see the library
//! documentation).
//!
//! ```text
//! ultar-modeld --bus PATH --media DIR --trusted DIR --models DIR [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_modeld::service::{ModelD, Paths};
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    // No kernel right: one bus connection, the drives to read, the model folder to write.
    ultar_svckit::main(
        "ultar-modeld",
        &["media", "trusted", "models"],
        None,
        |args, _| {
            let path = |name| args.required_path(name).map_err(|_| Msg::BadArguments);
            Ok(ModelD::new(Paths {
                media: path("media")?,
                trusted: path("trusted")?,
                models: path("models")?,
            }))
        },
    )
}
