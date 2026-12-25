//! The devices of `tools/verbund-chaos/chaos.sh` (OFFEN-PLAN 11.16): five devices in network
//! namespaces of their own with the real account server between two networks. The script cuts
//! cables, ends programs and disturbs the lines; these are the parts it drives.
//!
//! ```text
//! verbundchaos geraet DIR             what stands around `ultar-mesh` on a device: the bus with
//!                                     the image's policy, stand-ins for launcher, helper, system
//!                                     dialog, account service (the script starts ultar-mesh)
//! verbundchaos rechner DIR NAME URL   the device that hands out computing jobs: the mesh as a
//!                                     library, because the service has no call for it (nothing
//!                                     is lent in the image, OFFEN-PLAN 6.5c)
//! verbundchaos konto URL USER         a new account at the server; prints its token
//! verbundchaos eintragen DIR URL NAME registers the device (token in DIR/marke) and writes the
//!                                     device key's statement for its mesh key
//! verbundchaos bescheinigen DIR       the statement alone, with a device key no server knows
//! verbundchaos sag DIR COMMAND…       one command to a device (`sag.rs`)
//! verbundchaos arbeit I ROUNDS        the job: a SHA-256 chain, checked by the script by itself
//! ```

mod geraet;
mod konto;
mod rechner;
mod sag;

use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// What a step of the driver ends with.
pub type Outcome<T> = Result<T, String>;

/// `result` with the name of what was tried.
pub fn or<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> Outcome<T> {
    result.map_err(|e| format!("{what}: {e:?}"))
}

/// Looks until there is something, at most `wait`.
pub fn within<T>(wait: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + wait;
    loop {
        let found = look();
        if found.is_some() || Instant::now() >= end {
            return found;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Job `i`: `rounds` times SHA-256 over its start value; the first eight bytes in hex.
fn chain(i: &str, rounds: u64) -> String {
    let mut hash = Sha256::digest(format!("ultar-verbund/{i}"));
    for _ in 0..rounds {
        hash = Sha256::digest(hash);
    }
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn run(args: &[&str]) -> Outcome<()> {
    match args {
        ["geraet", dir] => geraet::run(Path::new(dir)),
        ["rechner", dir, name, url] => rechner::run(Path::new(dir), name, url),
        ["konto", url, user] => konto::register(url, user).map(|token| println!("{token}")),
        ["eintragen", dir, url, name] => konto::enter(Path::new(dir), url, name),
        ["bescheinigen", dir] => konto::vouch(Path::new(dir)),
        ["sag", dir, command @ ..] => sag::say(Path::new(dir), command),
        ["arbeit", i, rounds] => {
            println!("{}", chain(i, or(rounds.parse(), "rounds")?));
            Ok(())
        }
        _ => Err("geraet|rechner|konto|eintragen|bescheinigen|sag|arbeit".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("verbundchaos: {why}");
            ExitCode::FAILURE
        }
    }
}
