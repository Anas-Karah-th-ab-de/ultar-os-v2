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

fn main() {
    let mut bin = PathBuf::from("/bin");
    let mut app = PathBuf::from("/data/app");
    let mut data = PathBuf::from("/data/office");
    let mut areas = PathBuf::from("/data/areas");
    let mut uri = None;
    let mut draw = 60u64;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().unwrap_or_default();
        match arg.as_str() {
            "--bin" => bin = value.into(),
            "--app" => app = value.into(),
            "--data" => data = value.into(),
            "--areas" => areas = value.into(),
            "--uri" => uri = Some(value),
            "--draw" => draw = value.parse().unwrap_or(draw),
            other => {
                println!("OFFICE-KERN: FEHLER unknown argument {other}");
                return;
            }
        }
    }
    let _ = std::fs::create_dir_all("/tmp/office-kern");
    let _ = std::fs::create_dir_all(&data);
    println!("OFFICE-KERN: start");

    // 1) Without a window: the program itself answers through the package's loader and libraries.
    let lib = app.join("assets/runtime/lib");
    let version = command(&lib.join("ld-linux-x86-64.so.2"))
        .arg("--library-path")
        .arg(&lib)
        .arg(app.join("assets/libexec/ibisOffice"))
        .args(["--mcp", "--call", "app_get_version", "--args", "{}"])
        .env("HOME", &data)
        .stdin(Stdio::null())
        .output();
    match version {
        Ok(out) => println!(
            "OFFICE-KERN: version {} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            if out.status.success() { "ok".to_owned() } else { format!("({})", out.status) }
        ),
        Err(e) => println!("OFFICE-KERN: version did not run: {e}"),
    }

    // 2) The compositor on the screen.
    let compositor = command(&bin.join("ultar-compositor"))
        .args(["--socket", SOCKET, "--allow-root", "--lang", "ar", "--no-cursor"])
        .spawn();
    if let Err(e) = compositor {
        println!("OFFICE-KERN: FEHLER compositor did not start: {e}");
        return;
    }
    for _ in 0..300 {
        if Path::new(SOCKET).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !Path::new(SOCKET).exists() {
        println!("OFFICE-KERN: FEHLER no compositor socket");
        return;
    }

    // 3) The package's starter, with what the launcher gives a cell.
    let mut starter = command(&app.join("ultar-office-suite"));
    starter
        .env("ULTAR_COMPOSITOR", SOCKET)
        .env("ULTAR_APP_ID", "office-suite")
        .env("ULTAR_LANG", "ar")
        .env("ULTAR_AREAS", &areas)
        .env("ULTAR_OFFICE_APP", &app)
        .env("ULTAR_OFFICE_DATA", &data)
        .stdin(Stdio::null());
    if let Some(uri) = &uri {
        starter.env("ULTAR_OPEN_URI", uri);
    }
    let mut office = match starter.spawn() {
        Ok(office) => office,
        Err(e) => {
            println!("OFFICE-KERN: FEHLER starter did not start: {e}");
            return;
        }
    };
    for second in 0..draw {
        std::thread::sleep(Duration::from_secs(1));
        if let Ok(Some(status)) = office.try_wait() {
            println!("OFFICE-KERN: FEHLER the office ended after {second} s: {status}");
            return;
        }
    }
    println!("OFFICE-KERN: SHOT");
    std::thread::sleep(Duration::from_secs(60));
    match office.try_wait() {
        Ok(None) => println!("OFFICE-KERN: ALLES OK"),
        Ok(Some(status)) => println!("OFFICE-KERN: FEHLER the office ended: {status}"),
        Err(e) => println!("OFFICE-KERN: FEHLER {e}"),
    }
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
