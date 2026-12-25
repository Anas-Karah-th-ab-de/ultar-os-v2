//! Test of the station (OFFEN-PLAN 4.3d) on Linux, past the network service: joins a network, stays
//! in it for a while and says whenever something about the connection changes – above all to which
//! access point it moved. Used by `tools/geraet-netz/wechsel-hwsim.py`; as root, on a computer
//! where no network service has the card.
//!
//! `wlan-wechsel <seconds> <name> <password> [stays]` – `stays`: the switch for moving on is off.
//!
//! Lines `WECHSEL: <s> <phase> <access point> <MHz> <signal %> <address>`.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use ultar_hal_netlink::nl80211::Nl80211;
use ultar_netd::wifi::driver::LinuxIp;
use ultar_netd::wifi::saved::Saved;
use ultar_netd::wifi::{worker, Card, Cards, Command, WifiCore};
use zeroize::Zeroizing;

/// One line about a card.
fn line(at: Duration, c: &Card) -> String {
    let place = |a: &ultar_netd::wifi::Joined| {
        let mac: Vec<String> = a.bssid.iter().map(|b| format!("{b:02x}")).collect();
        format!("{} {}", mac.join(":"), a.freq_mhz)
    };
    let (air, l) = (c.air.as_ref().map(place), &c.link);
    let or = |s: Option<String>| s.unwrap_or_else(|| "-".into());
    format!(
        "WECHSEL: {:.1} {:?} {} {} {}",
        at.as_secs_f32(),
        l.phase,
        air.unwrap_or_else(|| "- -".into()),
        or(l.signal_percent.map(|s| s.to_string())),
        or(l.address.clone())
    )
}

fn run(seconds: u64, name: &str, password: &str, moves: bool) -> Result<(), String> {
    let radio = Nl80211::open().map_err(|e| format!("nl80211: {e:?}"))?;
    let dir = std::env::temp_dir().join(format!("wlan-wechsel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let random = Box::new(|b: &mut [u8]| getrandom::getrandom(b).is_ok());
    let ip = Box::new(LinuxIp::default());
    let core = WifiCore::new(
        Some(Box::new(radio)),
        ip,
        Saved::load(dir.join("wifi")),
        random,
    );
    let start = Instant::now();
    let changed = Box::new(move |cards: Vec<Card>, _| {
        cards
            .iter()
            .for_each(|c| println!("{}", line(start.elapsed(), c)));
    });
    let wifi = worker::start(Cards::new(core, None), changed).map_err(|e| e.to_string())?;
    wifi.send(Command::Roaming(moves));
    let (tx, rx) = channel();
    wifi.send(Command::Join {
        ssid: name.as_bytes().to_vec(),
        secret: Some(Zeroizing::new(password.to_owned())),
        remember: true,
        reply: Box::new(move |o| {
            let _ = tx.send(o);
        }),
    });
    let outcome = rx.recv_timeout(Duration::from_secs(60));
    println!("WECHSEL: join {outcome:?}");
    std::thread::sleep(Duration::from_secs(seconds).saturating_sub(start.elapsed()));
    drop(wifi);
    std::thread::sleep(Duration::from_millis(500));
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(Ok(seconds)), Some(name), Some(password)) =
        (args.first().map(|s| s.parse()), args.get(1), args.get(2))
    else {
        eprintln!("usage: wlan-wechsel <seconds> <name> <password> [stays]");
        std::process::exit(2);
    };
    if let Err(e) = run(seconds, name, password, args.get(3).is_none()) {
        println!("WECHSEL: FEHLER {e}");
        std::process::exit(1);
    }
}
