//! The rest of the helper's run under the real launcher (`helper.rs`): Ultar Office's service
//! in its cell (OFFEN-PLAN 5.9) and a file the person chooses for another device (5.12).
//!
//! Real: the launcher, the cells, the bus with the shipped policy, the shipped helper, the
//! manifests of `office-suite` and `files`, `ultar-office-agent`. Stand-ins: ibisOffice
//! (`ultar-office-fake` in the place of the package's loader), the mesh, and the Files window –
//! this program itself, started by the launcher as the app `files`: it chooses like a person,
//! without a screen.

use super::helper::{client, held, own_user, put, stand_in, Bench};
use super::Run;
use std::io::Read;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::filepick::{split_request, Choice, Picked};
use ultar_bus::messages::launcher::{FileSend, InstanceState};
use ultar_bus::messages::mesh::{
    DeviceKind, MeshState, Peer, SendFile, SendOutcome, Stage, Target,
};
use ultar_bus::{Client, ClientOptions, ErrorCode, IncomingRequest};

const OFFER: &str = "files://documents/offer.docx";
const LETTER: &str = "Dear Amal, the price is 10.";
const PHOTO: &str = "photo.jpg";
/// Where the Files stand-in reads what the person chooses (the path as the device's services
/// see it, as the real window answers); while the file is not there, the person cancels.
const CHOICE: &str = "choice";
const PICTURE: &[u8] = b"picture";
const CALL: Duration = Duration::from_secs(30);

/// What the stand-in mesh got: name and content of each file.
type Got = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// The Files window when the launcher starts this program as the app `files`: `true` when that
/// was so (the program then ends).
pub fn files_window() -> bool {
    let Ok(uri) = std::env::var("ULTAR_OPEN_URI") else {
        return false;
    };
    let (_, Some((_, ticket))) = split_request(&uri) else {
        println!("FILES: no request in {uri}");
        return true;
    };
    let areas = std::env::var("ULTAR_AREAS").unwrap_or_else(|_| "/areas".into());
    let chosen = std::fs::read_to_string(format!("{areas}/documents/{CHOICE}"));
    let choice = chosen.ok().map(|path| Choice {
        uri: format!("files://documents/{PHOTO}"),
        path,
        name: PHOTO.into(),
    });
    let picked = Picked {
        ticket: ticket.to_owned(),
        choice,
        replace: false,
    };
    let socket = std::env::var("ULTAR_BUS_SOCKET").unwrap_or_default();
    let options = ClientOptions::named("files");
    let told = Client::connect(std::path::Path::new(&socket), options)
        .and_then(|bus| bus.publish(&picked).map(|()| bus));
    println!("FILES: answered {}", told.is_ok());
    // the answer is on its way before the window closes
    std::thread::sleep(Duration::from_secs(1));
    true
}

/// The office suite: read without a question, changed only after a yes, saved over the file.
pub fn office(b: &Bench, uid: u32) -> Result<(), String> {
    put(&b.documents, "offer.docx", LETTER.as_bytes()).map_err(|e| format!("offer {e}"))?;
    let before = b.asked().len();
    let read = [("tool", "docx_get_text"), ("place", OFFER), ("args", "{}")];
    b.wants("office_read", &read, StepOutcome::Done, "the price is 10")?;
    if b.asked().len() != before {
        return Err("office_read asked the person".into());
    }
    own_user(b.service("office-suite")?.pid, uid)?;
    let change = [
        ("tool", "docx_replace_text"),
        ("place", OFFER),
        ("args", "{\"find\":\"10\",\"replace\":\"12\"}"),
    ];
    b.seen.confirm.store(false, Ordering::SeqCst);
    b.wants("office_change", &change, StepOutcome::NotConfirmed, "")?;
    if b.file("offer.docx")? != LETTER.as_bytes() {
        return Err("office_change: a no changed the document".into());
    }
    b.seen.confirm.store(true, Ordering::SeqCst);
    b.wants("office_change", &change, StepOutcome::Done, "")?;
    let now = b.file("offer.docx")?;
    if now != LETTER.replace("10", "12").as_bytes() {
        let now = String::from_utf8_lossy(&now).into_owned();
        return Err(format!("office_change: the document says {now:?}"));
    }
    println!("HELFER: office-suite in its cell, changed only after a yes");
    Ok(())
}

/// What the mesh tells of itself: one paired device, connected. The helper settles which device is
/// meant before it asks for a file (since 25.12.2026, `toolbox_device.rs`).
fn one_phone() -> MeshState {
    MeshState {
        enabled: true,
        peers: vec![Peer {
            id: "phone-1".into(),
            name: "Phone".into(),
            kind: DeviceKind::Phone,
            capabilities: Vec::new(),
            paired: true,
            reachable: true,
            rights: Vec::new(),
        }],
        ..MeshState::default()
    }
}

/// The mesh: redeems the ticket at the launcher and reads the file it gets.
fn mesh(run: &Run) -> Result<Got, String> {
    let got = Got::default();
    let (seen, redeemer) = (Arc::clone(&got), client(run, "mesh")?);
    redeemer
        .publish(&one_phone())
        .map_err(|e| format!("mesh.state {e}"))?;
    stand_in(run, "mesh", "mesh", move |request: IncomingRequest| {
        let Ok(call) = request.decode::<SendFile>() else {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        };
        let send = FileSend {
            ticket: call.ticket,
        };
        let outcome = match redeemer.call_with_fds(&send, &[], CALL) {
            Ok((reply, fds)) => {
                let mut content = Vec::new();
                for fd in fds {
                    let _ = std::fs::File::from(fd).read_to_end(&mut content);
                }
                held(&seen).push((reply.name, content));
                SendOutcome::Offered {
                    offer: 1,
                    target: Target {
                        device: call.device,
                        name: "Phone".into(),
                        kind: DeviceKind::Phone,
                        stage: Stage::File,
                    },
                }
            }
            Err(_) => SendOutcome::NoTarget,
        };
        let _ = request.reply(&outcome);
    })?;
    Ok(got)
}

/// `send_file`: the launcher opens Files, the person cancels – nothing goes; the person chooses
/// – exactly that file goes, through a ticket the helper never sees the file with.
pub fn send(run: &Run, b: &Bench) -> Result<(), String> {
    let got = mesh(run)?;
    let device = [("device", "phone-1")];
    // cancelled, and not failed for another reason: then the launcher says why Files is not there
    b.wants("send_file", &device, StepOutcome::Failed, "chose no file")
        .map_err(|e| match super::start(b.admin, "files") {
            Ok(pid) => format!("{e}; files starts by itself as {pid}"),
            Err(why) => format!("{e}; {why}"),
        })?;
    if !held(&got).is_empty() {
        return Err("send_file: a cancelled choice was sent".into());
    }
    // one window of an app at a time: while Files is open the launcher starts no second one
    let ended = [InstanceState::Stopped, InstanceState::Crashed];
    super::wait_app(b.admin, "files", &ended)?;
    let photo = b.documents.join(PHOTO).display().to_string();
    put(&b.documents, PHOTO, PICTURE)
        .and_then(|()| put(&b.documents, CHOICE, photo.as_bytes()))
        .map_err(|e| format!("{PHOTO} {e}"))?;
    b.wants("send_file", &device, StepOutcome::Done, "offered to Phone")?;
    let files = held(&got).clone();
    if files != [(PHOTO.to_owned(), PICTURE.to_vec())] {
        return Err(format!("send_file: the mesh got {files:?}"));
    }
    println!("HELFER: send_file through the launcher: one file, chosen in Files");
    Ok(())
}
