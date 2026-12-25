//! A running drive service with disks that are image files, a stand-in for the system dialog, and
//! the machine's own tools as judges.

use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::notify::{Post, PostReply};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::sysdialog::grant::now_ms;
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DrivePassword};
use ultar_bus::messages::volumes_disks::{
    ChangeDisk, ChangeOutcome, Disk, DiskChange, Disks, WorkState,
};
use ultar_bus::{Client, IncomingRequest, TypedSubscription};
use ultar_svckit::testkit::{Daemon, World, WAIT};
use ultar_volumed::growth::size_of;
use ultar_volumed::table::{self, Table};

const POLICY: &str = r#"
[[rule]]
identity = "system.volumed"
register = ["volumes"]
publish = ["volumes.state"]
subscribe = ["session.state", "account.users", "settings.changed", "notify.invoked"]
call = ["settings.get", "notify.post", "notify.dismiss", "notify.take_invoked",
        "sysdialog.drive_password", "sysdialog.authenticate"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "system.shell"
register = ["sysdialog", "notify"]
subscribe = ["volumes.state"]

[[rule]]
identity = "app.disks"
call = ["volumes.disks", "volumes.disk_change"]
"#;

/// What the administrator does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Types the password.
    Yes,
    /// Types it after two seconds.
    Late,
    /// Cancels.
    No,
    /// The dialog's grant is for another disk.
    ForAnotherDisk,
    /// The grant is from before the question.
    Old,
    /// The grant was used before.
    Again,
}

/// The stand-in for the system dialog.
struct Dialog {
    answer: Answer,
    /// What the last question showed: its key, its values.
    asked: Vec<String>,
    words: VecDeque<String>,
    /// Happens while the administrator thinks.
    meanwhile: Option<Box<dyn FnOnce() + Send>>,
    used: u8,
}

impl Dialog {
    fn reply(&mut self, ask: &Authenticate) -> AuthenticateReply {
        let subject = ask.subject.clone().unwrap();
        assert_eq!(
            ask.app_name, "app.disks",
            "the frame names the app that wants it"
        );
        self.asked = vec![subject.tool.clone()];
        let values = subject.args.iter().map(|(_, value)| value);
        self.asked.extend(values.cloned());
        if let Some(happens) = self.meanwhile.take() {
            happens();
        }
        let (nonce, now) = ([self.used; 16], now_ms());
        let yes = AuthResult::Authorized;
        match self.answer {
            Answer::No => AuthenticateReply::plain(AuthResult::Cancelled),
            Answer::ForAnotherDisk => {
                let mut other = ask.clone();
                other.subject = Some(ActionSubject::new(&subject.tool, &[("disk", "x")]));
                AuthenticateReply::to(&other, yes, nonce, now)
            }
            Answer::Old => AuthenticateReply::to(ask, yes, nonce, now - 30_000),
            Answer::Again => AuthenticateReply::to(ask, yes, nonce, now),
            Answer::Yes | Answer::Late => {
                if self.answer == Answer::Late {
                    std::thread::sleep(Duration::from_secs(2));
                }
                self.used += 1;
                AuthenticateReply::to(ask, yes, [self.used; 16], now)
            }
        }
    }

    fn serve(&mut self, request: IncomingRequest) {
        if let Ok(ask) = request.decode::<Authenticate>() {
            let _ = request.reply(&self.reply(&ask));
        } else if request.decode::<AskDrivePassword>().is_ok() {
            let password = self.words.pop_front().map(Secret::new);
            let _ = request.reply(&DrivePassword { password });
        }
    }
}

/// One running service.
pub struct Bench {
    /// The kernel tree.
    pub root: PathBuf,
    app: Client,
    _shell: Client,
    states: TypedSubscription<VolumesState>,
    dialog: Arc<Mutex<Dialog>>,
    posts: Arc<Mutex<Vec<String>>>,
    _daemon: Daemon,
    _world: World,
}

impl Bench {
    /// The service with nobody's disks yet, and amal in front.
    pub fn new(tag: &str) -> Bench {
        let names = ["system.volumed", "system.shell", "app.disks"];
        let world = World::new(tag, POLICY, &names);
        let (root, media) = (world.subdir("root"), world.subdir("media"));
        for dir in ["proc", "sys/kernel/ultar", "dev/ultar/platte"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "proc/mounts",
            "sys/kernel/ultar/laufwerke",
            "sys/kernel/ultar/platten",
        ] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let dialog = Arc::new(Mutex::new(Dialog {
            answer: Answer::Yes,
            asked: Vec::new(),
            words: VecDeque::new(),
            meanwhile: None,
            used: 0,
        }));
        let d = dialog.clone();
        world.serve("system.shell", "sysdialog", move |request| {
            d.lock().unwrap().serve(request);
        });
        let posts: Arc<Mutex<Vec<String>>> = Arc::default();
        let p = posts.clone();
        world.serve("system.shell", "notify", move |request| {
            if let Ok(post) = request.decode::<Post>() {
                // (that the disk of the testing machine is nearly full is not of interest here)
                if !post.title.key.contains("low_space") {
                    p.lock().unwrap().push(post.title.key.clone());
                }
                let _ = request.reply(&PostReply { id: 1 });
            }
        });
        let (at, below) = (root.to_str().unwrap(), media.to_str().unwrap());
        let args = ["--root", at, "--media", below];
        let program = env!("CARGO_BIN_EXE_ultar-volumed");
        let daemon = world.spawn(program, "system.volumed", &args);
        let shell = world.client("system.shell");
        let states = shell.subscribe().unwrap();
        let front = SessionState {
            user: Some("amal".into()),
            signed_in: vec!["amal".into()],
        };
        world.client("system.sessiond").publish(&front).unwrap();
        let bench = Bench {
            root,
            app: world.client("app.disks"),
            _shell: shell,
            states,
            dialog,
            posts,
            _daemon: daemon,
            _world: world,
        };
        bench.until(|_| true);
        bench
    }

    /// The first state that `ok` accepts.
    fn until(&self, ok: impl Fn(&VolumesState) -> bool) -> VolumesState {
        let end = std::time::Instant::now() + WAIT * 4;
        while std::time::Instant::now() < end {
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(500)) {
                if ok(&state) {
                    return state;
                }
            }
        }
        panic!("no such volumes.state");
    }

    /// The kernel lists these disks: name, bytes, how and whose.
    pub fn list(&self, disks: &[(&str, u64, &str)]) {
        let line =
            |(name, bytes, how): &(&str, u64, &str)| format!("platte {name} {bytes} 512 {how}\n");
        let text: String = disks.iter().map(line).collect();
        std::fs::write(self.root.join("sys/kernel/ultar/platten"), text).unwrap();
    }

    /// Puts in empty disks.
    pub fn put_in(&self, disks: &[(&str, u64, &str)]) {
        for (name, bytes, _) in disks {
            let file = File::create(self.node(name)).unwrap();
            file.set_len(*bytes).unwrap();
        }
        self.list(disks);
    }

    fn node(&self, name: &str) -> PathBuf {
        self.root.join("dev/ultar/platte").join(name)
    }

    /// The image of the disk `name`.
    pub fn image(&self, name: &str) -> File {
        let mut how = File::options();
        how.read(true).write(true).open(self.node(name)).unwrap()
    }

    /// Every byte of it.
    pub fn bytes(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.node(name)).unwrap()
    }

    /// The disk as the service shows it.
    pub fn disk(&self, name: &str) -> Disk {
        let all = self.app.call(&Disks {}, WAIT).unwrap().disks;
        all.into_iter().find(|d| d.id == name).unwrap()
    }

    /// Asks for a change.
    pub fn change(&self, disk: &str, what: DiskChange) -> ChangeOutcome {
        let disk = disk.to_owned();
        let ask = ChangeDisk { disk, what };
        self.app.call(&ask, WAIT).unwrap().outcome
    }

    /// How the change that was asked for ends.
    pub fn end(&self) -> WorkState {
        let ended = |s: &VolumesState| {
            let state = s.work.as_ref().map(|w| w.state);
            !matches!(
                state,
                None | Some(WorkState::Asking | WorkState::Running(_))
            )
        };
        self.until(ended).work.unwrap().state
    }

    /// Asks for a change that is taken; the administrator is being asked when this returns.
    pub fn begin(&self, disk: &str, what: DiskChange) {
        // (what is left of the states before belongs to the last change)
        let soon = Duration::from_millis(1);
        while self.states.recv_timeout(soon).is_ok() {}
        assert_eq!(
            self.change(disk, what.clone()),
            ChangeOutcome::Asked,
            "{what:?}"
        );
        self.until(|s| {
            let work = s.work.as_ref();
            work.is_some_and(|w| w.what == what && w.state == WorkState::Asking)
        });
    }

    /// Asks for a change that is taken, and waits for its end.
    pub fn done(&self, disk: &str, what: DiskChange) -> WorkState {
        self.begin(disk, what);
        self.end()
    }

    /// What the administrator does from now on.
    pub fn answers(&self, answer: Answer) {
        self.dialog.lock().unwrap().answer = answer;
    }

    /// What happens while the administrator thinks about the next question.
    pub fn meanwhile(&self, what: impl FnOnce() + Send + 'static) {
        self.dialog.lock().unwrap().meanwhile = Some(Box::new(what));
    }

    /// The password the person types next for a new encrypted partition.
    pub fn types(&self, words: &str) {
        let mut dialog = self.dialog.lock().unwrap();
        dialog.words.push_back(words.to_owned());
    }

    /// The key and the values of the last question.
    pub fn asked(&self) -> Vec<String> {
        self.dialog.lock().unwrap().asked.clone()
    }

    /// The titles of the notifications so far.
    pub fn posts(&self) -> String {
        std::thread::sleep(Duration::from_millis(300));
        self.posts.lock().unwrap().join(" ")
    }

    /// `sgdisk -v` finds nothing wrong with the disk's table.
    pub fn verified(&self, disk: &str) {
        let mut sgdisk = Command::new("sgdisk");
        let Ok(out) = sgdisk.arg("-v").arg(self.node(disk)).output() else {
            eprintln!("note: sgdisk not on this machine – that check is skipped");
            return;
        };
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("No problems found"), "{said}");
    }

    /// The bytes of a partition as a file of their own.
    fn taken_out(&self, disk: &str, (start, size): (u64, u64)) -> PathBuf {
        let path = self.root.join(format!("{disk}-{start}.img"));
        let to = File::create(&path).unwrap();
        to.set_len(size).unwrap();
        let from = self.image(disk);
        let mut piece = vec![0; 1 << 20];
        for at in (0..size).step_by(1 << 20) {
            from.read_exact_at(&mut piece, start + at).unwrap();
            if piece.iter().any(|b| *b != 0) {
                to.write_all_at(&piece, at).unwrap();
            }
        }
        path
    }

    /// The machine's `tool` finds nothing wrong with the file system of a partition.
    pub fn checked(&self, disk: &str, place: (u64, u64), tool: &str, args: &[&str]) {
        let image = self.taken_out(disk, place);
        let out = Command::new(tool).args(args).arg(&image).output();
        std::fs::remove_file(&image).unwrap();
        let Ok(out) = out else {
            eprintln!("note: {tool} not on this machine – that check is skipped");
            return;
        };
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{tool}: {said}");
    }

    /// The size of the ext4 file system in the partition that begins at `start`.
    pub fn file_system(&self, disk: &str, start: u64) -> Option<u64> {
        let mut head = [0; 4096];
        self.image(disk).read_exact_at(&mut head, start).unwrap();
        size_of(&head)
    }

    /// Whether `words` open the encrypted partition at `place`.
    pub fn opens(&self, disk: &str, (start, _): (u64, u64), words: &str) -> bool {
        let image = self.image(disk);
        let mut read = |at: u64, buf: &mut [u8]| Ok(image.read_exact_at(buf, start + at)?);
        ultar_luks::open_drive(&mut read, words.as_bytes()).is_ok()
    }

    /// Lets the partition at `start` have `size` bytes, in the table only.
    pub fn enlarge(&self, disk: &str, start: u64, size: u64) {
        let mut image = self.image(disk);
        let sectors = image.metadata().unwrap().len() / 512;
        let Table::Gpt(mut gpt) = table::read(&image, 512, sectors, None) else {
            panic!("no table");
        };
        gpt.grow(start / 512, size / 512).unwrap();
        table::apply(&mut image, &gpt.steps(false)).unwrap();
    }
}
