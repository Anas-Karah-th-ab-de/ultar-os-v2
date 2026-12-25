//! A refused start tells the person why (OFFEN-PLAN 11.4): the starter, run as the launcher
//! runs it, posts a notification whose texts are in the desktop shell's catalogue in every
//! language it ships, and ends with the code that keeps the launcher silent – with its own when
//! the person did not get it. A test bus plays the notification service.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use ultar_bus::messages::launcher::EXIT_TOLD;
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

/// What becomes of a notification.
#[derive(Clone, Copy, PartialEq)]
enum Notices {
    Shown,
    Refused,
    /// The cell has no bus.
    NoBus,
}

/// Runs the starter with `args`; its exit code and the notification it posted.
fn start(root: &Path, args: &[&str], notices: Notices) -> (Option<i32>, Option<Post>) {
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
    let with_bus = notices != Notices::NoBus;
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
                match notices {
                    Notices::Shown => Ok(PostReply { id: 1 }),
                    _ => Err(ErrorCode::LimitExceeded),
                }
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
    let (code, post) = start(&root, &[], Notices::Shown);
    assert_eq!(code, Some(EXIT_TOLD.into()));
    assert_says(post, Refusal::Bundle);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_address_outside_the_areas_says_so() {
    let root = root("address");
    bundle(&root.join("app"));
    let outside = ["files://documents/../../etc/passwd"];
    let (code, post) = start(&root, &outside, Notices::Shown);
    assert_eq!(code, Some(EXIT_TOLD.into()));
    assert_says(post, Refusal::Address);
    // the person did not get it: the launcher has to say something
    let (code, post) = start(&root, &outside, Notices::Refused);
    assert_eq!(code, Some(64));
    assert_says(post, Refusal::Address);
    let _ = std::fs::remove_dir_all(&root);
}

/// The office says nothing of the document it shows: its starter tells the device mesh and offers
/// the file, before the office takes the process over (OFFEN-PLAN 6.4).
#[test]
fn a_start_with_a_document_is_told_to_the_mesh() {
    use std::os::unix::fs::PermissionsExt;
    use ultar_bus::messages::launcher::{FileOffer, Offer};
    use ultar_bus::messages::mesh::{Done, SetActivity};
    let root = root("shown");
    bundle(&root.join("app"));
    let program = root.join("app").join(BUNDLE).join(RUNTIME);
    let program = program.join("lib").join(LOADER);
    std::fs::write(&program, "#!/bin/sh\nexit 7\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(root.join("areas/documents/a b.docx"), b"letter").unwrap();
    let socket = root.join("bus.sock");
    let auth = Arc::new(FixedIdentity::new(Identity::new("system").unwrap()));
    let _broker = Broker::builder(Policy::allow_all())
        .listen(&socket, auth)
        .start()
        .unwrap();
    let services = Client::connect(&socket, ClientOptions::named("services")).unwrap();
    let launcher = services.register("launcher").unwrap();
    let mesh = services.register("mesh").unwrap();
    let mut child = Command::new(STARTER)
        .env("ULTAR_OFFICE_APP", root.join("app"))
        .env("ULTAR_OFFICE_DATA", root.join("data"))
        .env("ULTAR_AREAS", root.join("areas"))
        .env("ULTAR_OPEN_URI", "files://documents/a%20b.docx#b3")
        .env("ULTAR_BUS_SOCKET", &socket)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let wait = Duration::from_secs(10);
    let mut request = launcher.recv_timeout(wait).unwrap();
    let call = request.decode::<FileOffer>().unwrap();
    let address = "files://documents/a%20b.docx";
    assert_eq!((call.service.as_str(), call.draft), ("system.mesh", None));
    assert_eq!(call.place.as_deref(), Some(address));
    let mut file = std::fs::File::from(request.take_fds().remove(0));
    let mut text = String::new();
    std::io::Read::read_to_string(&mut file, &mut text).unwrap();
    assert_eq!(text, "letter");
    let (offer, name) = ("offer1".to_owned(), "a b.docx".to_owned());
    request.reply(&Offer { offer, name }).unwrap();
    let request = mesh.recv_timeout(wait).unwrap();
    let said = request.decode::<SetActivity>().unwrap();
    request.reply(&Done { ok: true }).unwrap();
    let shown = said.activity.unwrap();
    assert_eq!((shown.app.as_str(), said.window), ("office-suite", None));
    assert_eq!(shown.title, "a b.docx");
    assert_eq!(shown.file.as_deref(), Some("offer1"));
    // without the place in it, which means nothing to the office
    assert_eq!(shown.uri.as_deref(), Some(address));
    // then the office runs
    assert_eq!(child.wait().unwrap().code(), Some(7));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn without_a_bus_the_refusal_still_ends_at_once() {
    let root = root("nobus");
    let begun = std::time::Instant::now();
    let (code, post) = start(&root, &[], Notices::NoBus);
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
