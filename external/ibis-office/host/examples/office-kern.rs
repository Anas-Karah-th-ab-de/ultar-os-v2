//! Ultar Office on the Ultar kernel (tools/kern-test/office-kern.sh), where no shell runs programs side by side:
//! asks the office program for its version (no window: the loader, the C library and the program run), starts
//! `ultar-compositor` on the screen and then the package's starter with a document, as the launcher would.
//!
//!     office-kern --bin /bin --app /data/app --data /data/office --areas /data/areas [--uri files://…] [--draw 60]
//!
//! Lines: `OFFICE-KERN: version …`, `OFFICE-KERN: SHOT` (the host takes the screenshot now), and at the end
//! `OFFICE-KERN: ALLES OK` or `OFFICE-KERN: FEHLER …`.
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const SOCKET: &str = "/tmp/office-kern/compositor";

/// Fork + exec: the Ultar kernel releases a vfork parent only when the child exits; setting the (unchanged)
/// user id makes std fork. The test runs as root.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.uid(0);
    command
}

struct Run {
    bin: PathBuf,
    app: PathBuf,
    data: PathBuf,
    areas: PathBuf,
    uri: Option<String>,
    draw: u64,
}

fn arguments() -> Result<Run, String> {
    let mut run = Run {
        bin: "/bin".into(),
        app: "/data/app".into(),
        data: "/data/office".into(),
        areas: "/data/areas".into(),
        uri: None,
        draw: 60,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().unwrap_or_default();
        match arg.as_str() {
            "--bin" => run.bin = value.into(),
            "--app" => run.app = value.into(),
            "--data" => run.data = value.into(),
            "--areas" => run.areas = value.into(),
            "--uri" => run.uri = Some(value),
            "--draw" => run.draw = value.parse().unwrap_or(run.draw),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(run)
}

/// Without a window: the program itself answers through the package's loader and libraries.
fn version(run: &Run) {
    let lib = run.app.join("assets/runtime/lib");
    let answer = command(&lib.join("ld-linux-x86-64.so.2"))
        .arg("--library-path")
        .arg(&lib)
        .arg(run.app.join("assets/libexec/ibisOffice"))
        .args(["--mcp", "--call", "app_get_version", "--args", "{}"])
        .env("HOME", &run.data)
        .stdin(Stdio::null())
        .output();
    match answer {
        Ok(out) => println!(
            "OFFICE-KERN: version {} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            if out.status.success() {
                "ok".to_owned()
            } else {
                format!("({})", out.status)
            }
        ),
        Err(e) => println!("OFFICE-KERN: version did not run: {e}"),
    }
}

/// The compositor on the screen, until its socket is there.
fn compositor(run: &Run) -> Result<(), String> {
    command(&run.bin.join("ultar-compositor"))
        .args([
            "--socket",
            SOCKET,
            "--allow-root",
            "--lang",
            "ar",
            "--no-cursor",
        ])
        .spawn()
        .map_err(|e| format!("compositor did not start: {e}"))?;
    for _ in 0..300 {
        if Path::new(SOCKET).exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("no compositor socket".to_owned())
}

/// The package's starter, with what the launcher gives a cell; `SHOT` once it has run for the drawing time.
fn office(run: &Run) -> Result<(), String> {
    let mut starter = command(&run.app.join("ultar-office-suite"));
    starter
        .env("ULTAR_COMPOSITOR", SOCKET)
        .env("ULTAR_APP_ID", "office-suite")
        .env("ULTAR_POINTER_SHAPES", "1")
        .env("ULTAR_LANG", "ar")
        .env("ULTAR_AREAS", &run.areas)
        .env("ULTAR_OFFICE_APP", &run.app)
        .env("ULTAR_OFFICE_DATA", &run.data)
        .stdin(Stdio::null());
    if let Some(uri) = &run.uri {
        starter.env("ULTAR_OPEN_URI", uri);
    }
    let mut office = starter
        .spawn()
        .map_err(|e| format!("starter did not start: {e}"))?;
    for second in 0..run.draw {
        std::thread::sleep(Duration::from_secs(1));
        if let Ok(Some(status)) = office.try_wait() {
            return Err(format!("the office ended after {second} s: {status}"));
        }
    }
    println!("OFFICE-KERN: SHOT");
    std::thread::sleep(Duration::from_secs(60));
    match office.try_wait() {
        Ok(None) => Ok(()),
        Ok(Some(status)) => Err(format!("the office ended: {status}")),
        Err(e) => Err(e.to_string()),
    }
}

fn main() {
    let outcome = arguments().and_then(|run| {
        let _ = std::fs::create_dir_all("/tmp/office-kern");
        let _ = std::fs::create_dir_all(&run.data);
        println!("OFFICE-KERN: start");
        version(&run);
        compositor(&run)?;
        office(&run)
    });
    match outcome {
        Ok(()) => println!("OFFICE-KERN: ALLES OK"),
        Err(why) => println!("OFFICE-KERN: FEHLER {why}"),
    }
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
