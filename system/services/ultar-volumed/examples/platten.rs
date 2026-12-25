//! `platten <what> …`: the drive service's own code for whole disks and encrypted drives, without the
//! bus and the question (`tools/kern-test/platten.sh` runs it on the Ultar kernel,
//! `geraet-laufwerke.sh` on a device). Started as root it goes on as the service's user, whom alone
//! the kernel gives the nodes.
//!
//! * `liste` – every disk with its partitions, its health and the ways to erase it;
//! * `tabelle <disk>`, `anlegen <disk> <MiB> <MiB> <fat32|exfat|ext4> <name> [password]`,
//!   `wachsen <disk> <MiB> <MiB>`, `umbenennen <disk> <MiB> <name>`, `weg <disk> <MiB>`,
//!   `loeschen <disk> <bloecke|schluessel|ueberschreiben>` – a change;
//! * `entsperren <place> <password>` – opens an encrypted partition, `zu <place>` closes a drive;
//! * `abbild <disk> <MiB> <file>` – writes the file over the disk from there on (a partition as
//!   another system wrote it), `kopf <disk> <MiB>` – whether an encrypted one begins there;
//! * `person <folder> <word>` – as somebody of the files group: writes the word into a file there and
//!   reads it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::volumes::FileSystem;
use ultar_bus::messages::volumes_disks::{ChangeDisk, DiskChange, EraseWay};
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::care::read_table_again;
use ultar_volumed::{crypt, disk_job, disks};

/// The drive service, a person, the group of the person's files (`rootfs/etc/ultar/ids.toml`).
const VOLUMED: u32 = 828;
const PERSON: u32 = 1000;
const FILES: u32 = 836;

fn list(drives: &Drives) {
    for d in disks::list(drives) {
        let (mib, h) = (d.size_bytes >> 20, &d.health);
        let whose = if d.system { "system" } else { "frei" };
        println!(
            "PLATTE {} {:?} {mib} {whose} {:?} [{}]",
            d.id, d.kind, d.table, d.model
        );
        println!("  loeschen {:?}", d.erase);
        println!(
            "  zustand {:?} {:?} {:?} Grad",
            h.condition, h.reasons, h.celsius
        );
        for s in d.slices {
            let (start, size) = (s.start >> 20, s.size_bytes >> 20);
            let there = if s.mounted { "eingehaengt" } else { "-" };
            let to = s.grow_to >> 20;
            print!(
                "  teil {start} {size} {:?} {:?} {there} {to}",
                s.role, s.content
            );
            println!(" [{}] [{}]", s.name, s.label);
        }
    }
}

fn mib(text: &str) -> u64 {
    text.parse::<u64>().unwrap_or(0) << 20
}

/// The change `words` ask for: the disk, what, the password.
fn wish(words: &[&str]) -> Option<(ChangeDisk, Option<Secret>)> {
    let mut password = None;
    let (disk, what) = match words {
        ["tabelle", disk] => (disk, DiskChange::NewTable),
        ["anlegen", disk, start, size, fs, name, rest @ ..] => {
            password = rest.first().map(|p| Secret::new((*p).to_owned()));
            let what = DiskChange::Create {
                start: mib(start),
                size_bytes: mib(size),
                name: (*name).to_owned(),
                fs: match *fs {
                    "exfat" => FileSystem::ExFat,
                    "ext4" => FileSystem::Ext4,
                    _ => FileSystem::Fat32,
                },
                encrypt: password.is_some(),
            };
            (disk, what)
        }
        ["wachsen", disk, start, size] => {
            let (start, size_bytes) = (mib(start), mib(size));
            (disk, DiskChange::Grow { start, size_bytes })
        }
        ["umbenennen", disk, start, name] => {
            let (start, name) = (mib(start), (*name).to_owned());
            (disk, DiskChange::Rename { start, name })
        }
        ["weg", disk, start] => (disk, DiskChange::Delete { start: mib(start) }),
        ["loeschen", disk, how] => {
            let way = match *how {
                "bloecke" => EraseWay::Blocks,
                "schluessel" => EraseWay::Key,
                _ => EraseWay::Overwrite,
            };
            (disk, DiskChange::Erase { way })
        }
        _ => return None,
    };
    let disk = (*disk).to_owned();
    Some((ChangeDisk { disk, what }, password))
}

/// Writes `word` into a file in `folder` and reads it again. The folder has to be there: made anew, it
/// lay in memory where a drive should be, and everything seemed well.
fn person(folder: &str, word: &str) -> std::io::Result<String> {
    let file = Path::new(folder).join("person.txt");
    let below = Path::new(folder).join("Ordner");
    match std::fs::create_dir(&below) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    std::fs::write(below.join("innen.txt"), word)?;
    std::fs::write(&file, word)?;
    std::fs::File::open(&file)?.sync_all()?;
    std::fs::read_to_string(&file)
}

/// Writes the file `from` over the disk behind `node`, from `start` on; the bytes written.
fn image(node: &Path, start: u64, from: &str) -> std::io::Result<u64> {
    let mut from = File::open(from)?;
    let mut disk = File::options().read(true).write(true).open(node)?;
    disk.seek(SeekFrom::Start(start))?;
    let (mut piece, mut written) = (vec![0; 1 << 20], 0);
    loop {
        let n = from.read(&mut piece)?;
        if n == 0 {
            break;
        }
        piece[n..].fill(0);
        let whole = n.next_multiple_of(4096);
        disk.write_all(&piece[..whole])?;
        written += whole as u64;
    }
    disk.sync_all()?;
    drop(disk);
    read_table_again(&File::open(node)?).map_err(std::io::Error::other)?;
    Ok(written)
}

/// What a partition begins with: `LUKS` (an encrypted one), `leer` (zeros), `anderes`.
fn head(node: &Path, start: u64) -> std::io::Result<&'static str> {
    let mut disk = File::open(node)?;
    disk.seek(SeekFrom::Start(start))?;
    let mut head = [0; 4096];
    disk.read_exact(&mut head)?;
    Ok(match head {
        h if h.starts_with(b"LUKS\xba\xbe") => "LUKS",
        h if h.iter().all(|b| *b == 0) => "leer",
        _ => "anderes",
    })
}

fn main() -> ExitCode {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = all.iter().map(String::as_str).collect();
    if rustix::process::geteuid().is_root() {
        let (uid, gid) = match words.first() {
            Some(&"person") => (PERSON, FILES),
            _ => (VOLUMED, VOLUMED),
        };
        let program = std::env::current_exe().unwrap_or_default();
        let failed = (Command::new(program).args(&all)).uid(uid).gid(gid).exec();
        println!("PLATTEN: {failed}");
        return ExitCode::FAILURE;
    }
    let drives = Drives::new("/");
    let done = match words[..] {
        ["liste"] => {
            list(&drives);
            "ok".to_owned()
        }
        ["entsperren", place, password] => {
            format!("{:?}", crypt::unlock(&drives, place, password))
        }
        ["zu", place] => format!("{:?}", drives.unmount(&Path::new("/media").join(place))),
        ["abbild", disk, at, file] => {
            format!("{:?}", image(&drives.disk_node(disk), mib(at), file))
        }
        ["kopf", disk, at] => format!("{:?}", head(&drives.disk_node(disk), mib(at))),
        ["person", folder, word] => format!("{:?}", person(folder, word)),
        _ => match wish(&words) {
            Some((wish, password)) => {
                let done = disk_job::change_now(&drives, &wish, password, &mut |_| {});
                format!("{done:?}")
            }
            None => "usage: platten <liste|tabelle|anlegen|…>".to_owned(),
        },
    };
    println!("PLATTEN: {} {done}", words.join(" "));
    ExitCode::SUCCESS
}
