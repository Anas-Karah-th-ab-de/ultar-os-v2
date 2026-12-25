//! Sound and microphone of the area under the kernel (`docs/archiv/integration/ultar-foreign.md`,
//! "Sound" and "Microphone"): chrooted into the area as root, `aplay` plays through the area's
//! default ALSA device (→ `ultar-sound` → the socket) and `arecord` records through `pcm_ultar`
//! (← the socket). This check is the sound server on the other end of the socket: what the
//! kernel must give for that – a socket in a directory, the pipe of ALSA's `file` device, a
//! loaded device module, `timerfd`, `poll`. Needs `aplay` in the area (`TEST_EXTRA=alsa-utils`).

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const WORK: &str = "/tmp/ultar-sound-test";
const SOCKET: &str = "/.ultar-sound/sound.sock";

/// Whether the area can run the check at all.
pub fn possible(area: &Path) -> bool {
    area.join("usr/bin/aplay").is_file()
}

/// The check in a process of its own (it changes its root): `me --check area-sound`.
pub fn apart(me: &Path, area: &Path, program: &str) -> Result<(), String> {
    let out = Command::new(me)
        .args(["--check", "area-sound", "--area"])
        .arg(area)
        .args(["--sound-bin", program])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            print!("{}", String::from_utf8_lossy(&o.stdout));
            Ok(())
        }
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

fn tool(program: &str, args: &[&str]) -> Result<Child, String> {
    let err = std::fs::File::create(format!("{WORK}/err")).map_err(|e| format!("err file {e}"))?;
    Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", WORK)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err)
        .spawn()
        .map_err(|e| format!("start {program}: {e}"))
}

fn said(what: &str) -> String {
    let err = std::fs::read_to_string(format!("{WORK}/err")).unwrap_or_default();
    let last: Vec<&str> = err.lines().rev().take(3).collect();
    format!(
        "{what} ({})",
        last.into_iter().rev().collect::<Vec<_>>().join(" | ")
    )
}

/// Waits for the tool's connection and reads its hello: (direction, channels, rate).
fn greeted(listener: &UnixListener, child: &mut Child) -> Result<(UnixStream, [u32; 3]), String> {
    let end = Instant::now() + Duration::from_secs(60);
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(_) if Instant::now() >= end => return Err(said("no connection in 60 s")),
            Err(_) => {}
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(said(&format!("ended without a connection: {status}")));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let mut hello = [0u8; 16];
    stream
        .read_exact(&mut hello)
        .map_err(|e| format!("hello {e}"))?;
    if &hello[..4] != b"UAS1" {
        return Err("no hello".into());
    }
    stream
        .write_all(b"UASR\0\0\0\0")
        .map_err(|e| format!("reply {e}"))?;
    let rate = u32::from_le_bytes([hello[8], hello[9], hello[10], hello[11]]);
    Ok((stream, [u32::from(hello[5]), u32::from(hello[6]), rate]))
}

fn finish(child: &mut Child, secs: u64, what: &str) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(said(&format!("{what} ended with {s}"))),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                return Err(said(&format!("{what} did not end in {secs} s")));
            }
        }
    }
}

/// Half a second of 44.1 kHz mono must arrive as half a second of 48 kHz stereo.
fn plays(listener: &UnixListener) -> Result<String, String> {
    let tone = format!("{WORK}/tone.raw");
    std::fs::write(&tone, vec![0x22u8; 44_100]).map_err(|e| format!("tone {e}"))?;
    let args = [
        "-q", "-D", "default", "-t", "raw", "-f", "S16_LE", "-r", "44100", "-c", "1",
    ];
    let mut child = tool("/usr/bin/aplay", &[&args[..], &[tone.as_str()]].concat())?;
    let (mut stream, hello) = greeted(listener, &mut child)?;
    let (mut bytes, mut buffer) = (0usize, [0u8; 8192]);
    while let Ok(n) = stream.read(&mut buffer) {
        if n == 0 {
            break;
        }
        bytes += n;
    }
    finish(&mut child, 30, "aplay")?;
    if hello != [1, 2, 48_000] || !(90_000..=160_000).contains(&bytes) {
        return Err(format!("played: hello {hello:?}, {bytes} bytes"));
    }
    Ok(format!("played {bytes} bytes"))
}

/// Two seconds of 16 kHz mono are recorded in two seconds and are what the socket gave.
fn records(listener: &UnixListener) -> Result<String, String> {
    let file = format!("{WORK}/mic.raw");
    let args = [
        "-q", "-D", "default", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1", "-d", "2",
    ];
    let started = Instant::now();
    let mut child = tool("/usr/bin/arecord", &[&args[..], &[file.as_str()]].concat())?;
    let (mut stream, hello) = greeted(listener, &mut child)?;
    let end = Instant::now() + Duration::from_secs(20);
    // the same sample at the speed of a microphone, until the program closes
    while Instant::now() < end && stream.write_all(&[0x11u8; 1920]).is_ok() {
        std::thread::sleep(Duration::from_millis(10));
    }
    finish(&mut child, 30, "arecord")?;
    let ms = started.elapsed().as_millis();
    let heard = std::fs::read(&file).map_err(|e| format!("recording {e}"))?;
    let samples = heard.len() / 2;
    let same = heard.chunks_exact(2).filter(|s| s == &[0x11, 0x11]).count();
    let good = hello == [2, 2, 48_000]
        && samples >= 30_000
        && same * 10 >= samples * 9
        && (1800..=8000).contains(&ms);
    if !good {
        return Err(format!(
            "recorded: hello {hello:?}, {samples} samples, {same} as given, {ms} ms"
        ));
    }
    Ok(format!(
        "recorded {samples} samples in {ms} ms, {same} as given"
    ))
}

/// `--check area-sound`: see the module.
pub fn check(area: &Path, program: &Path) -> Result<(), String> {
    let code = std::fs::read(program).map_err(|e| format!("read {}: {e}", program.display()))?;
    std::os::unix::fs::chroot(area).map_err(|e| format!("chroot {e}"))?;
    std::env::set_current_dir("/").map_err(|e| e.to_string())?;
    let result = (|| {
        for dir in ["/.ultar", "/.ultar-sound", WORK] {
            std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {dir}: {e}"))?;
        }
        std::fs::write("/.ultar/ultar-sound", &code).map_err(|e| format!("write {e}"))?;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions("/.ultar/ultar-sound", mode).map_err(|e| format!("chmod {e}"))?;
        let listener = UnixListener::bind(SOCKET).map_err(|e| format!("bind {SOCKET}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let played = plays(&listener).map_err(|e| format!("(play) {e}"))?;
        let recorded = records(&listener).map_err(|e| format!("(record) {e}"))?;
        println!("FOREIGN:   sound: {played}; {recorded}");
        Ok(())
    })();
    for dir in ["/.ultar", "/.ultar-sound", WORK] {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}
