//! "Continue on another device" for Ultar Office (OFFEN-PLAN 6.4): which answer is a document the
//! office shows next, and the program itself with a launcher and a mesh on a real bus.
mod common;

use common::*;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::{FileOffer, Offer, Pick, PickReply};
use ultar_bus::messages::mesh::{Activity, Done, SetActivity};
use ultar_bus::{Broker, Call, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_office_pick::output::{Answer, EXIT_CANCELLED, EXIT_CHOSEN};
use ultar_office_pick::shown::{document, Document};

#[test]
fn a_document_to_open_or_to_save_is_shown_next_and_nothing_else() {
    let t = Tmp::new();
    let shown = |words: &[&str], code, paths: &[&str]| {
        let words = words.iter().map(|w| (*w).to_owned());
        let request = ultar_office_pick::args::parse(words).unwrap();
        let lines = paths.iter().map(|p| t.path(p).display().to_string() + "\n");
        let stdout = lines.collect::<String>();
        document(&request, &t.roots(), &Answer { code, stdout })
    };
    let doc = |address: &str, name: &str, file: Option<&str>| {
        Some(Document {
            address: address.to_owned(),
            name: name.to_owned(),
            file: file.map(|file| t.path(file)),
        })
    };
    let (letter, open) = ("documents/Brief ä.docx", ["open", "--ext", "docx"]);
    let address = "files://documents/Brief%20%C3%A4.docx";
    let brief = doc(address, "Brief ä.docx", Some(letter));
    assert_eq!(shown(&open, EXIT_CHOSEN, &[letter]), brief);
    // of several files the last one's window comes to the front
    let several = ["downloads/a.docx", letter];
    assert_eq!(shown(&["open", "--multiple"], EXIT_CHOSEN, &several), brief);
    // "save as": the office makes the file itself; the second line is the format
    let save = ["save", "--name", "x"];
    let new = doc("files://documents/New.docx", "New.docx", None);
    assert_eq!(shown(&save, EXIT_CHOSEN, &["documents/New.docx", "0"]), new);
    // a picture, data, a folder, a copy of a file from elsewhere, nothing
    for title in ["picture", "import"] {
        let words = ["open", "--title-key", title];
        assert_eq!(shown(&words, EXIT_CHOSEN, &[letter]), None);
    }
    let folders = ["open", "--folders"];
    assert_eq!(shown(&folders, EXIT_CHOSEN, &["documents"]), None);
    assert_eq!(shown(&open, EXIT_CHOSEN, &["../picked/1/a.docx"]), None);
    assert_eq!(shown(&open, EXIT_CANCELLED, &[]), None);
}

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.mesh"
register = ["mesh"]

[[rule]]
identity = "app.office-suite"
call     = ["launcher.pick", "launcher.file_offer", "mesh.set_activity"]
pass_fd  = ["launcher.file_offer"]
"#;

/// A bus with a launcher whose person chooses `Brief.docx` to open and `New.docx` to save, and a
/// mesh that hands on what it is told.
fn system(t: &Tmp) -> (Broker, [Client; 2], Receiver<SetActivity>) {
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let socket = |name: &str| t.0.join(name);
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&socket("launcher"), fixed("system.launcher"))
        .listen(&socket("mesh"), fixed("system.mesh"))
        .listen(&socket("office"), fixed("app.office-suite"))
        .start()
        .unwrap();
    let service = |name: &str| Client::connect(&socket(name), ClientOptions::named(name)).unwrap();
    let (launcher, mesh) = (service("launcher"), service("mesh"));
    let (files, mesh_calls) = (launcher.register("launcher"), mesh.register("mesh"));
    let (files, mesh_calls) = (files.unwrap(), mesh_calls.unwrap());
    let documents = t.path("documents");
    std::thread::spawn(move || {
        files.run(|request| {
            if request.method() == FileOffer::METHOD {
                let call = request.decode::<FileOffer>().unwrap();
                let (offer, name) = (call.place.unwrap(), String::new());
                let _ = request.reply(&Offer { offer, name });
                return;
            }
            let save = request.decode::<Pick>().unwrap().purpose == Purpose::Save;
            let name = if save { "New.docx" } else { "Brief.docx" };
            let path = Some(documents.join(name).display().to_string());
            let name = Some(name.to_owned());
            let _ = request.reply(&PickReply { name, path });
        })
    });
    let (tell, told) = channel();
    std::thread::spawn(move || {
        mesh_calls.run(|request| {
            let _ = tell.send(request.decode::<SetActivity>().unwrap());
            let _ = request.reply(&Done { ok: true });
        })
    });
    (broker, [launcher, mesh], told)
}

/// The program as ibisOffice starts it: it prints the path, and the mesh knows the document.
#[test]
fn the_program_tells_the_mesh_what_the_office_opens_and_saves() {
    let t = Tmp::new();
    std::fs::write(t.path("documents/Brief.docx"), b"letter").unwrap();
    let (_broker, _services, told) = system(&t);
    for (words, name) in [
        (&["open"][..], "Brief.docx"),
        (&["save", "--name", "x.docx"], "New.docx"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ultar-office-pick"))
            .args(words)
            .env_clear()
            .env("ULTAR_APP_ID", "office-suite")
            .env("ULTAR_AREAS", t.areas())
            .env("ULTAR_BUS_SOCKET", t.0.join("office"))
            .env("HOME", t.0.join("data"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let printed = String::from_utf8(out.stdout).unwrap();
        let path = t.path("documents").join(name).display().to_string();
        assert_eq!(printed.lines().next(), Some(path.as_str()));
        let address = format!("files://documents/{name}");
        let word = told.recv_timeout(Duration::from_secs(10)).unwrap();
        let wanted = Activity {
            app: "office-suite".to_owned(),
            title: name.to_owned(),
            uri: Some(address.clone()),
            file: Some(address),
        };
        assert_eq!((word.activity, word.window), (Some(wanted), None));
    }
}
