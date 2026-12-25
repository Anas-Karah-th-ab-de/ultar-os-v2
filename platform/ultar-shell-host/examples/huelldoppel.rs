//! Test helper, not shipped: a stand-in for the shell where none runs
//! (`tools/kern-test/apps-funktion.sh`). It has the shell's user, rights and place on the bus –
//! the shipped service file of the desktop shell with this program in it – and hands out the sign
//! of the person's own wish for a window (`shell.sign`) through the code both shells use. It
//! shows nothing. The test's driver starts apps with it, as the remote control of the developer
//! access does: the window it opens comes to the front.
//!
//! ```text
//! huelldoppel --compositor SOCKET --bus SOCKET    (every other argument of the shell is passed over)
//! ```

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;
use ultar_bus::{Client, ClientOptions};
use ultar_shell_host::sign::Signs;
use ultar_shell_host::Host;
use ultar_ui::ui::Ui;

/// How long one look at the compositor takes at most: the bus is looked at after it.
const TURN: Duration = Duration::from_millis(20);
/// How long the bus may take to come up.
const BUS_WAIT: Duration = Duration::from_secs(60);

fn serve(compositor: &str, bus: &str) -> Result<(), String> {
    let mut host: Host<Ui> = Host::connect(Path::new(compositor), "org.ultar.desktop")
        .map_err(|e| format!("compositor: {e}"))?;
    let options = ClientOptions {
        connect_retry_for: BUS_WAIT,
        ..ClientOptions::named("huelldoppel")
    };
    let client = Client::connect(Path::new(bus), options).map_err(|e| format!("bus: {e}"))?;
    let mut signs = Signs::offer(&client);
    println!("huelldoppel: hands out the sign");
    loop {
        host.dispatch(Some(TURN))
            .map_err(|e| format!("compositor: {e}"))?;
        // (the shell's other calls: nobody answers, the caller hears so at once)
        drop(signs.serve(&mut host));
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        let index = words.iter().position(|word| word == name)?;
        words.get(index + 1)
    };
    let served = match (value("--compositor"), value("--bus")) {
        (Some(compositor), Some(bus)) => serve(compositor, bus),
        _ => Err("usage: huelldoppel --compositor SOCKET --bus SOCKET".to_owned()),
    };
    if let Err(what) = served {
        eprintln!("huelldoppel: {what}");
    }
    ExitCode::FAILURE
}
