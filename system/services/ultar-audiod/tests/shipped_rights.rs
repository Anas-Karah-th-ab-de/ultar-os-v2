//! The rights the shipped bus policy gives the sound server's clients
//! (`rootfs/etc/ultar/bus-policy.toml`, OFFEN-PLAN 8.4): the call service rings through the
//! sound server (class `ring`), nobody else may ring, and the media service only plays.

use std::path::Path;
use ultar_audiod::sound::{listeners, rights_of};
use ultar_bus::Policy;

fn shipped() -> Policy {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/bus-policy.toml");
    Policy::from_toml_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_call_service_rings_through_the_sound_server_and_nobody_else_does() {
    let policy = shipped();
    let calld = rights_of(&policy, "system.calld");
    assert!(calld.ring, "the ringtone of an incoming call (class ring)");
    assert!(calld.call && calld.capture);
    for other in [
        "system.mediad",
        "system.voiced",
        "app.browser",
        "app.phone",
        "system.mesh",
        "app.nobody",
    ] {
        assert!(!rights_of(&policy, other).ring, "{other} may ring");
    }
    let mediad = rights_of(&policy, "system.mediad");
    assert!(mediad.play && !mediad.call && !mediad.capture);
}

/// The media player played every file without sound: it went to the browser's socket, which lets
/// in only the browser's user id (found 24.12.2026). Its own socket is in the shipped service
/// file, and it plays there and records nothing.
#[test]
fn every_app_that_plays_has_a_socket_of_its_own() {
    let service = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../rootfs/etc/ultar/services/audiod.toml");
    let service = std::fs::read_to_string(service).unwrap();
    let (_, rest) = service.split_once("\"--streams\", \"").unwrap();
    let (list, _) = rest.split_once('"').unwrap();
    let sockets = listeners(Path::new("/run/ultar/audio"), list, &shipped()).unwrap();
    for (app, socket) in [
        ("browser", "/run/ultar/audio/app.browser.sock"),
        ("media", "/run/ultar/audio/app.media.sock"),
    ] {
        let own = sockets.iter().find(|s| s.app.as_deref() == Some(app));
        let own = own.unwrap_or_else(|| panic!("{app} has no socket"));
        assert_eq!(own.path, Path::new(socket));
        let r = &own.rights;
        assert!(r.play && !r.ring && !r.call && !r.capture, "{app}");
        assert!(own.mic.is_none(), "{app} asks for no microphone");
    }
}
