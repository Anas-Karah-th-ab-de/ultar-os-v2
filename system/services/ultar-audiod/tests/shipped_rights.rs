//! The rights the shipped bus policy gives the sound server's clients
//! (`rootfs/etc/ultar/bus-policy.toml`, OFFEN-PLAN 8.4): the call service rings through the
//! sound server (class `ring`), nobody else may ring, and the media service only plays.

use std::path::Path;
use ultar_audiod::sound::rights_of;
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
