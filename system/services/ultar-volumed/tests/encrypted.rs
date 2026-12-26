//! Encrypted drives over the real bus (OFFEN-PLAN 9.9b, 9.6a): the real `ultar-volumed`, a
//! stand-in for the system dialog that types passwords, and a prepared kernel tree. A stick
//! that is put in is asked for once and the kernel gets its key – not the password; a wrong
//! password is asked again; a partition of another system only when it is wanted; formatting
//! with a password makes a volume that only the new password opens.

use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::notify::{Post, PostReply};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::volumes::{DriveKind, FileSystem, Format, FormatOutcome, VolumesState};
use ultar_bus::messages::volumes_crypt::{
    AskDrivePassword, DrivePassword, DriveSecret, Unlock, UnlockOutcome,
};
use ultar_bus::{Client, TypedSubscription};
use ultar_luks::{Params, DATA_OFFSET};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};
use ultar_volumed::crypt::Sealed;
use ultar_volumed::format::erase_and_format;

const POLICY: &str = r#"
[[rule]]
identity = "system.volumed"
register = ["volumes"]
publish = ["volumes.state"]
subscribe = ["session.state", "account.users", "settings.changed", "notify.invoked"]
call = ["settings.get", "notify.post", "notify.dismiss", "notify.take_invoked", "sysdialog.drive_password"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "system.shell"
register = ["sysdialog", "notify"]
call = ["volumes.unlock", "volumes.format"]
subscribe = ["volumes.state"]
"#;

const PASSWORD: &str = "Sommer in حلب 2026";
/// The kernel's list is a plain file here, and an order overwrites how it begins: a first line
/// this long takes the orders, so that the list below it stays, as with the kernel.
const ORDERS: usize = 240;

/// One running service: the kernel tree, the dialog's answers and what it was asked.
struct Bench {
    root: PathBuf,
    shell: Client,
    states: TypedSubscription<VolumesState>,
    answers: Arc<Mutex<VecDeque<Option<&'static str>>>>,
    asked: Arc<Mutex<Vec<AskDrivePassword>>>,
    /// The person is still typing.
    types_long: Arc<AtomicBool>,
    posts: Arc<Mutex<Vec<String>>>,
    _daemon: Daemon,
    _world: World,
}

/// What is told to the person from now on.
fn posted(world: &World) -> Arc<Mutex<Vec<String>>> {
    let posts: Arc<Mutex<Vec<String>>> = Arc::default();
    let p = posts.clone();
    world.serve("system.shell", "notify", move |request| {
        if let Ok(post) = request.decode::<Post>() {
            let said = format!("{:?}", post.body);
            // (not that the disk of the testing machine is nearly full)
            p.lock()
                .unwrap()
                .extend((!said.contains("low_space")).then_some(said));
            let _ = request.reply(&PostReply { id: 1 });
        }
    });
    posts
}

impl Bench {
    fn new(tag: &str) -> Bench {
        let world = World::new(tag, POLICY, &["system.volumed", "system.shell"]);
        let (root, media) = (world.subdir("root"), world.subdir("media"));
        for dir in ["proc", "sys/kernel/ultar", "dev/ultar/wechsel"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("proc/mounts"), "").unwrap();
        std::fs::write(root.join("sys/kernel/ultar/laufwerke"), "").unwrap();
        let answers: Arc<Mutex<VecDeque<Option<&'static str>>>> = Arc::default();
        let asked: Arc<Mutex<Vec<AskDrivePassword>>> = Arc::default();
        let types_long: Arc<AtomicBool> = Arc::default();
        let (a, q, long) = (answers.clone(), asked.clone(), types_long.clone());
        world.serve("system.shell", "sysdialog", move |request| {
            let Ok(ask) = request.decode::<AskDrivePassword>() else {
                return;
            };
            q.lock().unwrap().push(ask);
            while long.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let typed = a.lock().unwrap().pop_front().flatten();
            let password = typed.map(|t| Secret::new(t.to_owned()));
            let _ = request.reply(&DrivePassword { password });
        });
        let posts = posted(&world);
        let daemon = world.spawn(
            env!("CARGO_BIN_EXE_ultar-volumed"),
            "system.volumed",
            &[
                "--root",
                root.to_str().unwrap(),
                "--media",
                media.to_str().unwrap(),
            ],
        );
        let shell = world.client("system.shell");
        let states = shell.subscribe::<VolumesState>().unwrap();
        let front = SessionState {
            user: Some("amal".into()),
            signed_in: vec!["amal".into()],
        };
        world.client("system.sessiond").publish(&front).unwrap();
        let bench = Bench {
            root,
            shell,
            states,
            answers,
            asked,
            types_long,
            posts,
            _daemon: daemon,
            _world: world,
        };
        bench.until("the first look", |s| s.mounted.is_empty());
        bench
    }

    /// The first state that `ok` accepts.
    fn until(&self, what: &str, ok: impl Fn(&VolumesState) -> bool) -> VolumesState {
        let end = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < end {
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(500)) {
                if ok(&state) {
                    return state;
                }
            }
        }
        panic!("no such volumes.state: {what}");
    }

    fn list(&self) -> PathBuf {
        self.root.join("sys/kernel/ultar/laufwerke")
    }

    /// The kernel lists this from now on; the order before is forgotten.
    fn lists(&self, line: &str) {
        let new = self.root.join("laufwerke.neu");
        std::fs::write(&new, format!("{}\n{line}", ".".repeat(ORDERS))).unwrap();
        std::fs::rename(new, self.list()).unwrap();
    }

    /// The last order the kernel got.
    fn said(&self) -> String {
        let text = std::fs::read_to_string(self.list()).unwrap_or_default();
        let first = text.lines().next().unwrap_or_default();
        first.trim_end_matches('.').to_owned()
    }

    /// Puts in an encrypted partition of 32 MiB whose password is [`PASSWORD`]; its key.
    fn put_in(&self, name: &str, mode: &str) -> Vec<u8> {
        let made = ultar_luks::format(PASSWORD.as_bytes(), &Params::TEST).unwrap();
        let mut bytes = made.metadata;
        bytes.resize(32 << 20, 0x5A);
        std::fs::write(self.node(name), &bytes).unwrap();
        self.lists(&format!("{name} {} luks2 zu {mode}\n", bytes.len()));
        made.key.to_vec()
    }

    /// The same with an ext4 called `label` in it.
    fn put_in_named(&self, name: &str, label: &str) -> Vec<u8> {
        let mut how = File::options();
        how.read(true).write(true).create(true).truncate(true);
        let mut drive = how.open(self.node(name)).unwrap();
        let size = 32 << 20;
        drive.set_len(size).unwrap();
        let mut sealed = Sealed::new(&mut drive, size, PASSWORD, &Params::TEST).unwrap();
        let (size, fs) = (sealed.size(), FileSystem::Ext4);
        erase_and_format(&mut sealed, size, label, false, fs, &mut |_| {}).unwrap();
        let key = sealed.finish().unwrap();
        self.lists(&format!("{name} {} luks2 zu rw\n", 32 << 20));
        key.to_vec()
    }

    fn node(&self, name: &str) -> PathBuf {
        self.root.join("dev/ultar/wechsel").join(name)
    }

    /// The order the kernel got (`auf <name> <offset> <block> <key>`), within `time`.
    fn order(&self, time: Duration) -> Option<(String, u64, u32, Vec<u8>)> {
        let mut said = String::new();
        wait_until(time, || {
            said = self.said();
            said.starts_with("auf ") && said.len() > 128
        });
        let words: Vec<&str> = said.strip_prefix("auf ")?.split_whitespace().collect();
        let byte = |i: usize| u8::from_str_radix(&words[3][i..i + 2], 16).unwrap();
        let key = (0..128).step_by(2).map(byte).collect();
        let (offset, block) = (words[1].parse().unwrap(), words[2].parse().unwrap());
        Some((words[0].to_owned(), offset, block, key))
    }

    /// The kernel opened `name`: it is on its list and mounted.
    fn opened(&self, name: &str, mode: &str) {
        self.lists(&format!("{name} 33554432 luks2 offen {mode}\n"));
        let mount = format!("ultar /media/{name} vfat {mode} 0 0\n");
        std::fs::write(self.root.join("proc/mounts"), mount).unwrap();
    }

    /// What the person will type next (`None`: cancel).
    fn types(&self, answer: Option<&'static str>) {
        self.answers.lock().unwrap().push_back(answer);
    }

    fn purposes(&self) -> Vec<DriveSecret> {
        let asked = self.asked.lock().unwrap();
        asked.iter().map(|a| a.purpose).collect()
    }

    fn unlock(&self, id: &str) -> UnlockOutcome {
        let ask = Unlock { id: id.into() };
        self.shell.call(&ask, WAIT).unwrap().outcome
    }
}

/// Everything in the image as the volume's key shows it.
fn decrypted(node: &Path, password: &str) -> Option<Vec<u8>> {
    let file = File::open(node).unwrap();
    let mut read = |at: u64, buf: &mut [u8]| Ok(file.read_exact_at(buf, at)?);
    let volume = ultar_luks::open_drive(&mut read, password.as_bytes()).ok()?;
    let mut data = std::fs::read(node).unwrap().split_off(DATA_OFFSET as usize);
    ultar_luks::Sectors::of(&volume.key)
        .unwrap()
        .decrypt_blocks(0, u64::from(volume.block), &mut data);
    Some(data)
}

#[test]
fn a_stick_put_in_is_asked_for_and_the_kernel_gets_its_key() {
    let b = Bench::new("volcrypt");
    let words = [Some("falsch"), Some(PASSWORD)];
    b.answers.lock().unwrap().extend(words);
    let key = b.put_in_named("usb0-2048", "Reise");
    let closed = b.until("closed", |s| !s.encrypted.is_empty());
    assert!(closed.mounted.is_empty() && !closed.encrypted[0].open);
    let order = b.order(WAIT).expect("the kernel gets the key");
    assert_eq!(order, ("usb0-2048".into(), DATA_OFFSET, 512, key));
    assert_eq!(b.purposes(), [DriveSecret::Open, DriveSecret::Again]);
    let first = b.asked.lock().unwrap()[0].clone();
    assert_eq!((first.kind, first.size_bytes), (DriveKind::Usb, 32 << 20));
    b.opened("usb0-2048", "rw");
    let open = b.until("open", |s| s.encrypted.first().is_some_and(|e| e.open));
    assert_eq!(open.mounted[0].id, open.encrypted[0].id);
    // its label came out with the key: the kernel's node shows only encrypted bytes
    assert_eq!(open.mounted[0].label, "Reise");
    // open: there is nothing to unlock
    assert_eq!(b.unlock("kern:usb0-2048"), UnlockOutcome::Unknown);
    assert_eq!(
        *b.posts.lock().unwrap(),
        [""; 0],
        "it opened: nothing to say"
    );
}

/// OFFEN-PLAN 1.6: what one person opened with their password is open for nobody else. It is
/// closed when they leave, and what is open when somebody comes is closed as well; the next
/// person is not asked for it by itself, and may open it with its password.
#[test]
fn a_drive_one_person_opened_is_closed_when_they_leave() {
    let b = Bench::new("volcryptwechsel");
    b.types(Some(PASSWORD));
    b.put_in("usb0-2048", "rw");
    b.order(WAIT).expect("the kernel gets the key");
    b.opened("usb0-2048", "rw");
    b.until("open", |s| s.encrypted.first().is_some_and(|e| e.open));
    // nothing happens while she is there
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(b.said(), "");
    // she leaves; whoever comes finds nothing open, whatever the kernel did with the first order
    b._world.person_in_front(None);
    assert!(wait_until(WAIT, || b.said() == "zu usb0-2048"));
    b.opened("usb0-2048", "rw");
    b._world.person_in_front(Some("omar"));
    assert!(wait_until(WAIT, || b.said() == "zu usb0-2048"));
    std::fs::write(b.root.join("proc/mounts"), "").unwrap();
    b.lists("usb0-2048 33554432 luks2 zu rw\n");
    let his = b.until("closed for him", |s| {
        s.encrypted.first().is_some_and(|e| !e.open)
    });
    assert!(his.mounted.is_empty());
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(b.purposes().len(), 1, "he is not asked by itself");
    b.types(Some(PASSWORD));
    assert_eq!(b.unlock("kern:usb0-2048"), UnlockOutcome::Asked);
    b.order(WAIT).expect("open for him, with its password");
}

#[test]
fn a_partition_of_another_system_opens_only_when_it_is_wanted() {
    let b = Bench::new("volcryptfest");
    let key = b.put_in("nvme0n1-4096", "ro");
    let state = b.until("closed", |s| !s.encrypted.is_empty());
    assert!(state.encrypted[0].internal);
    std::thread::sleep(Duration::from_secs(3));
    assert!(b.purposes().is_empty(), "nobody asked for it");
    // cancelled: it stays closed, and may be wanted again
    b.types(None);
    assert_eq!(b.unlock("kern:nvme0n1-4096"), UnlockOutcome::Asked);
    assert_eq!(b.order(Duration::from_secs(2)), None);
    b.types(Some(PASSWORD));
    assert_eq!(b.unlock("kern:nvme0n1-4096"), UnlockOutcome::Asked);
    assert_eq!(b.order(WAIT).unwrap().3, key);
    for id in ["kern:usb9-0", "kern:", "nvme0n1-4096", "kern:../x"] {
        assert_eq!(b.unlock(id), UnlockOutcome::Unknown, "{id}");
    }
}

#[test]
fn what_does_not_open_is_said() {
    let b = Bench::new("volcryptwarum");
    b.put_in("usb0-2048", "rw");
    // a header with a cipher this system does not know
    let node = File::options()
        .read(true)
        .write(true)
        .open(b.node("usb0-2048"))
        .unwrap();
    node.write_all_at(&[0u8; 32 << 10], 0).unwrap();
    b.types(Some(PASSWORD));
    let said = |b: &Bench| b.posts.lock().unwrap().join(" ");
    assert!(wait_until(WAIT, || said(&b).contains("volumed.unlock.")));
    assert!(
        said(&b).contains("volumed.unlock.unsupported"),
        "{}",
        said(&b)
    );
    // five wrong passwords end it
    b.put_in("usb0-2048", "rw");
    b.answers.lock().unwrap().extend([Some("falsch"); 6]);
    assert_eq!(b.unlock("kern:usb0-2048"), UnlockOutcome::Asked);
    assert!(wait_until(WAIT, || {
        said(&b).contains("volumed.unlock.password")
    }));
    assert_eq!(b.answers.lock().unwrap().len(), 1);
}

#[test]
fn a_new_password_makes_a_volume_only_it_opens() {
    let b = Bench::new("volcryptneu");
    b.types(None);
    b.put_in("usb0-2048", "rw");
    b.until("closed", |s| !s.encrypted.is_empty());
    assert!(wait_until(WAIT, || b.purposes().len() == 1));
    let old = std::fs::read(b.node("usb0-2048")).unwrap();
    let ask = Format {
        id: "kern:usb0-2048".into(),
        label: "Reise".into(),
        wipe: false,
        fs: FileSystem::ExFat,
        encrypt: true,
    };
    let format = || b.shell.call(&ask, WAIT).unwrap().outcome;
    // cancelled at the password: nothing was touched
    b.types(None);
    assert!(wait_until(WAIT, || format() == FormatOutcome::Started));
    assert!(wait_until(WAIT, || b.purposes().len() == 2));
    std::thread::sleep(Duration::from_millis(500));
    assert!(std::fs::read(b.node("usb0-2048")).unwrap() == old);
    // with a password: the kernel gets the new key, the old password opens nothing
    b.types(Some("ein neues Kennwort"));
    assert!(wait_until(WAIT, || format() == FormatOutcome::Started));
    let order = b.order(Duration::from_secs(120)).expect("the new key");
    assert_eq!((order.1, order.2), (DATA_OFFSET, 512));
    let last = b.asked.lock().unwrap().last().unwrap().clone();
    assert_eq!(
        (last.drive.as_str(), last.purpose),
        ("Reise", DriveSecret::New)
    );
    let node = b.node("usb0-2048");
    assert!(decrypted(&node, PASSWORD).is_none(), "the old key is gone");
    let data = decrypted(&node, "ein neues Kennwort").expect("the new one opens it");
    assert_eq!(&data[3..11], b"EXFAT   ");
    assert!(wait_until(WAIT, || !b.posts.lock().unwrap().is_empty()));
    let said = b.posts.lock().unwrap().join(" ");
    assert!(said.contains("volumed.format.done"), "{said}");
    b.opened("usb0-2048", "rw");
    let open = b.until("open", |s| s.encrypted.first().is_some_and(|e| e.open));
    assert_eq!(open.mounted[0].label, "Reise", "as the person named it");
}

/// While the person types the new password the stick is pulled and another one is put in, which
/// gets the same name: it is not touched, also when it looks just like the first one.
#[test]
fn another_stick_put_in_during_the_question_is_not_formatted() {
    let b = Bench::new("volcryptanderer");
    b.types(None);
    b.put_in("usb0-2048", "rw");
    b.until("closed", |s| !s.encrypted.is_empty());
    assert!(wait_until(WAIT, || b.purposes().len() == 1));
    let node = b.node("usb0-2048");
    let ask = Format {
        id: "kern:usb0-2048".into(),
        label: "Reise".into(),
        encrypt: true,
        ..Format::default()
    };
    for (round, alike) in [false, true].into_iter().enumerate() {
        b.put_in("usb0-2048", "rw");
        let before = b.purposes().len();
        b.types_long.store(true, Ordering::SeqCst);
        b.types(Some("ein neues Kennwort"));
        assert!(wait_until(WAIT, || {
            b.shell.call(&ask, WAIT).unwrap().outcome == FormatOutcome::Started
        }));
        assert!(wait_until(WAIT, || b.purposes().len() > before));
        if alike {
            b.lists("");
            std::thread::sleep(Duration::from_secs(5));
        }
        let other = vec![0xA7; if alike { 32 << 20 } else { 48 << 20 }];
        std::fs::write(&node, &other).unwrap();
        b.lists(&format!("usb0-2048 {} luks2 zu rw\n", other.len()));
        // (the service knows of it when the person is done)
        std::thread::sleep(Duration::from_secs(5));
        b.types_long.store(false, Ordering::SeqCst);
        assert!(wait_until(WAIT, || b.posts.lock().unwrap().len() > round));
        let said = b.posts.lock().unwrap().join(" ");
        assert!(!said.contains("volumed.format.done"), "{said}");
        assert!(std::fs::read(&node).unwrap() == other, "alike {alike}");
    }
}
