//! `ultar-ident` – device identification on the command line (`docs/DEVICE-IDENTITY.md` §12).
//!
//! ```text
//! ultar-ident publish [--accept] [--group <gid>] [--boot]
//!                                  boot step: open (or create) the secret, check anchors, publish
//!                                  the code and this start's copy of the secret
//! ultar-ident show                 device code, manufacturer serial, anchor state
//! ultar-ident app <package-id>     per-app id
//! ultar-ident check <text>         is <text> a valid device code or serial number?
//! ultar-ident request              what the production line certifies: this machine's key
//! ultar-ident accept <file>        checks the manufacturer's certificate and keeps it
//! ultar-ident prove <text>         this machine's answer to somebody's question (hexadecimal)
//! options: --state <dir>  --run <dir>  --kernel <file>  --tpm-key <file>  --roots <dir>
//! ```
//! On the disk the secret is encrypted under a key of the machine's TPM (`ultar_ident::rest`); a
//! machine without one keeps it in a file of root alone.
//!
//! `--group <gid>`: the copy in the run folder becomes readable by that group (`0640`; the app
//! launcher's group `ident`, which derives the per-app ids). `--boot`: the start goes on whatever
//! happens – other hardware and errors are reported on standard error, the exit code stays 0
//! (services ordered after this step wait for its success; the launcher starts apps without a
//! per-app id then).
//!
//! Exit codes: 0 ok, 1 usage/invalid, 2 i/o error, 3 anchors say "other hardware" (not stored).

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_hal_system::SystemSource;
use ultar_ident::maker::{self, Certificate, Maker};
use ultar_ident::rest::{self, Identity, Origin};
use ultar_ident::{
    app_id, AnchorCheck, AnchorSet, DeviceCode, Secret, SerialNumber, TpmKey, ANCHOR_STATE_FILE,
    CERTIFICATE_FILE, CODE_FILE, ROOTS_DIR, RUN_DIR, SECRET_FILE, SERIAL_FILE, STATE_DIR,
};

struct Paths {
    state: PathBuf,
    run: PathBuf,
    /// File with the kernel's anchor text; `None` = the running kernel (via the HAL).
    kernel: Option<PathBuf>,
    /// File with the kernel's TPM key; `None` = the running kernel.
    tpm_key: Option<PathBuf>,
    roots: PathBuf,
}

/// Options of `publish`.
#[derive(Default)]
struct Publish {
    accept: bool,
    group: Option<u32>,
    boot: bool,
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: ultar-ident publish [--accept] [--group <gid>] [--boot] | show | app <package-id> \
         | check <text> | request | accept <file> | prove <text>"
    );
    ExitCode::from(1)
}

fn write_file(path: &Path, text: &str, mode: u32) -> io::Result<()> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, text)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(&tmp, path)
}

/// The certificate in `file`, checked down from the roots of the image and against this machine,
/// and its text.
fn certificate(paths: &Paths, file: &Path) -> io::Result<(Certificate, String)> {
    let text = fs::read_to_string(file)?;
    let found = maker::check(&text, &maker::roots(&paths.roots)).map_err(io::Error::other)?;
    this_maker(paths)?.owns(&found).map_err(io::Error::other)?;
    Ok((found, text))
}

/// The key of this machine towards the manufacturer: only with a TPM.
fn this_maker(paths: &Paths) -> io::Result<Maker> {
    tpm_key(paths)
        .map(|key| Maker::of(&key))
        .ok_or_else(|| io::Error::other("no TPM key: this machine cannot prove itself"))
}

/// The serial number of this start: published only when the certificate holds.
fn publish_serial(paths: &Paths) -> io::Result<()> {
    let file = paths.run.join(SERIAL_FILE);
    match certificate(paths, &paths.state.join(CERTIFICATE_FILE)) {
        Ok((found, _)) => write_file(&file, &format!("{}\n", found.serial), 0o644),
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("ultar-ident: manufacturer certificate not used: {e}");
            }
            match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
}

fn kernel_anchors(paths: &Paths) -> Option<String> {
    match &paths.kernel {
        Some(file) => fs::read_to_string(file).ok(),
        None => SystemSource::at(Path::new("/")).identity_anchors(),
    }
}

fn tpm_key(paths: &Paths) -> Option<TpmKey> {
    let text = match &paths.tpm_key {
        Some(file) => fs::read_to_string(file).ok(),
        None => SystemSource::at(Path::new("/")).identity_key(),
    };
    TpmKey::parse(&text?)
}

/// The identity on the disk, opened with this machine's TPM key when it has one.
fn identity(paths: &Paths) -> io::Result<Identity> {
    rest::obtain(&paths.state, tpm_key(paths).as_ref())
}

/// The secret of this start: the copy the boot step handed out, else the one on the disk.
fn secret(paths: &Paths) -> io::Result<Secret> {
    match Secret::load(&paths.run.join(SECRET_FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(identity(paths)?.secret),
        other => other,
    }
}

fn publish(paths: &Paths, options: &Publish) -> io::Result<ExitCode> {
    let accept = options.accept;
    let Identity {
        secret,
        origin,
        anchors: stored_path,
    } = identity(paths)?;
    if origin == Origin::Moved {
        eprintln!("ultar-ident: sealed for another TPM - this machine gets an identity of its own");
    }
    let stored = AnchorSet::parse(&fs::read_to_string(&stored_path).unwrap_or_default());
    let current = AnchorSet::from_kernel(&kernel_anchors(paths).unwrap_or_default(), &secret);
    let verdict = stored.check(&current);
    let store = !current.is_empty()
        && (accept || !matches!(verdict, AnchorCheck::Foreign(_) | AnchorCheck::Same));
    if store {
        write_file(&stored_path, &current.to_text(), 0o600)?;
    }
    fs::create_dir_all(&paths.run)?;
    fs::set_permissions(&paths.run, fs::Permissions::from_mode(0o755))?;
    secret.hand_out(&paths.run.join(SECRET_FILE), options.group)?;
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
    publish_serial(paths)?;
    println!("anchors={}", verdict.line());
    let kept = match origin {
        Origin::Plain => "plain",
        _ => "tpm",
    };
    println!("secret={kept}");
    Ok(match verdict {
        AnchorCheck::Foreign(_) if !accept => ExitCode::from(3),
        _ => ExitCode::SUCCESS,
    })
}

/// The boot step never holds the start back: what went wrong is said, the exit code is 0.
fn boot(result: io::Result<ExitCode>) -> ExitCode {
    match result {
        Ok(code) if code == ExitCode::SUCCESS => {}
        Ok(_) => eprintln!("ultar-ident: other hardware; start goes on, anchors kept"),
        Err(e) => eprintln!("ultar-ident: {e}; start goes on without a device code"),
    }
    ExitCode::SUCCESS
}

fn show(paths: &Paths) -> io::Result<ExitCode> {
    let code = match fs::read_to_string(paths.run.join(CODE_FILE)) {
        Ok(text) => text.trim().to_string(),
        Err(_) => DeviceCode::of(&secret(paths)?).to_string(),
    };
    println!("code={code}");
    if let Ok(serial) = fs::read_to_string(paths.run.join(SERIAL_FILE)) {
        println!("serial={}", serial.trim());
    }
    if let Ok(state) = fs::read_to_string(paths.run.join(ANCHOR_STATE_FILE)) {
        println!("anchors={}", state.trim());
    }
    Ok(ExitCode::SUCCESS)
}

/// Keeps the manufacturer's certificate, once it was checked.
fn accept(paths: &Paths, file: &Path) -> io::Result<ExitCode> {
    let (found, text) = certificate(paths, file)?;
    write_file(&paths.state.join(CERTIFICATE_FILE), &text, 0o644)?;
    publish_serial(paths)?;
    println!("serial={}", found.serial);
    Ok(ExitCode::SUCCESS)
}

/// The command line: paths, the options of `publish`, the words.
fn command_line(args: &[String]) -> io::Result<(Paths, Publish, Vec<&str>)> {
    let mut paths = Paths {
        state: STATE_DIR.into(),
        run: RUN_DIR.into(),
        kernel: None,
        tpm_key: None,
        roots: ROOTS_DIR.into(),
    };
    let (mut words, mut options, mut it) = (Vec::new(), Publish::default(), args.iter());
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .ok_or_else(|| io::Error::other(format!("{arg}: missing value")))
        };
        match arg.as_str() {
            "--state" => paths.state = value()?.into(),
            "--run" => paths.run = value()?.into(),
            "--kernel" => paths.kernel = Some(value()?.into()),
            "--tpm-key" => paths.tpm_key = Some(value()?.into()),
            "--roots" => paths.roots = value()?.into(),
            "--group" => {
                let gid = value()?
                    .parse()
                    .map_err(|_| io::Error::other("bad --group"))?;
                options.group = Some(gid);
            }
            "--accept" => options.accept = true,
            "--boot" => options.boot = true,
            _ => words.push(arg.as_str()),
        }
    }
    Ok((paths, options, words))
}

fn run(args: &[String]) -> io::Result<ExitCode> {
    let (paths, options, words) = command_line(args)?;
    match words.as_slice() {
        ["publish"] if options.boot => Ok(boot(publish(&paths, &options))),
        ["publish"] => publish(&paths, &options),
        ["show"] => show(&paths),
        ["app", package] => {
            println!("{}", app_id(&secret(&paths)?, package));
            Ok(ExitCode::SUCCESS)
        }
        ["request"] => {
            print!("{}", this_maker(&paths)?.request());
            Ok(ExitCode::SUCCESS)
        }
        ["accept", file] => accept(&paths, Path::new(file)),
        ["prove", question] => {
            println!("{}", this_maker(&paths)?.prove(question));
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
