//! Developer test on a machine: join a Wi-Fi network through `netd` (`net.join`) and watch
//! `net.wifi` until it has an address - the path the settings app takes.
//!
//! `wlan-beitreten <bus socket> <ssid> [password]` (the socket of an identity allowed to call
//! `net.join`, e.g. `/run/ultar/bus/desktop.sock` for the shell). The password is read from the
//! environment variable `WLAN_KENNWORT` when it is not given, so it does not show in `ps`.
//! Exit status 0 when connected with an address within a minute.

use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{Join, JoinOutcome, WifiLink, WifiPhase};
use ultar_bus::{Client, ClientOptions};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: wlan-beitreten <bus socket> <ssid> [password]");
        std::process::exit(2);
    }
    let secret = args
        .get(3)
        .cloned()
        .or_else(|| std::env::var("WLAN_KENNWORT").ok())
        .map(Secret::new);
    let client = match Client::connect(Path::new(&args[1]), ClientOptions::named("wlan-beitreten"))
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("bus: {e}");
            std::process::exit(1);
        }
    };
    let link = client.subscribe::<WifiLink>().ok();
    // WLAN_MERKEN=1: the network is saved (the service then reconnects by itself)
    let remember = std::env::var("WLAN_MERKEN").is_ok_and(|v| v == "1");
    let join = Join {
        ssid: args[2].clone(),
        secret,
        remember,
    };
    let outcome = match client.call(&join, Duration::from_secs(60)) {
        Ok(r) => r.outcome,
        Err(e) => {
            eprintln!("net.join: {e}");
            std::process::exit(1);
        }
    };
    println!("join: {outcome:?}");
    if outcome != JoinOutcome::Connected {
        std::process::exit(1);
    }
    let Some(link) = link else {
        std::process::exit(1)
    };
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        while let Ok(Some(l)) = link.try_recv() {
            println!(
                "wifi: {:?} {:?} signal {:?} address {:?} router {:?}",
                l.phase, l.ssid, l.signal_percent, l.address, l.router
            );
            if l.phase == WifiPhase::Connected && l.address.is_some() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    std::process::exit(1);
}
