//! OFFEN-PLAN 5.5a: the helper asks the Store's service for apps over a real bus, under the
//! **shipped** bus policy. It gets what the loaded catalogue holds, a reason while there is
//! none, and nobody else gets an answer.

#![cfg(feature = "bus")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::store::{Search, SearchReply, ERROR_NO_CATALOG};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, Identity, Policy, TokenIdentity,
};
use ultar_store::ask::{serve, Shared};
use ultar_store::catalog::Catalog;

const SAMPLE: &str = include_str!("fixtures/sample-catalog.toml");

fn connect(path: &std::path::Path, name: &str) -> Client {
    let options = ClientOptions {
        token: Some(name.to_owned()),
        ..ClientOptions::named(name)
    };
    Client::connect(path, options).unwrap()
}

fn ask(client: &Client, words: &str) -> Result<SearchReply, BusError> {
    let ask = Search {
        words: words.to_owned(),
    };
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match client.call(&ask, Duration::from_secs(5)) {
            // the service's thread registers its name first
            Err(BusError::Remote(ErrorCode::UnknownService)) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20));
            }
            answer => return answer,
        }
    }
}

#[test]
fn only_the_helper_searches_the_catalogue_the_service_has_loaded() {
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let path = std::env::temp_dir().join(format!("store-ask-{}.sock", std::process::id()));
    let mut auth = TokenIdentity::new();
    for name in ["app.store", "system.agentd", "app.browser"] {
        auth = auth.with_token(name, Identity::new(name).unwrap());
    }
    let _broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&path, Arc::new(auth))
        .start()
        .unwrap();
    let shared = Shared::default();
    let lang = ultar_i18n::Lang::En;
    serve(connect(&path, "app.store"), Arc::clone(&shared), lang);

    let helper = connect(&path, "system.agentd");
    let not_yet = ErrorCode::Service(ERROR_NO_CATALOG);
    assert!(matches!(ask(&helper, "x"), Err(BusError::Remote(code)) if code == not_yet));

    let catalog = Catalog::parse(SAMPLE).unwrap();
    let (id, name) = (catalog.apps[0].id.clone(), catalog.apps[0].name.en.clone());
    *shared.lock().unwrap() = Some(catalog);
    let found = ask(&helper, &name).unwrap().apps;
    assert_eq!((&found[0].id, &found[0].name), (&id, &name));

    let other = connect(&path, "app.browser");
    let denied = ErrorCode::PermissionDenied;
    assert!(matches!(ask(&other, &name), Err(BusError::Remote(code)) if code == denied));
}
