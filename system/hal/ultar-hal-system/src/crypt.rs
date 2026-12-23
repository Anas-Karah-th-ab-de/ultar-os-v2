//! The encrypted data partition as user space sees it (kernel: `kernel/ultar-kern/src/crypt.rs`):
//! its state, the read-only LUKS2 header, handing over the master key, and the console on which
//! `ultar-luks unlock` asks for the passphrase without echo.

use nix::sys::termios::{tcgetattr, tcsetattr, LocalFlags, SetArg};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use zeroize::Zeroizing;

/// The kernel's control file: `none`, `locked` or `open`; takes `open <offset> <hex key>`.
pub const CONTROL: &str = "/sys/kernel/ultar/crypt";
/// The kernel's verity state; the line `bau labor` marks a laboratory kernel (never shipped).
pub const LAB_STATE: &str = "/proc/ultar/verity";
/// The locked data partition, read only (its LUKS2 header).
pub const DATA_NODE: &str = "/dev/ultar/part/ultar-data";
/// The system console.
pub const CONSOLE: &str = "/dev/console";
/// Longest passphrase read from the console.
const MAX_LINE: usize = 1024;

/// Whether the kernel holds an encrypted data partition that waits for its key.
pub fn locked() -> bool {
    std::fs::read_to_string(CONTROL).is_ok_and(|s| s.trim() == "locked")
}

/// VS-1: the kernel's word about the TPM-sealed key (`/sys/kernel/ultar/seal`: `none`, `key`,
/// `changed`, `tpm-locked`, `wrong-pin`, `tpm-failed`, `rejected`) and whether the machine has a TPM.
pub const SEAL: &str = "/sys/kernel/ultar/seal";
/// The loader's rollback floor as the firmware and the TPM hold it (`kernel/ultar-kern/src/efi/floor.rs`).
pub const FLOOR: &str = "/sys/kernel/ultar/floor";
/// Raw boot control partition (the enrolment record lies on it).
pub const BOOTCTL_NODE: &str = "/dev/ultar/part/ULTAR-BOOTCTL";

/// `(word, tpm)` from [`SEAL`]; `None` on a kernel without it.
pub fn seal_status() -> Option<(String, bool)> {
    let s = std::fs::read_to_string(SEAL).ok()?;
    let mut w = s.split_ascii_whitespace();
    let word = w.next()?.to_owned();
    Some((word, w.next() == Some("tpm")))
}

/// Whether the key was sealed in the TPM but could not be read this start (start chain changed,
/// PIN forgotten or locked out, TPM error): after the recovery key a new PIN seals it again.
pub fn needs_reseal() -> bool {
    matches!(seal_status(), Some((w, true)) if matches!(w.as_str(), "changed" | "wrong-pin" | "tpm-locked" | "tpm-failed" | "rejected"))
}

/// The machine has a TPM the loader can seal with.
pub fn has_tpm() -> bool {
    seal_status().is_some_and(|(_, tpm)| tpm)
}

/// Writes the enrolment record (PIN + data offset + master key) to `ULTAR-BOOTCTL`; the loader
/// seals it at the next start and overwrites it at once. The buffer is wiped afterwards.
pub fn write_enrol(pin: &[u8], offset: u64, key: &[u8; 64]) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    let e = ultar_slots::seal::Enrol::new(pin, offset, key)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "PIN: 6 to 16 digits"))?;
    let mut rec = Zeroizing::new([0u8; ultar_slots::seal::ENROL_LEN]);
    e.encode(&mut rec);
    let f = OpenOptions::new().write(true).open(BOOTCTL_NODE)?;
    f.write_all_at(&rec[..], ultar_slots::seal::ENROL_OFFSET)?;
    f.sync_all()
}

/// The texts a typed recovery key may stand for: as typed, and – when it is digits with dashes
/// or spaces between groups – the digits alone (the keyslot's passphrase).
pub fn recovery_forms(typed: &str) -> Vec<Zeroizing<String>> {
    let mut out = vec![Zeroizing::new(typed.to_owned())];
    let digits: Zeroizing<String> =
        Zeroizing::new(typed.chars().filter(|c| !matches!(c, '-' | ' ')).collect());
    if digits.len() != typed.len()
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
    {
        out.push(digits);
    }
    out
}

/// The locked data partition for reading its header.
pub fn open_header() -> io::Result<File> {
    File::open(DATA_NODE)
}

/// Hands the master key (lower-case hex) and the data offset to the kernel, which mounts
/// `/data`; fails when the kernel refuses the key. The command is wiped afterwards.
pub fn hand_key(offset: u64, key_hex: &str) -> io::Result<()> {
    let mut command = Zeroizing::new(String::with_capacity(key_hex.len() + 32));
    command.push_str("open ");
    command.push_str(&offset.to_string());
    command.push(' ');
    command.push_str(key_hex);
    OpenOptions::new()
        .write(true)
        .open(CONTROL)?
        .write_all(command.as_bytes())
}

/// The console, for reading and writing.
pub fn console() -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(CONSOLE)
}

/// Shows `prompt` and reads one line (at most 1 KiB) from `console` with the echo off; the
/// echo comes back afterwards. The echo goes off **before** the prompt appears, so nothing typed
/// in answer to the prompt is ever shown. `None` when the console ends before any input.
pub fn read_hidden(console: &mut File, prompt: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let old = tcgetattr(&*console).ok();
    if let Some(mut quiet) = old.clone() {
        quiet.local_flags.remove(LocalFlags::ECHO);
        let _ = tcsetattr(&*console, SetArg::TCSANOW, &quiet);
    }
    let _ = console.write_all(prompt);
    // room for the longest passphrase: no reallocation leaves copies behind
    let mut line = Zeroizing::new(Vec::with_capacity(MAX_LINE));
    let mut byte = [0u8; 1];
    let mut ended = false;
    while let Ok(1) = console.read(&mut byte) {
        if byte[0] == b'\n' || byte[0] == b'\r' {
            ended = true;
            break;
        }
        if line.len() < MAX_LINE {
            line.push(byte[0]);
        }
    }
    if let Some(old) = old {
        let _ = tcsetattr(&*console, SetArg::TCSANOW, &old);
    }
    let _ = console.write_all(b"\n");
    (ended || !line.is_empty()).then_some(line)
}
