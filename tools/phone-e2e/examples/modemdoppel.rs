//! `modemdoppel --bus SOCKET` – the test double of the modem service as a process of its own, on the
//! shipped bus as `system.ril` (`tools/kern-test/desktop-e2e.sh`, the incoming call over the lock
//! screen, OFFEN-PLAN 7.4; `apps-funktion.sh`, part "dienste"). It does what its console says:
//!
//! ```text
//! klingeln <number>     a call comes in
//! ende                  the other side hangs up every call
//! ```
//!
//! and says every change of its calls: `MODEM: <index> <status>` (status as in `modem.state`),
//! `MODEM: frei` without a call, first `MODEM: BEREIT`.

use std::io::BufRead;
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::call::Cellular;
use ultar_bus::{Client, ClientOptions};
use ultar_call::fake_modem::{FakeModem, FakeModemControl};

fn calls(modem: &FakeModemControl) -> String {
    let calls: Vec<String> = modem
        .state()
        .calls
        .iter()
        .map(|c| format!("{} {:?}", c.index, c.status))
        .collect();
    if calls.is_empty() {
        "frei".into()
    } else {
        calls.join(", ")
    }
}

/// The commands of the console, on a thread of their own.
fn listen(modem: FakeModemControl) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            match line.trim().split_once(' ').unwrap_or((line.trim(), "")) {
                ("klingeln", number) => {
                    let _ = modem.ring(number);
                }
                ("ende", _) => {
                    for call in modem.state().calls {
                        modem.end(call.index);
                    }
                }
                _ => {}
            }
        }
    });
}

fn run(socket: &str) -> Result<(), String> {
    let options = ClientOptions {
        connect_retry_for: Duration::from_secs(240),
        ..ClientOptions::named("modemdoppel")
    };
    let client = Client::connect(Path::new(socket), options).map_err(|e| format!("bus {e}"))?;
    let modem = FakeModemControl::default();
    modem.set_cellular(Cellular::Ready, &[1]);
    let mut fake = FakeModem::new(client, modem.clone()).map_err(|e| format!("modem {e}"))?;
    println!("MODEM: BEREIT");
    listen(modem.clone());
    let mut last = calls(&modem);
    loop {
        fake.step(Duration::from_millis(10))
            .map_err(|e| format!("step {e}"))?;
        let now = calls(&modem);
        if now != last {
            println!("MODEM: {now}");
            last = now;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let socket = args
        .iter()
        .position(|a| a == "--bus")
        .and_then(|i| args.get(i + 1))
        .map_or("/run/ultar/bus/ril.sock", String::as_str);
    if let Err(what) = run(socket) {
        println!("MODEM: FEHLER {what}");
        std::process::exit(1);
    }
}
