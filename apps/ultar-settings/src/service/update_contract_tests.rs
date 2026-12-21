//! Tests of the update contract as the Settings app uses it (`ultar_bus::messages::update`).

use super::update_contract::*;
use crate::service::bus::BusUpdate;
use crate::service::{PortError, UpdatePort};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy, Text};

/// The updater's error codes are the positions in the shared list (one list since 1.4; the
/// updater's `UpdateError::KEYS` is `ERROR_KEYS`, its test checks every `key()` is in it).
#[test]
fn the_error_keys_are_the_shared_list() {
    let source = include_str!("../../../../system/core/ultar-update/src/error.rs");
    assert!(source.contains("KEYS: [&'static str; 42] = ultar_bus::messages::update::ERROR_KEYS"));
    assert_eq!(error_key(23), "update.error.busy");
    assert_eq!(error_key(u32::MAX), "update.error.io");
}

#[test]
fn every_updater_error_has_its_text_in_every_language() {
    for lang in [
        ultar_i18n::Lang::Ar,
        ultar_i18n::Lang::En,
        ultar_i18n::Lang::De,
    ] {
        let tr = crate::i18n::translator(lang, None);
        for key in ERROR_KEYS {
            assert!(tr.has(key), "{lang:?}: {key}");
        }
    }
}

/// The updater refuses with its own codes (busy, nothing downloaded): the Settings app says
/// the updater's reason, not the settings service's text of the same number.
#[test]
fn a_refused_update_is_said_with_the_updaters_text() {
    let dir = std::env::temp_dir().join(format!("ultar-settings-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("bus.sock");
    let peer = Arc::new(FixedIdentity::new(Identity::new("app.settings").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&socket, peer)
        .start()
        .unwrap();
    let updater = Client::connect(&socket, ClientOptions::named("updated")).unwrap();
    let endpoint = updater.register("update").unwrap();
    let server = std::thread::spawn(move || {
        for code in [23, 22, 2] {
            let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
            request.fail(ErrorCode::Service(code)).unwrap();
        }
    });
    let app = Client::connect(&socket, ClientOptions::named("settings")).unwrap();
    let mut port = BusUpdate::new(app);
    let refused = |key: &str| Err(PortError::Refused(Text::key(key)));
    assert_eq!(port.check(), refused("update.error.busy"));
    assert_eq!(port.apply(), refused("update.error.not_staged"));
    assert_eq!(port.download(), refused("update.error.no_trusted_keys"));
    server.join().unwrap();
    // the broker wakes its gate through the socket: stop it before the folder goes
    drop(broker);
    let _ = std::fs::remove_dir_all(&dir);
}
