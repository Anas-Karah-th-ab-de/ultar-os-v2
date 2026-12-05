//! `ultar-ident` – device identification on the command line (`docs/DEVICE-IDENTITY.md` §12).
//!
//! ```text
//! ultar-ident publish [--accept]   boot step: create the secret, check anchors, publish the code
//! ultar-ident show                 device code, manufacturer serial, anchor state
//! ultar-ident app <package-id>     per-app id
//! ultar-ident check <text>         is <text> a valid device code or serial number?
//! options: --state <dir>  --run <dir>  --kernel <file>  --serial <file>
//! ```
//! Exit codes: 0 ok, 1 usage/invalid, 2 i/o error, 3 anchors say "other hardware" (not stored).

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_ident::{
    app_id, AnchorCheck, AnchorSet, DeviceCode, Secret, SerialNumber, ANCHORS_FILE,
    ANCHOR_STATE_FILE, CODE_FILE, KERNEL_ANCHORS, RUN_DIR, SECRET_FILE, SERIAL_FILE, STATE_DIR,
};

struct Paths {
    state: PathBuf,
    run: PathBuf,
    kernel: PathBuf,
    serial: PathBuf,
}

fn usage() -> ExitCode {
    eprintln!("usage: ultar-ident publish [--accept] | show | app <package-id> | check <text>");
    ExitCode::from(1)
}

fn write_file(path: &Path, text: &str, mode: u32) -> io::Result<()> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, text)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(&tmp, path)
}

fn serial(paths: &Paths) -> Option<SerialNumber> {
    SerialNumber::parse(&fs::read_to_string(&paths.serial).ok()?)
}

fn publish(paths: &Paths, accept: bool) -> io::Result<ExitCode> {
    let secret = Secret::load_or_create(&paths.state.join(SECRET_FILE))?;
    let stored_path = paths.state.join(ANCHORS_FILE);
    let stored = AnchorSet::parse(&fs::read_to_string(&stored_path).unwrap_or_default());
    let current = AnchorSet::from_kernel(
        &fs::read_to_string(&paths.kernel).unwrap_or_default(),
        &secret,
    );
    let verdict = stored.check(&current);
    let store = !current.is_empty()
        && (accept || !matches!(verdict, AnchorCheck::Foreign(_) | AnchorCheck::Same));
    if store {
        write_file(&stored_path, &current.to_text(), 0o600)?;
    }
    fs::create_dir_all(&paths.run)?;
    fs::set_permissions(&paths.run, fs::Permissions::from_mode(0o755))?;
    write_file(
        &paths.run.join(CODE_FILE),
        &format!("{}\n", DeviceCode::of(&secret)),
        0o644,
    )?;
    write_file(
        &paths.run.join(ANCHOR_STATE_FILE),
        &format!("{}\n", verdict.line()),
        0o644,
    )?;
    println!("anchors={}", verdict.line());
    Ok(match verdict {
        AnchorCheck::Foreign(_) if !accept => ExitCode::from(3),
        _ => ExitCode::SUCCESS,
    })
}

fn show(paths: &Paths) -> io::Result<ExitCode> {
    let code = match fs::read_to_string(paths.run.join(CODE_FILE)) {
        Ok(text) => text.trim().to_string(),
        Err(_) => DeviceCode::of(&Secret::load(&paths.state.join(SECRET_FILE))?).to_string(),
    };
    println!("code={code}");
    if let Some(s) = serial(paths) {
        println!("serial={s}");
    }
    if let Ok(state) = fs::read_to_string(paths.run.join(ANCHOR_STATE_FILE)) {
        println!("anchors={}", state.trim());
    }
    Ok(ExitCode::SUCCESS)
}

fn run(args: &[String]) -> io::Result<ExitCode> {
    let mut paths = Paths {
        state: STATE_DIR.into(),
        run: RUN_DIR.into(),
        kernel: KERNEL_ANCHORS.into(),
        serial: SERIAL_FILE.into(),
    };
    let (mut words, mut accept, mut it) = (Vec::new(), false, args.iter());
    while let Some(arg) = it.next() {
        let mut path = || {
            it.next()
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::other("missing path"))
        };
        match arg.as_str() {
            "--state" => paths.state = path()?,
            "--run" => paths.run = path()?,
            "--kernel" => paths.kernel = path()?,
            "--serial" => paths.serial = path()?,
            "--accept" => accept = true,
            _ => words.push(arg.as_str()),
        }
    }
    match words.as_slice() {
        ["publish"] => publish(&paths, accept),
        ["show"] => show(&paths),
        ["app", package] => {
            println!(
                "{}",
                app_id(&Secret::load(&paths.state.join(SECRET_FILE))?, package)
            );
            Ok(ExitCode::SUCCESS)
        }
        ["check", text] => Ok(if let Some(c) = DeviceCode::parse(text) {
            println!("device-code {c}");
            ExitCode::SUCCESS
        } else if let Some(s) = SerialNumber::parse(text) {
            println!("serial {s}");
            ExitCode::SUCCESS
        } else {
            println!("invalid");
            ExitCode::from(1)
        }),
        _ => Ok(usage()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run(&args).unwrap_or_else(|e| {
        eprintln!("ultar-ident: {e}");
        ExitCode::from(2)
    })
}
