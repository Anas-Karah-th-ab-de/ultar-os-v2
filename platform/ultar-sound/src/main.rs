//! `ultar-sound play [--rate N] [--channels N]` – see the library.

use std::path::Path;
use std::process::ExitCode;
use ultar_sound::{discard, open, parse, play, SOCKET_IN_CELL};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let format = match args.split_first() {
        Some((verb, rest)) if verb == "play" => parse(rest),
        _ => None,
    };
    let Some(format) = format else {
        eprintln!("ultar-sound: usage: ultar-sound play [--rate N] [--channels N]");
        return ExitCode::from(2);
    };
    let input = std::io::stdin().lock();
    // no sound server, or it refused: the app goes on, silent
    // ULTAR_SOUND_SOCKET: checks only (the device check without a cell); an app gains nothing by
    // it – it reaches no socket it could not reach anyway, and the sound server decides by the
    // kernel's word on who is connecting
    let socket = std::env::var_os("ULTAR_SOUND_SOCKET");
    let socket = socket
        .as_deref()
        .map_or(Path::new(SOCKET_IN_CELL), Path::new);
    let done = match open(socket, format) {
        Ok(stream) => play(input, stream, format),
        Err(why) => {
            // said once, where the app's errors go: a silent app is then explained
            eprintln!("ultar-sound: no sound for this app ({why}), playing silently");
            discard(input, format)
        }
    };
    match done {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(1),
    }
}
