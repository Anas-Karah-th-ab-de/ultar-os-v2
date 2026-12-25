//! The check `windows-programs` of `foreigntest`: Wine of the area's component „Windows
//! programs“.

use super::{bound, private};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ultar_sys::cell::{self as sys_cell, BindMode};

const MSI: &str = "/opt/ultar-test/program.msi";
const WIN_MSI: &[&str] = &[
    "/usr/bin/wine",
    "msiexec",
    "/i",
    "Z:\\opt\\ultar-test\\program.msi",
    "/qn",
];
const SEVEN: &[&str] = &["/usr/bin/wine", "C:\\Program Files\\7-Zip\\7z.exe", "i"];
// a 32-bit installer of a 64-bit program (foreign-e2e.sh WIN_EXE=…, Notepad++ x64: NSIS)
const EXE: &str = "/opt/ultar-test/setup.exe";
const WIN_EXE: &[&str] = &["/usr/bin/wine", "Z:\\opt\\ultar-test\\setup.exe", "/S"];
const NPP: &str = "/tmp/wine/drive_c/Program Files/Notepad++/notepad++.exe";
// the prefix every Windows program starts from (tools/foreign/wine/make-prefix.sh), copied as
// ultar-wine-app does it
const TEMPLATE: &str = "/usr/lib/ultar/wine/prefix";
const FROM_TEMPLATE: &[&str] = &[
    "/bin/sh",
    "-c",
    // the template has only C: (as an app's prefix); the test's installers lie on Z:
    "cp -dR --preserve=mode,timestamps /usr/lib/ultar/wine/prefix /tmp/wine && ln -s / /tmp/wine/dosdevices/z:",
];
/// `wineboot -i` makes a prefix of its own before the template's copy; both together do not fit
/// into the memory of the test's machine, so it is gone before the copy.
static FRESH: AtomicBool = AtomicBool::new(false);
/// A program that runs at its own address or not at all (`bound.rs`, OFFEN-PLAN 2.22).
const BOUND: &str = "/tmp/fest.exe";
const STEPS: [(&[&str], &str, u64); 4] = [
    (&["/usr/bin/wine", "--version"], "wine-", 300),
    (&["/usr/bin/wineboot", "-i"], "", 1500),
    (
        &["/usr/bin/wine", "cmd", "/c", "echo", "ultar-wine"],
        "ultar-wine",
        900,
    ),
    (&["/usr/bin/wine", "Z:\\tmp\\fest.exe"], bound::SAYS, 300),
];

/// Wine of the area's component „Windows programs“ under the Linux ABI: `wine --version`, a
/// new prefix (`wineboot -i`, which starts `wineserver`) and a Windows program (`cmd`). In a
/// private mount namespace with the area as root, its own `/proc`, `/tmp` and device nodes
/// (like the cells, without the network namespace the Ultar kernel lacks).
pub fn windows_programs(area: &Path) -> Result<(), String> {
    private()?;
    wine_mounts(area)?;
    std::os::unix::fs::chroot(area).map_err(|e| format!("chroot {e}"))?;
    std::env::set_current_dir("/").map_err(|e| e.to_string())?;
    std::fs::write(BOUND, bound::program()).map_err(|e| format!("{BOUND} {e}"))?;
    let mut failed = run_steps();
    if Path::new(EXE).exists() {
        let there = Path::new(NPP).exists();
        println!(
            "FOREIGN-WINDOWS: 32-bit installer put the 64-bit program in place {}",
            if there { "ok" } else { "FEHLT" }
        );
        if !there {
            failed.push(format!("{NPP} missing after the installer"));
        }
    }
    let result = if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join(" || "))
    };
    stop_server();
    result.map_err(with_prefix)
}

/// Runs [`STEPS`] and the real programs the test put into the area; what failed.
fn run_steps() -> Vec<String> {
    // a real program when the test put one into the area (foreign-e2e.sh WIN_MSI=…): 7-Zip's MSI;
    // every step runs (a prefix that stops half-way can still run a 64-bit program)
    let real = [(WIN_MSI, "", 1500), (SEVEN, "7-Zip", 600)];
    let more = if Path::new(MSI).exists() {
        &real[..]
    } else {
        &[]
    };
    let mut failed: Vec<String> = Vec::new();
    let exe = [(WIN_EXE, "", 1500)];
    let more_exe = if Path::new(EXE).exists() {
        &exe[..]
    } else {
        &[]
    };
    let [version, boot, cmd, fixed] = STEPS;
    let copy = (FROM_TEMPLATE, "", 300);
    // with a template the programs run from its copy, as on a device
    let template = Path::new(TEMPLATE).exists();
    let first = if template {
        vec![version, boot, copy, cmd, fixed]
    } else {
        vec![version, boot, cmd, fixed]
    };
    let steps = first.iter().chain(more).chain(more_exe);
    for &(program, expect, secs) in steps {
        FRESH.store(template && program == boot.0, Ordering::Relaxed);
        if program == copy.0 {
            FRESH.store(true, Ordering::Relaxed);
            stop_server();
            FRESH.store(false, Ordering::Relaxed);
            let _ = std::fs::remove_dir_all("/tmp/wine-boot");
        }
        let why = match run_for(program, secs) {
            Ok(out) if out.contains(expect) => None,
            Ok(out) => Some(tail(&out)),
            Err(e) => Some(e),
        };
        let verdict = if why.is_none() { "ok" } else { "FEHLT" };
        println!("FOREIGN-WINDOWS: {} {verdict}", program.join(" "));
        if program == boot.0 {
            show_prefix();
        }
        failed.extend(why.map(|w| format!("{}: {w}", program.join(" "))));
    }
    failed
}

/// The files below `folder` and their bytes.
fn weigh(folder: &Path) -> (usize, u64) {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.fold((0, 0), |(files, bytes), entry| match entry.metadata() {
        Ok(m) if m.is_dir() => {
            let (f, b) = weigh(&entry.path());
            (files + f, bytes + b)
        }
        Ok(m) => (files + 1, bytes + m.len()),
        Err(_) => (files, bytes),
    })
}

/// What the prefix `wineboot -i` made holds, for a comparison with Linux: a prefix that ran out
/// of room or lacks a program looks whole to the check of its registries.
fn show_prefix() {
    let windows = Path::new("/tmp/wine-boot/drive_c/windows");
    for folder in ["system32", "syswow64"] {
        let (files, bytes) = weigh(&windows.join(folder));
        let mib = bytes >> 20;
        println!("FOREIGN-WINDOWS:   prefix {folder}: {files} files, {mib} MiB");
    }
    for program in ["wineboot.exe", "cmd.exe", "start.exe"] {
        let size = std::fs::metadata(windows.join("system32").join(program)).map(|m| m.len());
        println!("FOREIGN-WINDOWS:   prefix {program}: {size:?}");
    }
}

/// Stops the prefix's `wineserver` (Ubuntu keeps the server out of PATH).
fn stop_server() {
    if let Some(server) = [
        "/usr/lib/x86_64-linux-gnu/wine/wineserver",
        "/usr/bin/wineserver",
    ]
    .into_iter()
    .find(|s| Path::new(s).exists())
    {
        let _ = run_for(&[server, "-k"], 60);
    }
}

/// The area's own `/proc`, `/tmp` and device nodes for Wine. `/tmp` holds the prefix: with Wine's
/// 32-bit part it takes 1.2 GiB (Ubuntu 26.04, `wineboot -i`, 2026-12-15) – 768 MiB ran out.
fn wine_mounts(area: &Path) -> Result<(), String> {
    let errno = |what: &'static str| move |e: ultar_sys::Errno| format!("{what} {e:?}");
    sys_cell::mount_proc(&area.join("proc")).map_err(errno("proc"))?;
    sys_cell::mount_tmpfs(&area.join("tmp"), "size=2147483648,mode=1777")
        .map_err(errno("tmpfs"))?;
    let dev = area.join("dev");
    sys_cell::mount_tmpfs(&dev, "size=65536,mode=0755").map_err(errno("dev"))?;
    for node in sys_cell::DEV_NODES {
        let at = dev.join(node);
        std::fs::File::create(&at).map_err(|e| e.to_string())?;
        if sys_cell::bind(&Path::new(sys_cell::DEV).join(node), &at, BindMode::Device).is_err() {
            // the Ultar kernel cannot bind a single node yet: its gated device tree
            sys_cell::detach(&dev).map_err(errno("dev detach"))?;
            sys_cell::mount_devtmpfs(&dev).map_err(errno("devtmpfs"))?;
            break;
        }
    }
    Ok(())
}

/// `e` with how far the new prefix got.
fn with_prefix(e: String) -> String {
    let made: Vec<String> = ["system.reg", "drive_c/windows/system32/kernel32.dll"]
        .iter()
        .filter(|p| Path::new("/tmp/wine").join(p).exists())
        .map(|p| (*p).to_owned())
        .collect();
    format!(
        "{e} [prefix: {}]",
        if made.is_empty() {
            "-".into()
        } else {
            made.join(", ")
        }
    )
}

/// Runs a program of the area for at most `secs`; its output (stdout and stderr) when it ends
/// with 0.
fn run_for(program: &[&str], secs: u64) -> Result<String, String> {
    let mut child = wine_command(program).spawn().map_err(|e| e.to_string())?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("no output pipes".into());
    };
    // every line goes to the console at once (a step that hangs still shows what Wine said; the
    // verdicts come only at the end) and into the text the step is judged by
    let text = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let shown = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let start = std::time::Instant::now();
    let pipe = |r: Box<dyn std::io::Read + Send>| {
        let (text, shown) = (text.clone(), shown.clone());
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(r).lines().map_while(Result::ok) {
                if shown.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 6000 {
                    println!(
                        "FOREIGN-WINE-OUT: {:.1} s: {}",
                        start.elapsed().as_secs_f32(),
                        line.get(..line.len().min(240)).unwrap_or(&line)
                    );
                }
                if let Ok(mut t) = text.lock() {
                    t.push_str(&line);
                    t.push('\n');
                }
            }
        })
    };
    let readers = [pipe(Box::new(out)), pipe(Box::new(err))];
    let end = start + Duration::from_secs(secs);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if std::time::Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    if status.is_some() {
        for r in readers {
            let _ = r.join();
        }
    }
    let text = text.lock().map(|t| t.clone()).unwrap_or_default();
    match status {
        Some(s) if s.success() => Ok(text),
        Some(s) => Err(format!("exit {:?}: {}", s.code(), tail(&text))),
        None => Err(format!("still running after {secs} s: {}", tail(&text))),
    }
}

/// The command for a program of the area: a clean environment with the prefix in `/tmp/wine`,
/// output piped.
fn wine_command(program: &[&str]) -> Command {
    // more Wine channels for a search (foreign-e2e.sh WINEDEBUG_EXTRA=…): one line in the area
    let debug = std::fs::read_to_string("/opt/ultar-test/winedebug")
        .map(|extra| format!("err+all,warn-all,fixme-all,{}", extra.trim()))
        .unwrap_or_else(|_| "err+all,warn-all,fixme-all".into());
    let prefix = if FRESH.load(Ordering::Relaxed) {
        "/tmp/wine-boot"
    } else {
        "/tmp/wine"
    };
    let mut command = Command::new(program[0]);
    command
        .args(&program[1..])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/tmp")
        // no TMPDIR: Ubuntu's Wine 10 server breaks with it (as in ultar-wine-app)
        .env("WINEPREFIX", prefix)
        // Wine's own errors, not its notes about what it does not implement
        .env("WINEDEBUG", debug)
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    command
}

/// The last lines of a program's output, short enough for one report line.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut t = lines[lines.len().saturating_sub(3)..].join(" | ");
    if t.len() > 300 {
        let mut cut = t.len() - 300;
        while !t.is_char_boundary(cut) {
            cut += 1;
        }
        t = t[cut..].to_owned();
    }
    t
}
