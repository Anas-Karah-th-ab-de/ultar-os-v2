//! The picker through a real broker: this test is the launcher. An app gets the chosen
//! file open – for reading, for editing, or a new one to save into – no answer when the
//! person cancelled, and "failed" when the launcher refuses or may not be called.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Pick, PickReply};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_pick::{Picked, Picker, Purpose};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.pick"]

[[rule]]
identity = "app.editor"
call     = ["launcher.pick"]
"#;

struct World {
    dir: PathBuf,
    _launcher: Client,
    broker: Option<Broker>,
}

/// A broker with a launcher that hands `chosen.txt` over as asked: read-only for a file,
/// read-write to edit, a new `<name>` to save; a start of `files://cancel/` is cancelled
/// and `files://refuse/` refused.
fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("ultar-pick-bus-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("chosen.txt"), b"chosen").unwrap();
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
        .listen(&dir.join("editor.sock"), fixed("app.editor"))
        .listen(&dir.join("stranger.sock"), fixed("app.stranger"))
        .start()
        .unwrap();
    let launcher =
        Client::connect(&dir.join("launcher.sock"), ClientOptions::named("launcher")).unwrap();
    let endpoint = launcher.register("launcher").unwrap();
    let files = dir.clone();
    std::thread::spawn(move || {
        endpoint.run(|request| {
            let call = request.decode::<Pick>().unwrap();
            let chosen = files.join("chosen.txt");
            let mut open = std::fs::OpenOptions::new();
            let (file, name) = match (call.purpose, call.start.as_str()) {
                (_, "files://cancel/") => {
                    let _ = request.reply(&PickReply {
                        name: None,
                        path: None,
                    });
                    return;
                }
                (_, "files://refuse/") | (Purpose::Folder | Purpose::Several, _) => {
                    let _ = request.fail(ErrorCode::Service(1));
                    return;
                }
                (Purpose::File, _) => (open.read(true).open(chosen), "chosen.txt"),
                (Purpose::Edit, _) => (open.read(true).write(true).open(chosen), "chosen.txt"),
                (Purpose::Save, _) => (
                    open.write(true)
                        .create_new(true)
                        .open(files.join("new.txt")),
                    "new.txt",
                ),
            };
            let reply = PickReply {
                name: Some(name.to_owned()),
                path: None,
            };
            let _ = request.reply_with_fds(&reply, &[file.unwrap().as_fd()]);
        })
    });
    World {
        dir,
        _launcher: launcher,
        broker: Some(broker),
    }
}

impl Drop for World {
    fn drop(&mut self) {
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn answer(picker: &Picker) -> Option<Picked> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(picked) = picker.take() {
            return Some(picked);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn text(file: &mut File) -> std::io::Result<String> {
    let mut text = String::new();
    file.read_to_string(&mut text).map(|_| text)
}

#[test]
fn the_chosen_file_arrives_open_as_it_was_asked_for() {
    let w = world("ok");
    let picker = Picker::connect(Some(&w.dir.join("editor.sock")), "org.ultar.editor");
    assert!(picker.available());
    // to read
    picker.ask(Purpose::File, String::new());
    let Some(Picked::Open(kept, name)) = answer(&picker) else {
        panic!("no file");
    };
    let mut file = kept.into_file();
    assert_eq!(
        (name.as_str(), text(&mut file).unwrap().as_str()),
        ("chosen.txt", "chosen")
    );
    assert!(file.write_all(b"x").is_err(), "read-only");
    // to edit: the same file, and it can be saved into
    picker.ask(Purpose::Edit, String::new());
    let Some(Picked::Open(kept, _)) = answer(&picker) else {
        panic!("no file");
    };
    let mut file = kept.into_file();
    assert_eq!(text(&mut file).unwrap(), "chosen");
    ultar_pick::rewrite(&file, b"edited").unwrap();
    assert_eq!(std::fs::read(w.dir.join("chosen.txt")).unwrap(), b"edited");
    // to save: a new file, write-only
    picker.ask(Purpose::Save, ultar_pick::save_start("new.txt"));
    let Some(Picked::Save(kept, name)) = answer(&picker) else {
        panic!("no file");
    };
    let mut file = kept.into_file();
    assert_eq!(name, "new.txt");
    ultar_pick::rewrite(&file, b"saved").unwrap();
    assert!(text(&mut file).is_err(), "write-only");
    assert_eq!(std::fs::read(w.dir.join("new.txt")).unwrap(), b"saved");
}

#[test]
fn cancelled_is_no_answer_and_a_refusal_is_a_failure() {
    let w = world("no");
    let picker = Picker::connect(Some(&w.dir.join("editor.sock")), "org.ultar.editor");
    picker.ask(Purpose::File, "files://refuse/".into());
    assert!(matches!(answer(&picker), Some(Picked::Failed)));
    picker.ask(Purpose::Folder, String::new());
    assert!(
        matches!(answer(&picker), Some(Picked::Failed)),
        "never a folder"
    );
    // an app without the bus right is told so
    let stranger = Picker::connect(Some(&w.dir.join("stranger.sock")), "org.ultar.x");
    stranger.ask(Purpose::File, String::new());
    assert!(matches!(answer(&stranger), Some(Picked::Failed)));
    // cancelled: the call ends and nothing arrives
    picker.ask(Purpose::File, "files://cancel/".into());
    picker.ask(Purpose::File, String::new());
    assert!(matches!(answer(&picker), Some(Picked::Open(..))));
    assert!(picker.take().is_none());
}

#[test]
fn a_caller_that_must_answer_hears_of_a_cancel() {
    let w = world("answered");
    let picker = Picker::connect(Some(&w.dir.join("editor.sock")), "org.ultar.editor");
    picker.ask_answered(Purpose::File, "files://cancel/".into());
    assert!(matches!(answer(&picker), Some(Picked::Failed)));
    // a chosen file arrives as with `ask`
    picker.ask_answered(Purpose::File, String::new());
    assert!(matches!(answer(&picker), Some(Picked::Open(..))));
    assert!(picker.take().is_none());
}
