//! The signing service behind the real broker, with stand-ins for the session, the system
//! dialog and the person.
#![allow(dead_code)]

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
subscribe = ["session.state", "account.removed"]
call = ["sysdialog.doc_sign", "session.users", "timestamp.stamp"]

[[rule]]
identity = "system.stampd"
register = ["timestamp"]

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

[[rule]]
identity = "system.accountd"
publish = ["account.removed"]
"#;

const IDS: [&str; 6] = [
    "system.docsignd",
    "system.stampd",
    "system.sessiond",
    "system.sysdialog",
    "app.pdf",
    "app.other",
];

pub struct Rig {
    pub world: World,
    pub keys: PathBuf,
    /// The signing service, and the time stamp service when there is a provider file.
    pub daemons: Vec<Daemon>,
    /// What the system dialog was asked.
    pub asked: mpsc::Receiver<AskDocSign>,
    /// What the person answers.
    pub accept: Arc<AtomicBool>,
}

/// The broker, a session service that knows Anas as "Anas Kara", a system dialog that
/// answers with `accept` after `pause`, and the signing service.
pub fn rig(tag: &str, pause: Duration) -> Rig {
    rig_with(tag, pause, None)
}

/// The same with the time stamp service and this provider file.
pub fn rig_with(tag: &str, pause: Duration, provider: Option<&Path>) -> Rig {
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
    let file = provider.map(|p| p.to_str().unwrap());
    let more: Vec<&str> = file.iter().flat_map(|f| ["--provider", *f]).collect();
    let args = [&["--dir", keys.to_str().unwrap()][..], &more].concat();
    let program = env!("CARGO_BIN_EXE_ultar-docsignd");
    let mut daemons = vec![world.spawn(program, "system.docsignd", &args)];
    if provider.is_some() {
        let program = env!("CARGO_BIN_EXE_ultar-stampd");
        daemons.push(world.spawn(program, "system.stampd", &more));
    }
    Rig {
        world,
        keys,
        daemons,
        asked,
        accept,
    }
}

pub fn front(world: &World, user: Option<&str>) {
    world
        .client("system.sessiond")
        .publish(&SessionState {
            user: user.map(str::to_owned),
            signed_in: user.iter().map(|u| (*u).to_owned()).collect(),
        })
        .unwrap();
}

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(70));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

pub fn sign_reply(client: &Client, digest: &[u8]) -> SignPdfReply {
    let ask = SignPdf {
        digest: digest.to_vec(),
        document: "Vertrag.pdf".into(),
    };
    call(client, &ask).unwrap()
}

pub fn sign(client: &Client, digest: &[u8]) -> SignOutcome {
    sign_reply(client, digest).outcome
}

/// Waits until the service knows somebody in front (a short digest is refused only then).
pub fn someone_in_front(client: &Client) {
    assert!(wait_until(WAIT, || sign(client, &[0; 31]) == SignOutcome::BadDigest));
}

/// The elements inside a constructed element, whole.
pub fn inside(element: &[u8]) -> Vec<&[u8]> {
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
pub fn verified(cms_der: &[u8], digest: &[u8; 32]) -> Vec<u8> {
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

pub fn files(dir: &Path) -> Vec<String> {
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
