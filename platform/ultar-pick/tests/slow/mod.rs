//! A real broker with a launcher that takes its time for every answer of a save: what the
//! windows' tests save through (`mod slow;` by path in the apps' tests as well).
#![allow(dead_code)]

use std::fs::{File, OpenOptions};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{SaveBegin, SaveBeginReply, SaveEnd, SaveEndReply};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_pick::Kept;

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.save_begin"]

[[rule]]
identity = "app.editor"
call     = ["launcher.save_begin", "launcher.save_end"]
pass_fd  = ["launcher.save_begin"]
"#;

/// How long the launcher takes for each answer.
pub const SLOW: Duration = Duration::from_millis(400);

pub struct World {
    pub dir: PathBuf,
    _launcher: Client,
    _broker: Broker,
    /// The launcher moves the copy but answers an error (as if the answer was lost).
    pub lose: Arc<AtomicBool>,
    /// The launcher does not answer until this is taken back.
    pub hold: Arc<AtomicBool>,
}

impl World {
    /// A folder with `doc.txt` ("old") and the launcher behind it.
    pub fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-saves-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.txt"), b"old").unwrap();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
            .listen(&dir.join("editor.sock"), fixed("app.editor"))
            .start()
            .unwrap();
        let named = ClientOptions::named("launcher");
        let launcher = Client::connect(&dir.join("launcher.sock"), named).unwrap();
        let endpoint = launcher.register("launcher").unwrap();
        let (lose, hold) = <(Arc<AtomicBool>, Arc<AtomicBool>)>::default();
        let (files, lost, last) = (dir.clone(), lose.clone(), AtomicU64::new(0));
        let held = hold.clone();
        std::thread::spawn(move || {
            endpoint.run(|request| {
                std::thread::sleep(SLOW);
                while held.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                if request.method().ends_with("save_begin") {
                    let _ = request.decode::<SaveBegin>().unwrap();
                    let ticket = last.fetch_add(1, Ordering::Relaxed) + 1;
                    let copy = OpenOptions::new()
                        .read(true)
                        .write(true)
                        .create_new(true)
                        .open(files.join(format!(".{ticket}")))
                        .unwrap();
                    let _ = request.reply_with_fds(&SaveBeginReply { ticket }, &[copy.as_fd()]);
                    return;
                }
                let end = request.decode::<SaveEnd>().unwrap();
                let copy = files.join(format!(".{}", end.ticket));
                if end.keep {
                    std::fs::rename(copy, files.join("doc.txt")).unwrap();
                } else {
                    std::fs::remove_file(copy).unwrap();
                }
                if lost.load(Ordering::Relaxed) {
                    let _ = request.fail(ErrorCode::Service(1));
                } else {
                    let _ = request.reply(&SaveEndReply { saved: end.keep });
                }
            })
        });
        World {
            dir,
            _launcher: launcher,
            _broker: broker,
            lose,
            hold,
        }
    }

    /// The one file this launcher saves into.
    pub fn file(&self) -> PathBuf {
        self.dir.join("doc.txt")
    }

    /// That file as it is handed over to edit.
    pub fn kept(&self) -> Kept {
        let named = ClientOptions::named("org.ultar.editor");
        let bus = Client::connect(&self.dir.join("editor.sock"), named).unwrap();
        Kept::new(open(&self.file()), Some(bus))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn open(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}
