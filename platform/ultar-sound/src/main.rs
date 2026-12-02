//! `ultar-sound play [--rate N] [--channels N]`, `ultar-sound mic -- PROGRAM…` – see the
//! library.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use ultar_sound::mic::{feed_forever, make_fifo, FIFO_IN_CELL};
use ultar_sound::{discard, open, parse, play, Format, SOCKET_IN_CELL};

fn play_all(format: Format) -> ExitCode {
    let input = std::io::stdin().lock();
    // no sound server, or it refused: the app goes on, silent
    let done = match open(Path::new(SOCKET_IN_CELL), format) {
        Ok(stream) => play(input, stream, format),
        Err(_) => discard(input, format),
    };
    match done {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(1),
    }
}

/// Makes the microphone's FIFO, leaves the feeder behind and becomes `program`. Whatever
/// fails about the microphone, the program starts: it then has no capture device.
fn with_mic(program: &[String]) -> ExitCode {
    let Some((exec, args)) = program.split_first() else {
        return ExitCode::from(2);
    };
    let feeder = std::env::current_exe()
        .ok()
        .filter(|_| make_fifo(Path::new(FIFO_IN_CELL)).is_ok());
    if let Some(me) = feeder {
        let mut feed = Command::new(me);
        feed.arg("feed").arg(std::process::id().to_string());
        feed.stdin(Stdio::null()).stdout(Stdio::null());
        feed.stderr(Stdio::null());
        let _ = feed.spawn();
    }
    let failed = Command::new(exec).args(args).exec();
    eprintln!("ultar-sound: {exec}: {failed}");
    ExitCode::from(127)
}

/// `feed PARENT`: the feeder of the app with process id `PARENT`; it ends with that app.
fn feeder(args: &[String]) -> ExitCode {
    let term = Some(rustix::process::Signal::TERM);
    let _ = rustix::process::set_parent_process_death_signal(term);
    let parent = rustix::process::getppid().map(|p| p.as_raw_nonzero().get().to_string());
    if args.len() != 1 || parent.as_ref() != args.first() {
        // the app has gone already (or this was not started by `mic`)
        return ExitCode::from(2);
    }
    let fed = feed_forever(
        Path::new(FIFO_IN_CELL),
        Path::new(SOCKET_IN_CELL),
        Format::default(),
    );
    ExitCode::from(u8::from(fed.is_err()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((verb, rest)) if verb == "play" => {
            if let Some(format) = parse(rest) {
                return play_all(format);
            }
        }
        Some((verb, rest)) if verb == "feed" => return feeder(rest),
        Some((verb, rest)) if verb == "mic" && rest.first().is_some_and(|a| a == "--") => {
            return with_mic(&rest[1..]);
        }
        _ => {}
    }
    eprintln!("ultar-sound: usage: ultar-sound play [--rate N] [--channels N] | mic -- PROGRAM…");
    ExitCode::from(2)
}
