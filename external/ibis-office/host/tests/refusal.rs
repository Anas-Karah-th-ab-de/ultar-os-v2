//! A refused start tells the person why (OFFEN-PLAN 11.4): the starter, run as the launcher
//! runs it, ends with its exit code and posts a notification whose texts are in the desktop
//! shell's catalogue in every language it ships. A test bus plays the notification service.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use ultar_bus::messages::notify::{Body, Post, PostReply, SERVICE};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_office_suite::{Refusal, BUNDLE, LOADER, RUNTIME};

const STARTER: &str = env!("CARGO_BIN_EXE_ultar-office-suite");

fn root(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("ultar-office-refusal-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::create_dir_all(root.join("areas/documents")).unwrap();
    root
}

/// A package with the program and its loader (empty files: the start is refused before
/// anything runs).
fn bundle(app: &Path) {
    let bundle = app.join(BUNDLE);
    std::fs::create_dir_all(bundle.join("libexec")).unwrap();
    std::fs::create_dir_all(bundle.join(RUNTIME).join("lib")).unwrap();
    std::fs::write(bundle.join("libexec/ibisOffice"), "").unwrap();
    std::fs::write(bundle.join(RUNTIME).join("lib").join(LOADER), "").unwrap();
}

/// Runs the starter with `args` and the bus at `socket` (if any); its exit code and the
/// notification it posted.
fn start(root: &Path, args: &[&str], with_bus: bool) -> (Option<i32>, Option<Post>) {
    let socket = root.join("bus.sock");
    let auth = Arc::new(FixedIdentity::new(Identity::new("system").unwrap()));
    let _broker = Broker::builder(Policy::allow_all())
        .listen(&socket, auth)
        .start()
        .unwrap();
    let notify = Client::connect(&socket, ClientOptions::named("notifyd")).unwrap();
    let endpoint = notify.register(SERVICE).unwrap();
    let mut command = Command::new(STARTER);
    command
        .args(args)
        .env("ULTAR_OFFICE_APP", root.join("app"))
        .env("ULTAR_OFFICE_DATA", root.join("data"))
        .env("ULTAR_AREAS", root.join("areas"))
        .env_remove("ULTAR_OPEN_URI")
        .stderr(Stdio::null());
    if with_bus {
        command.env("ULTAR_BUS_SOCKET", &socket);
    } else {
        command.env_remove("ULTAR_BUS_SOCKET");
    }
    let mut child = command.spawn().unwrap();
    let mut posted = None;
    if with_bus {
        let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
        request
            .respond(|post: Post| {
                posted = Some(post);
                Ok::<PostReply, ErrorCode>(PostReply { id: 1 })
            })
            .unwrap();
    }
    let code = child.wait().unwrap().code();
    (code, posted)
}

fn assert_says(post: Option<Post>, refusal: Refusal) {
    let post = post.expect("a notification");
    assert_eq!(post.title.key, refusal.key());
    assert_eq!(
        post.body,
        Body::Localized(ultar_bus::Text::key(refusal.body_key()))
    );
    assert_eq!(post.app_id, "office-suite");
}

#[test]
fn a_package_without_the_program_says_so() {
    let root = root("bundle");
    let (code, post) = start(&root, &[], true);
    assert_eq!(code, Some(66));
    assert_says(post, Refusal::Bundle);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_address_outside_the_areas_says_so() {
    let root = root("address");
    bundle(&root.join("app"));
    let (code, post) = start(&root, &["files://documents/../../etc/passwd"], true);
    assert_eq!(code, Some(64));
    assert_says(post, Refusal::Address);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn without_a_bus_the_refusal_still_ends_at_once() {
    let root = root("nobus");
    let begun = std::time::Instant::now();
    let (code, post) = start(&root, &[], false);
    assert_eq!(code, Some(66));
    assert!(post.is_none());
    assert!(begun.elapsed() < Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_shell_has_the_texts_in_every_language() {
    let catalogs =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../platform/ultar-desktop/locales");
    for lang in ["ar", "en", "de"] {
        let text = std::fs::read_to_string(catalogs.join(format!("{lang}.ftl"))).unwrap();
        for refusal in [Refusal::Address, Refusal::TooMany, Refusal::Bundle] {
            for key in [refusal.key(), refusal.body_key()] {
                let line = text.lines().find(|l| {
                    l.split_once('=')
                        .is_some_and(|(k, v)| k.trim() == key && !v.trim().is_empty())
                });
                assert!(line.is_some(), "{key} is missing in {lang}.ftl");
            }
        }
    }
}
