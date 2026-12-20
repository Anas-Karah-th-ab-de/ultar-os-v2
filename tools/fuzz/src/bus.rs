//! Target `bus`: what a client sends the system bus (OFFEN-PLAN 7.30 (b)). Every app is a client
//! of `ultar-busd`; its frames are hostile. Code under test: the broker's reader framing and
//! envelope decoder (`ultar-bus` `wire`) and its routing step (`broker::route`: register,
//! subscribe, publish with retained values, requests and answers, the policy, held requests that
//! wake a service), run by `ultar_bus::fuzzing::route` (feature `fuzzing`, only built here).
//!
//! `route` checks, besides "no panic", what leaves the broker after each frame: readable frames,
//! requests only with the caller's real identity and only as the policy allows, events without an
//! origin and only to permitted subscribers. The script format is described there.

use ultar_bus::fuzzing::{route, script, RECONNECT};
use ultar_bus::wire::{Envelope, Kind, FLAG_ACK, FLAG_RETAIN};

/// Connections of the bench (`ultar_bus::fuzzing::IDENTITIES`).
const SETTINGS: u8 = 0;
const INIT: u8 = 1;
const NOTES: u8 = 2;
const EVIL: u8 = 3;

fn env(kind: Kind, id: u64, target: &str) -> Envelope {
    Envelope::new(kind, id).with_target(target)
}

fn call(id: u64, service: &str, method: &str) -> Envelope {
    let mut e = env(Kind::Request, id, service).with_payload(1, vec![1, 2, 3]);
    e.method = method.into();
    e
}

fn event(id: u64, topic: &str, flags: u8) -> Envelope {
    let mut e = env(Kind::Event, id, topic).with_payload(1, vec![7]);
    e.flags = flags;
    e
}

/// A service registers, an app subscribes and calls it, the service answers and publishes; an
/// app tries to forge its origin and to call what it may not; a client reconnects.
fn conversation() -> Vec<u8> {
    let mut forged = call(9, "settings", "get");
    forged.origin = "system.settings".into();
    let mut answer = Envelope::new(Kind::Response, 1);
    answer.payload = vec![42];
    script(&[
        (SETTINGS, env(Kind::Register, 1, "settings")),
        (NOTES, env(Kind::Subscribe, 2, "settings.public.*")),
        (
            SETTINGS,
            event(3, "settings.public.theme", FLAG_RETAIN | FLAG_ACK),
        ),
        (NOTES, call(4, "settings", "get")),
        (SETTINGS, answer),
        (EVIL, forged),
        (EVIL, call(10, "settings", "erase")),
        (EVIL, env(Kind::Subscribe, 11, "settings.*")),
        (
            EVIL | RECONNECT,
            env(Kind::Subscribe, 12, "settings.public.*"),
        ),
        (SETTINGS, event(13, "settings.public.theme", FLAG_RETAIN)),
    ])
}

/// A call to a service nobody offers is held; the service manager is asked to start it.
fn wake() -> Vec<u8> {
    script(&[
        (INIT, env(Kind::Register, 1, "init")),
        (NOTES, call(2, "settings", "open")),
        (SETTINGS, env(Kind::Register, 3, "settings")),
        (SETTINGS, call(4, "init", "status")),
    ])
}

/// See the module documentation.
pub fn seeds() -> Vec<Vec<u8>> {
    vec![conversation(), wake()]
}

/// See the module documentation.
pub fn run(data: &[u8]) {
    let _ = route(data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_reach_services_subscribers_and_callers() {
        let reached = route(&conversation());
        // `get` reached the service twice: from `app.notes`, and from `app.evil` with its own
        // identity instead of the forged one (`route` checks the origin); `erase` did not. The
        // retained theme reached `app.notes` live and `app.evil` on its permitted subscription
        assert_eq!(reached.requests, 2, "{reached:?}");
        assert!(reached.events >= 2, "{reached:?}");
        assert!(reached.answers >= 4, "{reached:?}");
        // the held call made the broker ask the service manager
        assert!(route(&wake()).requests >= 1, "{:?}", route(&wake()));
    }

    #[test]
    fn garbage_ends_the_connection_without_a_panic() {
        route(&[0, 5, 0, 0xff, 0xff, 0xff, 0xff, 0xff]);
        route(&[NOTES, 0, 0]);
    }
}
