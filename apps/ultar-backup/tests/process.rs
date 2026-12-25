//! The background program as the launcher starts it (`ultar-backup --service`), on a real bus with
//! the rules that ship: it adds a version once the drive is put in, reminds when it was away for
//! days, and one that is killed in the middle of a run leaves the versions as they were.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_backup::drive::Meter;
use ultar_backup::job::{now, Order};
use ultar_backup::places::Places;
use ultar_backup::plan::Plan;
use ultar_backup::secret::Secret;
use ultar_backup::store::Store;
use ultar_backup::vault::Vault;
use ultar_bus::messages::notify::{Post, PostReply};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy, TextArg};

const POLICY: &str = include_str!("../../../rootfs/etc/ultar/bus-policy.toml");
const WORDS: &str = "drei Birnen im Mai";
const DAY: i64 = 24 * 60 * 60;
const LIMIT: Duration = Duration::from_secs(120);

struct World {
    dir: PathBuf,
    volumed: Client,
    notes: Receiver<Post>,
    _clients: Vec<Client>,
    _broker: Broker,
}

/// What the person chose in Settings: every day.
fn setting(key: &str) -> Option<SettingValue> {
    match key {
        "backup.enabled" => Some(SettingValue::Flag(true)),
        "backup.schedule" => Some(SettingValue::Text("daily".into())),
        "backup.time" => Some(SettingValue::Text("21:00".into())),
        "backup.keep_versions" => Some(SettingValue::Integer(5)),
        _ => None,
    }
}

fn serve(settingsd: &Client, notifyd: &Client, told: Sender<Post>) {
    let settings = settingsd.register("settings").unwrap();
    std::thread::spawn(move || {
        settings.run(|request| {
            let key = request.decode::<Get>().unwrap().key;
            let _ = request.reply(&GetReply {
                value: setting(&key),
            });
        })
    });
    let notify = notifyd.register("notify").unwrap();
    std::thread::spawn(move || {
        notify.run(|request| {
            told.send(request.decode::<Post>().unwrap()).unwrap();
            let _ = request.reply(&PostReply { id: 1 });
        })
    });
}

impl World {
    fn new(name: &str) -> World {
        let dir = format!("ultar-backup-p-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        for area in ["areas/documents", "areas/removable/STICK", "bus", "data"] {
            std::fs::create_dir_all(dir.join(area)).unwrap();
        }
        std::fs::write(dir.join("areas/documents/Brief.txt"), "Guten Tag").unwrap();
        let names = [
            "system.settingsd",
            "system.volumed",
            "system.notifyd",
            "app.backup",
        ];
        let mut broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap());
        for name in names {
            let identity = FixedIdentity::new(Identity::new(name).unwrap());
            broker = broker.listen(&dir.join("bus").join(name), Arc::new(identity));
        }
        let broker = broker.start().unwrap();
        let client = |name: &str| {
            let socket = dir.join("bus").join(name);
            Client::connect(&socket, ClientOptions::named(name)).unwrap()
        };
        let (settingsd, volumed, notifyd) = (client(names[0]), client(names[1]), client(names[2]));
        let (told, notes) = channel();
        serve(&settingsd, &notifyd, told);
        World {
            dir,
            volumed,
            notes,
            _clients: vec![settingsd, notifyd],
            _broker: broker,
        }
    }

    fn store(&self) -> Store {
        Store(self.dir.join("data"))
    }

    fn places(&self) -> Places {
        Places::new(self.dir.join("areas"))
    }

    fn stick(&self) -> PathBuf {
        self.dir.join("areas/removable/STICK")
    }

    /// A backup of this device with one version, made `ago` seconds ago.
    fn made(&self, ago: i64) {
        let order = Order::Create {
            drive: self.stick(),
            called: "STICK".into(),
            passphrase: Secret::new(WORDS),
        };
        let meter = Arc::new(Meter::default());
        let done = order.run(&self.store(), &self.places(), &Plan::default(), meter);
        done.unwrap();
        self.aged(ago);
    }

    fn aged(&self, ago: i64) {
        let kept = self
            .store()
            .change(|k| k.last.as_mut().unwrap().time = now() - ago);
        kept.unwrap();
    }

    fn versions(&self) -> usize {
        let kept = self.store().read();
        let (dir, _) = self.places().backup(&kept.name).unwrap();
        let vault = Vault::open(&dir, kept.key.show(), Arc::default()).unwrap();
        vault.versions().unwrap().len()
    }

    /// The drive service says which drives there are.
    fn say(&self, there: bool) {
        let stick = Mounted {
            id: "sdb1".into(),
            name: "STICK".into(),
            uri: "file:///run/media/STICK".into(),
            kind: DriveKind::Usb,
            label: "STICK".into(),
            ..Mounted::default()
        };
        let state = VolumesState {
            mounted: there.then_some(stick).into_iter().collect(),
            ..VolumesState::default()
        };
        self.volumed.publish(&state).unwrap();
    }

    fn start(&self) -> Program {
        let program = Command::new(env!("CARGO_BIN_EXE_ultar-backup"))
            .args(["--service", "--bus"])
            .arg(self.dir.join("bus/app.backup"))
            .env("HOME", self.dir.join("data"))
            .env("ULTAR_AREAS", self.dir.join("areas"))
            .env_remove("ULTAR_BUS_SOCKET")
            .stdout(Stdio::null())
            .spawn();
        Program(program.unwrap())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn it_adds_a_version_when_the_drive_is_put_in_and_reminds_when_it_was_away() {
    let w = World::new("runs");
    w.made(5 * DAY);
    let away = w.dir.join("in der Tasche");
    std::fs::rename(w.stick(), &away).unwrap();
    w.say(false);
    let mut program = w.start();
    // five days without the drive: one notice, that names both
    let note = w.notes.recv_timeout(LIMIT).unwrap();
    assert_eq!(note.title.key, "desk.note.backup.overdue");
    assert_eq!(note.title.args, [TextArg::Number(5)]);
    let last = w.store().read().last.unwrap().time;
    // it comes back: nobody has to press anything
    std::fs::rename(&away, w.stick()).unwrap();
    w.say(true);
    until("a new version", || {
        w.store().read().last.unwrap().time > last
    });
    until("it is done", || !w.store().busy());
    assert_eq!(w.versions(), 2);
    assert!(w.notes.try_recv().is_err(), "no second notice");
    assert!(
        program.0.try_wait().unwrap().is_none(),
        "it goes on running"
    );
}

/// Bytes that do not compress and never come again: three packs of them, so a run is still in the
/// middle when the first one is on the drive.
fn noise(len: usize) -> Vec<u8> {
    let mut x = 88_172_645_463_325_252u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x.to_le_bytes()
    };
    (0..len / 8).flat_map(|_| next()).collect()
}

/// How many bytes lie on the drive.
fn size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let one = |e: std::fs::DirEntry| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    };
    entries.flatten().map(one).sum()
}

#[test]
fn killed_in_the_middle_of_a_run_it_leaves_the_versions_and_the_next_one_goes_through() {
    let w = World::new("killed");
    w.made(2 * DAY);
    let before = size(&w.stick());
    std::fs::write(w.dir.join("areas/documents/gross.bin"), noise(48_000_000)).unwrap();
    let program = w.start();
    until("it writes", || size(&w.stick()) > before + 1_000_000);
    drop(program);
    assert_eq!(w.versions(), 1, "no half version");
    assert_eq!(w.store().read().failed, None);
    let program = w.start();
    until("the next run", || w.store().read().last.unwrap().files == 2);
    until("it is done", || !w.store().busy());
    drop(program);
    assert_eq!(w.versions(), 2);
    let kept = w.store().read();
    let (dir, _) = w.places().backup(&kept.name).unwrap();
    let vault = Vault::open(&dir, kept.key.show(), Arc::default()).unwrap();
    assert_eq!(vault.check(), Ok(()));
}
