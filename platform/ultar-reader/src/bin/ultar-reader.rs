//! `ultar-reader` – the screen reader (see the library documentation).
//!
//! ```text
//! ultar-reader --bus PATH --compositor PATH --sound PATH [--voice PATH] [--voice-data DIR]
//!              [--log-socket PATH] [--token-file PATH] [--allow-root]
//! ```
//!
//! `--sound` is its stream socket at the sound server, `--voice` the speech output program of
//! the package `espeak-ng`.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use ultar_i18n::Lang;
use ultar_reader::voice::{Espeak, Voice};
use ultar_reader::{Mouth, ReaderService};
use ultar_svckit::msg::Msg;

/// The speech output program of the package `espeak-ng`.
const VOICE: &str = "/pkg/espeak-ng/bin/espeak-ng";

fn main() -> ExitCode {
    ultar_svckit::main(
        "ultar-reader",
        &["compositor", "sound", "voice", "voice-data"],
        // no kernel right: what it reads and speaks goes through sockets
        None,
        |args, _| {
            let bad = |_| Msg::BadArguments;
            let voice = Espeak {
                bin: args
                    .path("voice")
                    .map_err(bad)?
                    .unwrap_or_else(|| PathBuf::from(VOICE)),
                data: args.path("voice-data").map_err(bad)?,
                sound: args.required_path("sound").map_err(bad)?,
            };
            let there = voice.clone();
            let mouth = Mouth::new(Box::new(voice), Lang::from_env()).map_err(|_| Msg::State)?;
            Ok(ReaderService::new(
                args.required_path("compositor").map_err(bad)?,
                mouth,
                Box::new(move || there.there()),
            ))
        },
    )
}
