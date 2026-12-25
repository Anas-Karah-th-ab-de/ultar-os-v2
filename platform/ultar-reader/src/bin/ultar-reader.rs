//! `ultar-reader` – the screen reader (see the library documentation).
//!
//! ```text
//! ultar-reader --bus PATH --compositor PATH --sound PATH [--voice PATH] [--voice-data DIR]
//!              [--log-socket PATH] [--token-file PATH] [--allow-root]
//! ```
//!
//! `--sound` is its stream socket at the sound server. `--voice` names a stand-in of the tests in
//! place of the image's speech output, which runs in its cell (`ultar_speech`).
#![forbid(unsafe_code)]

use std::process::ExitCode;
use ultar_i18n::Lang;
use ultar_reader::voice::{Espeak, Voice};
use ultar_reader::{Mouth, ReaderService};
use ultar_speech::Speaker;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    // started as the cell of the speech output, not as the service
    if let Some(code) = ultar_speech::cell::enter() {
        return code;
    }
    ultar_svckit::main(
        "ultar-reader",
        &["compositor", "sound", "voice", "voice-data"],
        // no kernel right: what it reads and speaks goes through sockets
        None,
        |args, _| {
            let bad = |_| Msg::BadArguments;
            let data = args.path("voice-data").map_err(bad)?;
            let voice = Espeak {
                speaker: match args.path("voice").map_err(bad)? {
                    Some(program) => Speaker::other(program, data),
                    None => Speaker::shipped(),
                },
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
