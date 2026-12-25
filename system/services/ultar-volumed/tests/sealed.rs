//! A new encrypted drive (LUKS2, OFFEN-PLAN 9.9b), checked from the outside: the file system
//! that was written through [`Sealed`] is read back with the password alone and passes the
//! checkers of the machine; `cryptsetup` – where the machine has it – accepts the header and
//! the password, and after the keys were destroyed neither it nor this system opens anything.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use ultar_bus::messages::volumes::FileSystem;
use ultar_hal_linux::block::{identify, FsKind};
use ultar_luks::{open_drive, Error, Params, Sectors, DATA_OFFSET};
use ultar_volumed::crypt::{destroy, Sealed, MIN_SIZE};
use ultar_volumed::format::erase_and_format;

const PASSWORD: &str = "Sommer in حلب 2026";

fn image(name: &str, size: u64) -> (PathBuf, File) {
    let path = std::env::temp_dir().join(format!("ultar-sealed-{}-{name}", std::process::id()));
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .unwrap();
    file.set_len(size).unwrap();
    (path, file)
}

fn tool(name: &str) -> Option<String> {
    let dirs = ["/usr/sbin", "/sbin", "/usr/bin", "/bin"];
    let found = (dirs.iter().map(|d| format!("{d}/{name}"))).find(|p| Path::new(p).exists());
    if found.is_none() {
        eprintln!("note: {name} not on this machine – that check is skipped");
    }
    found
}

/// Runs a checker on `image` and wants it content.
fn checked(name: &str, args: &[&str], image: &Path) {
    let Some(program) = tool(name) else {
        return;
    };
    let out = Command::new(program)
        .args(args)
        .arg(image)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Whether `cryptsetup` opens the image with `password` (no device is made: only the test).
fn cryptsetup_opens(image: &Path, password: &str) -> Option<bool> {
    let mut child = Command::new(tool("cryptsetup")?)
        .args(["open", "--test-passphrase", "--key-file", "-"])
        .arg(image)
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut words = child.stdin.take().unwrap();
    words.write_all(password.as_bytes()).unwrap();
    drop(words);
    Some(child.wait().unwrap().success())
}

/// The data of the volume in `image`, as `password` opens it.
fn opened(image: &File, password: &str) -> Result<Vec<u8>, Error> {
    let mut read = |at: u64, buf: &mut [u8]| Ok(image.read_exact_at(buf, at)?);
    let volume = open_drive(&mut read, password.as_bytes())?;
    let size = image.metadata()?.len() - volume.offset;
    let mut data = vec![0; size as usize / 4096 * 4096];
    image.read_exact_at(&mut data, volume.offset)?;
    let sectors = Sectors::of(&volume.key).unwrap();
    sectors.decrypt_blocks(0, u64::from(volume.block), &mut data);
    Ok(data)
}

#[test]
fn every_file_system_is_whole_behind_its_password() {
    let size = 80u64 << 20;
    let checks: [(FileSystem, FsKind, &str, &[&str]); 3] = [
        (FileSystem::Fat32, FsKind::Vfat, "fsck.fat", &["-n"]),
        (FileSystem::ExFat, FsKind::Exfat, "fsck.exfat", &["-n"]),
        (FileSystem::Ext4, FsKind::Ext4, "e2fsck", &["-fn"]),
    ];
    for (fs, kind, checker, args) in checks {
        let (path, mut file) = image(&format!("{kind:?}"), size);
        let mut sealed = Sealed::new(&mut file, size, PASSWORD, &Params::TEST).unwrap();
        let inside = sealed.size();
        assert_eq!(inside, size - DATA_OFFSET);
        erase_and_format(&mut sealed, inside, "REISE", false, fs, &mut |_| {}).unwrap();
        sealed.finish().unwrap();
        let data = opened(&file, PASSWORD).unwrap();
        let (found, label) = identify(&data[..4096]).expect("recognised");
        assert_eq!(
            (found, fs == FileSystem::ExFat || label == "REISE"),
            (kind, true)
        );
        let plain = path.with_extension("offen");
        std::fs::write(&plain, &data).unwrap();
        checked(checker, args, &plain);
        std::fs::remove_file(&plain).unwrap();
        // nothing of it can be seen from outside
        let raw = std::fs::read(&path).unwrap();
        assert!(identify(&raw[DATA_OFFSET as usize..][..4096]).is_none());
        assert!(!raw.windows(5).any(|w| w == b"REISE"));
        assert_ne!(cryptsetup_opens(&path, PASSWORD), Some(false));
        assert_ne!(cryptsetup_opens(&path, "falsch"), Some(true));
        // the keys destroyed: the password opens nothing, the data was not touched
        destroy(&mut file, size).unwrap();
        assert!(opened(&file, PASSWORD).is_err());
        assert_ne!(cryptsetup_opens(&path, PASSWORD), Some(true));
        let after = std::fs::read(&path).unwrap();
        assert!(after[DATA_OFFSET as usize..] == raw[DATA_OFFSET as usize..]);
        // and a drive without a volume is left as it is
        destroy(&mut file, size).unwrap();
        assert!(std::fs::read(&path).unwrap() == after);
        std::fs::remove_file(&path).unwrap();
    }
}

/// Writes, reads and jumps of every size give the same bytes as a plain buffer.
#[test]
fn a_sealed_drive_behaves_like_a_plain_one() {
    let size = MIN_SIZE + 4096 * 40 + 1000;
    let (path, mut file) = image("spiel", size);
    let mut sealed = Sealed::new(&mut file, size, PASSWORD, &Params::TEST).unwrap();
    let inside = sealed.size() as usize;
    assert_eq!(inside % 4096, 0);
    let mut plain = vec![0u8; inside];
    // (the empty volume holds noise until it is written)
    sealed.write_all(&plain).unwrap();
    let mut seed = 0x1234_5678_9ABC_DEF1u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    for round in 0..600 {
        let at = next(inside);
        let most = [16, 700, 4096, 40_000][next(4)];
        let n = (1 + next(most)).min(inside - at);
        sealed.seek(SeekFrom::Start(at as u64)).unwrap();
        if next(3) == 0 {
            let mut back = vec![0; n];
            sealed.read_exact(&mut back).unwrap();
            assert!(back == plain[at..at + n], "round {round}");
        } else {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 7 + round) as u8).collect();
            sealed.write_all(&bytes).unwrap();
            plain[at..at + n].copy_from_slice(&bytes);
        }
    }
    // the end is the end
    sealed.seek(SeekFrom::End(-3)).unwrap();
    assert!(sealed.write_all(&[1; 8]).is_err());
    plain[inside - 3..].fill(1);
    sealed.seek(SeekFrom::Start(inside as u64)).unwrap();
    assert_eq!(sealed.read(&mut [0; 9]).unwrap(), 0);
    sealed.finish().unwrap();
    let data = opened(&file, PASSWORD).unwrap();
    assert!(data[..inside] == plain);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_drive_that_is_too_small_is_not_begun() {
    let size = MIN_SIZE - 1;
    let (path, mut file) = image("klein", size);
    assert!(Sealed::new(&mut file, size, PASSWORD, &Params::TEST).is_err());
    assert!(std::fs::read(&path).unwrap().iter().all(|b| *b == 0));
    std::fs::remove_file(&path).unwrap();
}
