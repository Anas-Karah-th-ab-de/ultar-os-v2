//! The real `ultar-docsignd` behind the real broker: nothing is signed without the person's
//! yes in the system dialog, the key is made at the first yes and kept, the signature is a
//! valid CMS over the digest in the person's name, and only the PDF reader may ask.

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use ultar_bus::messages::docsign::{AskDocSign, DocSignReply, SignOutcome, SignPdf, SignPdfReply};
use ultar_bus::messages::session::{SessionState, SessionUser, Users, UsersReply};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_docsign::{cert, cms, der};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.docsignd"
register = ["docsign"]
subscribe = ["session.state"]
call = ["sysdialog.doc_sign", "session.users"]

[[rule]]
identity = "system.sessiond"
register = ["session"]
publish = ["session.state"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.pdf"
call = ["docsign.sign_pdf"]

[[rule]]
identity = "app.other"
call = []
"#;

const IDS: [&str; 5] = [
    "system.docsignd",
    "system.sessiond",
    "system.sysdialog",
    "app.pdf",
    "app.other",
];

struct Rig {
    world: World,
    keys: PathBuf,
    _daemon: Daemon,
    /// What the system dialog was asked.
    asked: mpsc::Receiver<AskDocSign>,
    /// What the person answers.
    accept: Arc<AtomicBool>,
}

/// The broker, a session service that knows Anas as "Anas Kara", a system dialog that
/// answers with `accept` after `pause`, and the signing service.
fn rig(tag: &str, pause: Duration) -> Rig {
    let world = World::new(tag, POLICY, &IDS);
    world.serve("system.sessiond", "session", |request| {
        if request.decode::<Users>().is_ok() {
            let users = vec![SessionUser {
                name: "anas".into(),
                display_name: "Anas Kara".into(),
                active: true,
            }];
            let _ = request.reply(&UsersReply { users });
        }
    });
    let accept = Arc::new(AtomicBool::new(false));
    let (tx, asked) = mpsc::channel();
    let answer = accept.clone();
    world.serve("system.sysdialog", "sysdialog", move |request| {
        if let Ok(question) = request.decode::<AskDocSign>() {
            let _ = tx.send(question);
            std::thread::sleep(pause);
            let accept = answer.load(Ordering::SeqCst);
            let _ = request.reply(&DocSignReply { accept });
        }
    });
    let keys = world.subdir("keys");
    let daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-docsignd"),
        "system.docsignd",
        &["--dir", keys.to_str().unwrap()],
    );
    Rig {
        world,
        keys,
        _daemon: daemon,
        asked,
        accept,
    }
}

fn front(world: &World, user: Option<&str>) {
    world
        .client("system.sessiond")
        .publish(&SessionState {
            user: user.map(str::to_owned),
            signed_in: user.iter().map(|u| (*u).to_owned()).collect(),
        })
        .unwrap();
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(70));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn sign(client: &Client, digest: &[u8]) -> SignOutcome {
    let ask = SignPdf {
        digest: digest.to_vec(),
        document: "Vertrag.pdf".into(),
    };
    let reply: SignPdfReply = call(client, &ask).unwrap();
    reply.outcome
}

/// Waits until the service knows somebody in front (a short digest is refused only then).
fn someone_in_front(client: &Client) {
    assert!(wait_until(WAIT, || sign(client, &[0; 31]) == SignOutcome::BadDigest));
}

/// The elements inside a constructed element, whole.
fn inside(element: &[u8]) -> Vec<&[u8]> {
    let (_, mut rest, _) = der::read(element).unwrap();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (one, next) = der::whole(rest).unwrap();
        out.push(one);
        rest = next;
    }
    out
}

/// Checks the CMS: signed by the key of the certificate it carries, over `digest`.
/// Returns the certificate.
fn verified(cms_der: &[u8], digest: &[u8; 32]) -> Vec<u8> {
    let signed_data = inside(inside(cms_der)[1])[0];
    let fields = inside(signed_data);
    let (_, certificate, _) = der::read(fields[3]).unwrap();
    let signer = inside(inside(fields[4])[0]);
    let mut attrs = signer[3].to_vec();
    attrs[0] = der::SET;
    assert_eq!(attrs, cms::signed_attributes(digest, certificate));
    let (_, sig, _) = der::read(signer[5]).unwrap();
    let parts = cert::parts(certificate).unwrap();
    let public = VerifyingKey::from_sec1_bytes(parts.point).unwrap();
    assert!(public
        .verify(&attrs, &Signature::from_der(sig).unwrap())
        .is_ok());
    certificate.to_vec()
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn nothing_is_signed_without_the_yes_and_the_yes_signs_in_the_persons_name() {
    let r = rig("docsignd-yes", Duration::ZERO);
    let pdf = r.world.client("app.pdf");
    assert_eq!(
        sign(&pdf, &[1; 32]),
        SignOutcome::NoPerson,
        "nobody in front"
    );
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);

    // The person says no: nothing signed, no key made.
    assert_eq!(sign(&pdf, &[1; 32]), SignOutcome::Declined);
    let question = r.asked.recv_timeout(WAIT).unwrap();
    assert_eq!(
        question.app_name, "app.pdf",
        "the app as the broker knows it"
    );
    assert_eq!(question.document, "Vertrag.pdf");
    assert_eq!(question.signer, "Anas Kara");
    assert!(files(&r.keys).is_empty());

    // Yes: a signature over the digest, by a key whose certificate carries the name.
    r.accept.store(true, Ordering::SeqCst);
    let digest = [0x42; 32];
    let SignOutcome::Signed(first) = sign(&pdf, &digest) else {
        panic!("signed");
    };
    let cert_first = verified(&first, &digest);
    assert!(cert_first.windows(9).any(|w| w == b"Anas Kara"));
    assert_eq!(files(&r.keys), ["anas.sign"]);

    // The next signature uses the same key and asks again; other apps get nothing.
    let SignOutcome::Signed(second) = sign(&pdf, &[0x43; 32]) else {
        panic!("signed again");
    };
    assert_eq!(verified(&second, &[0x43; 32]), cert_first);
    assert_eq!(r.asked.try_iter().count(), 2, "one question per signature");
    let other = r.world.client("app.other");
    let refused = other.call(
        &SignPdf {
            digest: vec![0; 32],
            document: String::new(),
        },
        Duration::from_secs(5),
    );
    assert!(matches!(
        refused,
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}

#[test]
fn one_signature_at_a_time_and_a_yes_after_a_switch_signs_nothing() {
    let r = rig("docsignd-switch", Duration::from_millis(1500));
    r.accept.store(true, Ordering::SeqCst);
    front(&r.world, Some("anas"));
    someone_in_front(&r.world.client("app.pdf"));

    let first = std::thread::spawn({
        let pdf = r.world.client("app.pdf");
        move || sign(&pdf, &[7; 32])
    });
    let _ = r.asked.recv_timeout(WAIT).unwrap();
    // While the dialog is open: a second request waits for nothing, and the person changes.
    let pdf = r.world.client("app.pdf");
    assert_eq!(sign(&pdf, &[8; 32]), SignOutcome::Busy);
    front(&r.world, Some("lina"));
    assert_eq!(first.join().unwrap(), SignOutcome::Declined);
    assert!(files(&r.keys).is_empty(), "no key made for anybody");
}
