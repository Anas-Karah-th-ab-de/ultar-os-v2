//! The clock from the network (`datetime.automatic`): once the internet is reached, a time
//! server is asked (SNTP, RFC 4330) and the system clock is set when it is off by more than
//! a second – a machine whose clock chip lost the time otherwise refuses every certificate.
//! Asked again every six hours. Needs the right `set_time`.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The time servers, asked in this order until one answers.
pub const SERVERS: [&str; 2] = ["pool.ntp.org", "time.cloudflare.com"];
/// How long the clock is trusted after it was set from the network.
pub const EVERY: Duration = Duration::from_secs(6 * 3600);
/// A clock closer to the server's than this is left alone (seconds).
const TOLERANCE: i64 = 1;
/// Seconds between 1900 (the protocol's start) and 1970.
const TO_UNIX: u64 = 2_208_988_800;

/// Setting: the clock follows the network.
pub const KEY: &str = "datetime.automatic";

static AUTOMATIC: AtomicBool = AtomicBool::new(true);
/// The settings service said what the setting is.
static KNOWN: AtomicBool = AtomicBool::new(false);

/// A setting changed (`settings.changed`).
pub fn on_setting(key: &str, value: &ultar_bus::messages::settings::SettingValue) {
    if let (KEY, ultar_bus::messages::settings::SettingValue::Flag(on)) = (key, value) {
        set_automatic(*on);
        KNOWN.store(true, Ordering::Relaxed);
    }
}

/// Asks the settings service for the setting, until it answered once.
pub fn read_setting<S: ultar_svckit::Service>(bus: &ultar_svckit::Bus<'_, S>) {
    // asked at most every half minute: a settings service that is not there must not keep a
    // helper thread of this service busy
    static NEXT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let Ok(mut next) = NEXT.lock() else { return };
    if KNOWN.load(Ordering::Relaxed) || next.is_some_and(|at| Instant::now() < at) {
        return;
    }
    *next = Some(Instant::now() + Duration::from_secs(30));
    drop(next);
    let _ = bus.later(|client| {
        let get = ultar_bus::messages::settings::Get {
            key: KEY.to_owned(),
        };
        if let Ok(reply) = client.call(&get, Duration::from_secs(2)) {
            if let Some(value) = reply.value {
                on_setting(KEY, &value);
            }
        }
        Box::new(|_: &mut S, _: &ultar_svckit::Bus<'_, S>| {})
    });
}

/// The setting `datetime.automatic` (until the settings service said so: on, its default).
pub fn set_automatic(on: bool) {
    AUTOMATIC.store(on, Ordering::Relaxed);
}

/// Whether the clock follows the network.
pub fn automatic() -> bool {
    AUTOMATIC.load(Ordering::Relaxed)
}

/// The question: version 4, client mode, `nonce` as the transmit time stamp (the server
/// sends it back, so an answer to another question is not taken).
pub fn request(nonce: u64) -> [u8; 48] {
    let mut p = [0u8; 48];
    p[0] = 0x23;
    p[40..48].copy_from_slice(&nonce.to_be_bytes());
    p
}

/// Seconds since 1970 of a server's answer to the question with `nonce` (`None`: not an
/// answer to it, or a server that does not know the time).
pub fn answer(reply: &[u8], nonce: u64) -> Option<u64> {
    if reply.len() < 48 || reply[0] & 7 != 4 || !(1..16).contains(&reply[1]) {
        return None;
    }
    if reply[24..32] != nonce.to_be_bytes() {
        return None;
    }
    let seconds = u64::from(u32::from_be_bytes([
        reply[40], reply[41], reply[42], reply[43],
    ]));
    // the 32-bit count wraps in 2036: small values belong to the next round
    let seconds = if seconds < 0x8000_0000 {
        seconds + (1 << 32)
    } else {
        seconds
    };
    seconds.checked_sub(TO_UNIX)
}

/// Asks `server` (UDP 123, 2 s); seconds since 1970 at the moment the answer came.
pub fn ask(server: Ipv4Addr) -> Option<u64> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    socket.connect((server, 123)).ok()?;
    let mut nonce = [0u8; 8];
    getrandom::getrandom(&mut nonce).ok()?;
    let nonce = u64::from_be_bytes(nonce);
    let sent = Instant::now();
    socket.send(&request(nonce)).ok()?;
    let mut buf = [0u8; 128];
    while let Ok(n) = socket.recv(&mut buf) {
        if let Some(seconds) = answer(&buf[..n], nonce) {
            // half the way there and back has passed since the server wrote its time
            return Some(seconds + sent.elapsed().as_secs() / 2);
        }
    }
    None
}

/// What to do with the server's time `theirs` when the own clock says `ours` (seconds since
/// 1970): `Some(theirs)` to set it, `None` when it is close enough.
pub fn correction(ours: u64, theirs: u64) -> Option<u64> {
    let off = i64::try_from(theirs).ok()? - i64::try_from(ours).ok()?;
    (off.abs() > TOLERANCE).then_some(theirs)
}

/// Sets the system clock (`None`: not allowed or not possible).
fn set(seconds: u64) -> Option<()> {
    let time = rustix::time::Timespec {
        tv_sec: i64::try_from(seconds).ok()?,
        tv_nsec: 0,
    };
    rustix::time::clock_settime(rustix::time::ClockId::Realtime, time).ok()
}

/// One round: the first server that answers decides. `resolve` turns a name into an address
/// through the name servers in use. Returns a line for the log, `None` when nobody answered.
pub fn sync(resolve: &dyn Fn(&str) -> Option<Ipv4Addr>) -> Option<String> {
    let theirs = SERVERS
        .iter()
        .find_map(|name| resolve(name).and_then(ask))?;
    let ours = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Some(match correction(ours, theirs) {
        None => format!(
            "clock agrees with the network (off by {} s)",
            theirs.abs_diff(ours)
        ),
        Some(to) => match set(to) {
            Some(()) => format!(
                "clock set from the network (was off by {} s)",
                theirs.abs_diff(ours)
            ),
            None => format!(
                "clock is off by {} s and could not be set",
                theirs.abs_diff(ours)
            ),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(nonce: u64, mode: u8, stratum: u8, seconds: u32) -> [u8; 48] {
        let mut p = [0u8; 48];
        (p[0], p[1]) = (0x20 | mode, stratum);
        p[24..32].copy_from_slice(&nonce.to_be_bytes());
        p[40..44].copy_from_slice(&seconds.to_be_bytes());
        p
    }

    #[test]
    fn only_a_servers_answer_to_this_question_gives_the_time() {
        let q = request(0x1122_3344_5566_7788);
        assert_eq!(
            (q[0], &q[40..48]),
            (0x23, &0x1122_3344_5566_7788u64.to_be_bytes()[..])
        );
        // 3 December 2026 12:00 UTC = 1796299200 since 1970
        let wire = (1_796_299_200u64 + TO_UNIX) as u32;
        assert_eq!(answer(&reply(7, 4, 2, wire), 7), Some(1_796_299_200));
        assert_eq!(
            answer(&reply(8, 4, 2, wire), 7),
            None,
            "another question's answer"
        );
        assert_eq!(answer(&reply(7, 3, 2, wire), 7), None, "not from a server");
        assert_eq!(
            answer(&reply(7, 4, 0, wire), 7),
            None,
            "the server has no time"
        );
        assert_eq!(answer(&reply(7, 4, 2, wire)[..40], 7), None);
        // after the wrap of 2036
        assert_eq!(
            answer(&reply(7, 4, 1, 1000), 7),
            Some((1 << 32) + 1000 - TO_UNIX)
        );
    }

    #[test]
    fn a_clock_within_a_second_is_left_alone() {
        assert_eq!(correction(1000, 1001), None);
        assert_eq!(correction(1000, 999), None);
        assert_eq!(correction(1000, 1002), Some(1002));
        assert_eq!(correction(946_684_800, 1_796_299_200), Some(1_796_299_200));
        assert_eq!(correction(1_796_299_200, 946_684_800), Some(946_684_800));
    }
}
