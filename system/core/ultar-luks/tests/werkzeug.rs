//! The `ultar-luks` tool on image files: `format --pruefsumme` writes a segment with checksums per
//! block (P3.6), `decrypt` reads it back through the marks and refuses a changed block (`--weiter`: names it and goes on).
//! Regression SEC-7 21.12.2026: the image was opened write-only, so `format --pruefsumme` failed
//! at the first mark sector ("Platte") – found by `crypt-data.sh` part 4 in QEMU.

use std::io::Write;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TOOL: &str = env!("CARGO_BIN_EXE_ultar-luks");

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-luks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

fn run(args: &[&str]) -> bool {
    output(args).is_some()
}

/// What the tool printed; `None`: it failed.
fn output(args: &[&str]) -> Option<String> {
    let mut c = Command::new(TOOL)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start ultar-luks");
    c.stdin
        .take()
        .expect("stdin")
        .write_all(b"geheim\n")
        .expect("passphrase");
    let o = c.wait_with_output().expect("wait");
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[test]
fn format_with_checksums_round_trips_and_refuses_a_changed_block() {
    let d = dir("pruefsumme");
    let plain = d.join("plain");
    let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 + i / 513) as u8).collect();
    std::fs::write(&plain, &data).expect("plain");
    let img = d.join("v.img");
    std::fs::File::create(&img)
        .and_then(|f| f.set_len(24 << 20))
        .expect("image");
    let (img_s, plain_s) = (img.to_str().expect("path"), plain.to_str().expect("path"));
    assert!(run(&["format", img_s, plain_s, "--test", "--pruefsumme"]));
    let back = d.join("back");
    let n = data.len().to_string();
    assert!(run(&["decrypt", img_s, back.to_str().expect("path"), &n]));
    assert_eq!(std::fs::read(&back).expect("back"), data);
    // counter-check: one bit of data sector 37 (physical 1 + 2*17 + 5 = 40) changed on the disk
    let at = ultar_luks::DATA_OFFSET + 40 * 512 + 3;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&img)
        .expect("open");
    let mut b = [0u8; 1];
    f.read_exact_at(&mut b, at).expect("read");
    f.write_all_at(&[b[0] ^ 1], at).expect("write");
    assert!(!run(&["decrypt", img_s, back.to_str().expect("path"), &n]));
    // going on: everything else is there, the sector is named and reads as zeros
    let named = output(&[
        "decrypt",
        img_s,
        back.to_str().expect("path"),
        &n,
        "--weiter",
    ]);
    assert_eq!(named.as_deref(), Some("unlesbar 37-37\n"));
    let mut without = data.clone();
    without[37 * 512..38 * 512].fill(0);
    assert_eq!(std::fs::read(&back).expect("back"), without);
    let _ = std::fs::remove_dir_all(&d);
}
