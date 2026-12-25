//! The backup on real drives of the Ultar kernel (`tools/kern-test/sicherung.sh`): the app's own
//! orders, without its window.
//!
//! `sicherungstest alles <drive> <work>`: a backup, a second version, the first one brought back
//! byte for byte and with its dates, the whole checked, damage noticed – and all of it without
//! reading the drive over and over ([`MOST_READ`]).
//! `sicherungstest immerzu <drive> <work>`: one version after the other until the machine stops.
//! `sicherungstest danach <drive> <work> <versions>`: the passphrase opens what is there, no
//! version is lost or half, and the next run goes through.
//!
//! Where the kernel tells what was read and how its memory lies, the gate says ([`COUNTER`],
//! [`MEMORY`]).

use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_backup::drive::Meter;
use ultar_backup::job::{Order, Outcome};
use ultar_backup::places::Places;
use ultar_backup::plan::Plan;
use ultar_backup::secret::Secret;
use ultar_backup::store::Store;
use ultar_backup::vault::{found, Fault, Version};

const WORDS: &str = "drei Birnen im Mai";
/// The variable with the file that counts what this program has read from drives.
const COUNTER: &str = "ULTAR_READ_COUNTER";
/// The variable with the file about the kernel's memory.
const MEMORY: &str = "ULTAR_KERNEL_MEMORY";
/// Most that `alles` reads, as a multiple of the backup: brought back, checked, read to be damaged
/// and checked again make four, the folders on the way to every file the rest (4.4 on FAT, 5.9 on
/// exFAT, 25.12.2026).
const MOST_READ: u64 = 7;

fn fail(what: &str) -> ! {
    println!("SICHERUNG: FAIL {what}");
    memory();
    exit(1);
}

/// Tells how often the kernel refused memory (for 1, 2, 4 … pages), and in what pieces the free one
/// lies.
fn memory() {
    let file = std::env::var(MEMORY).unwrap_or_default();
    let groups = std::fs::read_to_string(file).unwrap_or_default();
    for line in groups.lines() {
        if line.starts_with("abgelehnt") || line.starts_with("freie-bloecke") {
            println!("SICHERUNG: {line}");
        }
    }
}

/// Bytes this program has read from drives so far, as the kernel counts them.
fn read_so_far() -> u64 {
    let file = need(std::env::var(COUNTER), COUNTER);
    let io = need(std::fs::read_to_string(&file), &file);
    let line = io.lines().find_map(|l| l.strip_prefix("read_bytes: "));
    line.and_then(|n| n.trim().parse().ok())
        .unwrap_or_else(|| fail("the counter has no read_bytes"))
}

/// Tells what the step that ends now made the kernel read, `so_far` before it.
fn step(what: &str, so_far: &mut u64) {
    let now = read_so_far();
    println!("SICHERUNG: {what}: {} KB read", (now - *so_far) >> 10);
    *so_far = now;
}

/// Goes on with what worked, or says what did not.
fn need<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|e| fail(&format!("{what}: {e:?}")))
}

/// The device: the app's data and the areas below `work`, and the drive.
struct Device {
    work: PathBuf,
    drive: PathBuf,
}

impl Device {
    fn new(drive: &str, work: &str) -> Device {
        let (work, drive) = (PathBuf::from(work), PathBuf::from(drive));
        let _ = std::fs::remove_dir_all(&work);
        for dir in ["data", "areas/documents/Ordner"] {
            need(std::fs::create_dir_all(work.join(dir)), dir);
        }
        Device { work, drive }
    }

    fn documents(&self) -> PathBuf {
        self.work.join("areas/documents")
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        need(std::fs::write(self.documents().join(name), bytes), name);
    }

    fn order(&self, order: Order) -> Result<Outcome, Fault> {
        let store = Store(self.work.join("data"));
        let places = Places {
            areas: self.work.join("areas"),
            drives: self.drive.parent().unwrap_or(&self.drive).to_owned(),
        };
        order.run(
            &store,
            &places,
            &Plan::default(),
            Arc::new(Meter::default()),
        )
    }

    fn create(&self) {
        let order = Order::Create {
            drive: self.drive.clone(),
            called: "STICK".into(),
            passphrase: Secret::new(WORDS),
        };
        need(self.order(order), "a new backup");
    }

    fn versions(&self) -> Vec<Version> {
        match need(self.order(Order::List), "the versions") {
            Outcome::Versions(versions) => versions,
            other => fail(&format!("no versions: {other:?}")),
        }
    }
}

/// Bytes that do not compress.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let words = (0..len.div_ceil(8)).flat_map(|_| next().to_le_bytes());
    words.take(len).collect()
}

/// Every file below `dir` with its bytes, by its place in it.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let (mut out, mut open) = (Vec::new(), vec![dir.to_owned()]);
    while let Some(d) = open.pop() {
        for entry in need(std::fs::read_dir(&d), "a folder").flatten() {
            let path = entry.path();
            match path.is_dir() {
                true => open.push(path),
                false => {
                    let place = path.strip_prefix(dir).unwrap_or(&path).to_owned();
                    out.push((place, need(std::fs::read(&path), "a file")));
                }
            }
        }
    }
    out.sort();
    out
}

/// Flips a byte in the middle of the largest file of the backup; the bytes of all of them.
fn damage(drive: &Path) -> u64 {
    let Some(backup) = found(drive).pop() else {
        fail("no backup on the drive");
    };
    let data = backup.join("data");
    let packs = files(&data);
    let Some((name, bytes)) = packs.iter().max_by_key(|(_, bytes)| bytes.len()) else {
        fail("no pieces on the drive");
    };
    let mut bytes = bytes.clone();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    need(std::fs::write(data.join(name), bytes), "the damage");
    packs.iter().map(|(_, bytes)| bytes.len() as u64).sum()
}

/// 14 November 2023.
const LONG_AGO: Duration = Duration::from_secs(1_700_000_000);

/// The date of what is at `path`; `give`: it gets [`LONG_AGO`] first.
fn date(path: &Path, give: bool) -> SystemTime {
    let open = need(std::fs::File::open(path), "a file with a date");
    if give {
        need(open.set_modified(UNIX_EPOCH + LONG_AGO), "a date");
    }
    need(open.metadata().and_then(|m| m.modified()), "its date")
}

/// The files of the first version, as [`files`] finds them.
fn the_files(device: &Device) -> Vec<(PathBuf, Vec<u8>)> {
    for i in 0..200u64 {
        device.put(
            &format!("Ordner/Blatt {i}.txt"),
            format!("Seite {i}\n").as_bytes(),
        );
    }
    device.put(
        "\u{0631}\u{0633}\u{0627}\u{0644}\u{0629}.txt",
        "\u{633}\u{644}\u{627}\u{645}".as_bytes(),
    );
    device.put("leer.txt", b"");
    device.put("gross.bin", &noise(40_000_000, 7));
    let before = files(&device.documents());
    for old in ["leer.txt", "Ordner"] {
        date(&device.documents().join(old), true);
    }
    before
}

/// What came back is what was there `before`, with its dates.
fn compare(device: &Device, before: &[(PathBuf, Vec<u8>)]) {
    let back = device.documents().join("zurueck");
    if files(&back) != before {
        fail("the first version came back changed");
    }
    for old in ["leer.txt", "Ordner"] {
        let back = date(&back.join(old), false);
        if back != UNIX_EPOCH + LONG_AGO {
            fail(&format!("{old} came back with another date: {back:?}"));
        }
    }
    println!("SICHERUNG: mit ihrem Datum zurueck");
}

fn everything(device: &Device) {
    let before = the_files(device);
    let before_all = read_so_far();
    let mut so_far = before_all;
    device.create();
    step("a new backup", &mut so_far);
    println!("SICHERUNG: angelegt");
    device.put("Ordner/Blatt 7.txt", b"anders");
    need(remove(device, "gross.bin"), "gross.bin");
    need(device.order(Order::Run), "the second version");
    step("the second version", &mut so_far);
    let versions = device.versions();
    if versions.len() != 2 || versions[0].files + 1 != versions[1].files {
        fail(&format!("two versions expected: {versions:?}"));
    }
    let back = Order::Restore {
        version: versions[1].id.clone(),
        folder: device.documents(),
        to: "zurueck".into(),
    };
    need(device.order(back), "the way back");
    step("the way back", &mut so_far);
    compare(device, &before);
    need(device.order(Order::Check), "the check");
    step("the check", &mut so_far);
    let size = damage(&device.drive);
    step("damaged", &mut so_far);
    match device.order(Order::Check) {
        Err(Fault::Damaged) => {}
        other => fail(&format!("damage is not noticed: {other:?}")),
    }
    step("the check of it", &mut so_far);
    let read = read_so_far() - before_all;
    let told = format!("{} MB read for a backup of {} MB", read >> 20, size >> 20);
    if read > MOST_READ * size {
        fail(&told);
    }
    println!("SICHERUNG: {told}");
    memory();
    println!("SICHERUNG: OK {}", versions[1].files);
}

fn remove(device: &Device, name: &str) -> std::io::Result<()> {
    std::fs::remove_file(device.documents().join(name))
}

fn on_and_on(device: &Device) -> ! {
    device.create();
    println!("SICHERUNG: FASSUNG 1");
    for n in 2u64.. {
        device.put(&format!("neu {n}.bin"), &noise(12_000_000, n));
        need(device.order(Order::Run), "a further version");
        println!("SICHERUNG: FASSUNG {n}");
    }
    exit(0)
}

fn afterwards(device: &Device, least: usize) {
    let mut backups = found(&device.drive);
    let (Some(dir), true) = (backups.pop(), backups.is_empty()) else {
        fail("not exactly one backup on the drive");
    };
    let order = Order::Unlock {
        dir,
        called: "STICK".into(),
        passphrase: Secret::new(WORDS),
    };
    need(device.order(order), "the passphrase");
    // (more than were told: nobody reads what the machine still says before it is stopped, on a busy computer two versions
    // - CI run 51770727057; the check below reads every one of them)
    let there = device.versions().len();
    if there < least {
        fail(&format!("{there} versions, {least} were told"));
    }
    need(device.order(Order::Check), "the check after the stop");
    device.put("danach.bin", &noise(3_000_000, 99));
    need(device.order(Order::Run), "the next version");
    if device.versions().len() != there + 1 {
        fail("the next version is missing");
    }
    need(device.order(Order::Check), "the last check");
    println!("SICHERUNG: DANACH OK {there}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["alles", drive, work] => everything(&Device::new(drive, work)),
        ["immerzu", drive, work] => on_and_on(&Device::new(drive, work)),
        ["danach", drive, work, least] => {
            let least = need(least.parse(), "the number of versions");
            afterwards(&Device::new(drive, work), least);
        }
        _ => {
            eprintln!("usage: sicherungstest alles|immerzu|danach <drive> <work> [<versions>]");
            exit(2);
        }
    }
}
