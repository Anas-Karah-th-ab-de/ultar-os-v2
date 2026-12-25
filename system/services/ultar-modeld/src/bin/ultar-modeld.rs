//! `ultar-modeld` – the model packs of the helper on the system bus (see the library
//! documentation).
//!
//! ```text
//! ultar-modeld --bus PATH --media DIR --trusted DIR --models DIR [--selection FILE]
//!              [--server URL] [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_modeld::service::{ModelD, Paths};
use ultar_modelpack::net::Server;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    // No kernel right: one bus connection, the drives to read, the model folder to write.
    ultar_svckit::main(
        "ultar-modeld",
        &["media", "trusted", "models", "selection", "server"],
        None,
        |args, _| {
            let path = |name| args.required_path(name).map_err(|_| Msg::BadArguments);
            Ok(ModelD::new(Paths {
                media: path("media")?,
                trusted: path("trusted")?,
                models: path("models")?,
                // the installer's choice, owned by root (the first start writes it)
                selection: args.path("selection").map_err(|_| Msg::BadArguments)?,
                selection_owner: 0,
                server: match args.option("server") {
                    Some(url) => Some(
                        Server::new(url)
                            .map(|_| url.to_owned())
                            .ok_or(Msg::BadArguments)?,
                    ),
                    None => None,
                },
            }))
        },
    )
}
