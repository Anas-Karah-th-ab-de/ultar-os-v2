//! Installation without a screen (`ultar-install-headless`): the same [`Wizard`] the graphical
//! installer drives, fed from a spec file instead of clicks. Nothing here writes to a disk and
//! nothing here creates an [`EraseConfirmation`] on its own: [`confirm`] walks the wizard's
//! steps in order, fills in what the spec says, and asks the wizard for the confirmation on
//! the summary – with the erase box ticked only when the spec repeats the target's name under
//! `erase`. Every rule of the wizard (valid names, password length, disk large enough, target
//! is not the medium) therefore holds for an installation without a screen too.
//!
//! The spec file (UTF-8, at most [`MAX_SPEC_BYTES`]): one `key = value` per line, empty lines
//! and lines starting with `#` are skipped. Keys:
//!
//! ```text
//! disk      = nvme0n1      target, by the name it is offered under (required)
//! erase     = nvme0n1      the same name again: "erase this disk" (required)
//! user      = anas         account name (required)
//! password  = …            account password (required; only its Argon2id hash is written)
//! lang      = ar|en|de     default ar
//! keyboard  = ar+us|us|de  default ar+us
//! timezone  = Asia/Damascus …   one of the wizard's time zones, default the first
//! full_name = …            default empty
//! device    = ultar-pc     device name, default as in the wizard
//! ssh_key   = ssh-ed25519 …    public key for the developer access, default none
//! ssh       = on           switch the developer access on at the first start (with ssh_key)
//! require   = ultar-data   the target must hold a partition of this name now (optional here,
//!                          required for the remote installation, see below)
//! ```
//!
//! `disk = *` (with `erase = *`) picks the one offered disk that holds the partition named under
//! `require` – the disk names of the installation medium need not be known (Linux and the Ultar
//! kernel number disks differently). No such disk or more than one: nothing is installed.
//!
//! **Remote installation** (`ultar-installer-ui --auto NAME`, `docs/integration/installer-boot.md`):
//! a spec with this name on the medium's start partition makes the graphical installer install from
//! it without a screen and restart – only with `require`, so that it never erases a disk that does
//! not already carry what the spec names (e.g. the old Ultar disk beside another system).
//!
//! A key given twice, an unknown key or an unknown choice is refused: a spec that is not
//! understood as a whole installs nothing. The file holds a password in clear text: this is a
//! tool for test media only (the A/B gate), no product image carries the program or a spec.
//! People install with the graphical installer, which is not touched by this module.

use crate::engine::{DiskInfo, EraseConfirmation, Plan};
use crate::secret::Secret;
use crate::wizard::{Step, Wizard, KEYBOARDS, TIMEZONES};
use std::path::{Path, PathBuf};

/// Largest spec file read.
pub const MAX_SPEC_BYTES: usize = 16 * 1024;
/// The languages of the first step, in the wizard's order.
const LANGS: [&str; 3] = ["ar", "en", "de"];
/// Every key a spec may have.
const KEYS: [&str; 15] = [
    "disk",
    "erase",
    "user",
    "password",
    "lang",
    "keyboard",
    "timezone",
    "full_name",
    "device",
    "ssh_key",
    "require",
    "ssh",
    "remote",
    "encrypt",
    "lock",
];

/// Most disks taken from a disk directory.
pub const MAX_DISKS: usize = 32;

/// The entries of a disk directory (sorted by name), each a disk named after its entry – on the
/// Ultar kernel's installation medium `/dev/ultar/disk`, as `ultar-installer-ui --disks-dir`
/// reads it. `None` when the directory cannot be read.
pub fn disks_in(dir: &Path) -> Option<Vec<(PathBuf, String)>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .take(MAX_DISKS)
        .collect();
    names.sort();
    Some(names.into_iter().map(|n| (dir.join(&n), n)).collect())
}

/// What an installation without a screen is given.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// Name of the target disk (as offered).
    pub disk: String,
    /// The disk the spec allows to erase.
    pub erase: String,
    /// Index into the wizard's languages.
    pub lang: usize,
    /// Index into [`KEYBOARDS`].
    pub keyboard: usize,
    /// Index into [`TIMEZONES`].
    pub timezone: usize,
    /// Full name of the first account.
    pub full_name: String,
    /// Name of the first account.
    pub user: String,
    /// Device name (`None`: the wizard's default).
    pub device: Option<String>,
    /// Password of the first account.
    pub password: Secret,
    /// Public SSH key for the developer access.
    pub ssh_key: String,
    /// A partition the target must hold now (`None`: no such condition).
    pub require: Option<String>,
    /// `ssh = on`: the developer access switched on at the first start (needs `ssh_key`).
    pub ssh_on: bool,
    /// `remote = on` (only together with `ssh = on`): remote control for the developer
    /// (`sharing.remote_control`) on at the first start – a test machine of the owner is driven over
    /// SSH without a person switching it on after every installation (G1, 15.12.2026).
    pub remote_on: bool,
    /// `encrypt = labor`: the data partition encrypted with the device chip and the known laboratory
    /// PIN (`ultar_slots::seal::LAB_PIN`), which a laboratory loader enters by itself when the start
    /// partition carries the marker – the remote installation needs no person at the start. Without
    /// it the data stays plain, as before.
    pub encrypt_lab: bool,
    /// `lock = off`: the first account signs in by itself (`users.auto_login`); the account service
    /// allows it only on an encrypted, opened data partition or under a laboratory kernel.
    pub auto_login: bool,
}

/// `disk = *`: the one disk that holds the partition under `require`.
pub const ANY_DISK: &str = "*";

/// Why a spec was refused (line numbers start at 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecError {
    /// Longer than [`MAX_SPEC_BYTES`].
    TooLong,
    /// A line without `=`.
    Line(usize),
    /// A key the installer does not know.
    UnknownKey(usize),
    /// A key given twice.
    Twice(usize),
    /// A value that is none of the choices of its key.
    Choice(usize),
    /// A required key is missing or empty.
    Missing(&'static str),
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpecError::TooLong => write!(f, "spec longer than {MAX_SPEC_BYTES} bytes"),
            SpecError::Line(n) => write!(f, "line {n}: no key = value"),
            SpecError::UnknownKey(n) => write!(f, "line {n}: unknown key"),
            SpecError::Twice(n) => write!(f, "line {n}: key given twice"),
            SpecError::Choice(n) => write!(f, "line {n}: not one of the choices"),
            SpecError::Missing(key) => write!(f, "{key} missing"),
        }
    }
}

impl Spec {
    /// Reads a spec; refuses it as a whole when any line is not understood.
    pub fn parse(text: &str) -> Result<Spec, SpecError> {
        if text.len() > MAX_SPEC_BYTES {
            return Err(SpecError::TooLong);
        }
        let mut values: [Option<(usize, &str)>; KEYS.len()] = [None; KEYS.len()];
        for (n, line) in text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or(SpecError::Line(n))?;
            let slot = KEYS
                .iter()
                .position(|k| *k == key.trim())
                .ok_or(SpecError::UnknownKey(n))?;
            if values[slot].is_some() {
                return Err(SpecError::Twice(n));
            }
            values[slot] = Some((n, value.trim()));
        }
        let get = |key: &str| {
            KEYS.iter()
                .position(|k| *k == key)
                .and_then(|slot| values[slot])
        };
        let required = |key: &'static str| {
            get(key)
                .map(|(_, v)| v)
                .filter(|v| !v.is_empty())
                .ok_or(SpecError::Missing(key))
        };
        let choice = |key: &str, choices: &[&str]| match get(key) {
            None => Ok(0),
            Some((n, v)) => choices
                .iter()
                .position(|c| *c == v)
                .ok_or(SpecError::Choice(n)),
        };
        let text_of = |key: &str| get(key).map(|(_, v)| v.to_owned());
        Ok(Spec {
            disk: required("disk")?.to_owned(),
            erase: required("erase")?.to_owned(),
            user: required("user")?.to_owned(),
            password: Secret::new(required("password")?),
            lang: choice("lang", &LANGS)?,
            keyboard: choice("keyboard", &KEYBOARDS)?,
            timezone: choice("timezone", &TIMEZONES)?,
            full_name: text_of("full_name").unwrap_or_default(),
            device: text_of("device"),
            ssh_key: text_of("ssh_key").unwrap_or_default(),
            require: text_of("require").filter(|v| !v.is_empty()),
            ssh_on: choice("ssh", &["off", "on"])? == 1,
            remote_on: choice("remote", &["off", "on"])? == 1,
            encrypt_lab: choice("encrypt", &["off", "labor"])? == 1,
            auto_login: choice("lock", &["on", "off"])? == 1,
        })
    }
}

/// Why the wizard did not get to a confirmed installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadlessError {
    /// No offered disk has the name the spec gives.
    NoSuchDisk,
    /// `erase` does not name the target: the spec does not allow erasing it.
    EraseNotConfirmed,
    /// The wizard refused to leave a step (step, catalog key of the reason).
    Blocked(Step, &'static str),
    /// The target does not hold the partition under `require`, or `disk = *` without `require`.
    Required,
    /// `disk = *`: more than one disk holds the partition under `require`.
    Ambiguous,
}

impl std::fmt::Display for HeadlessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeadlessError::NoSuchDisk => write!(f, "the disk named in the spec is not offered"),
            HeadlessError::EraseNotConfirmed => write!(f, "erase does not name the target disk"),
            HeadlessError::Blocked(step, reason) => write!(f, "step {step:?} refused: {reason}"),
            HeadlessError::Required => {
                write!(f, "no offered disk holds the partition named under require")
            }
            HeadlessError::Ambiguous => {
                write!(
                    f,
                    "more than one disk holds the partition named under require"
                )
            }
        }
    }
}

/// Fills in what the page of `step` asks for.
fn fill(w: &mut Wizard, step: Step, spec: &Spec) -> Result<(), HeadlessError> {
    match step {
        Step::Language => w.prefs.lang = spec.lang,
        Step::Keyboard => w.prefs.keyboard = spec.keyboard,
        Step::TimeZone => w.prefs.timezone = spec.timezone,
        // the spec has no model choice: as before, the assistant is not part of a headless
        // installation (it is set up later in Settings › Assistant, OFFEN-PLAN 5.14c)
        Step::Components => {
            w.components
                .remove(&crate::components::Component::Assistant);
        }
        Step::Disk => w.choose_disk(target(&w.disks, spec)?),
        Step::Account => {
            w.account[0].clone_from(&spec.full_name);
            w.account[1].clone_from(&spec.user);
            if let Some(device) = &spec.device {
                w.account[2].clone_from(device);
            }
            w.account[3].clone_from(&spec.ssh_key);
            w.prefs.ssh_on = spec.ssh_on;
            w.prefs.remote_on = spec.ssh_on && spec.remote_on;
            w.prefs.auto_login = spec.auto_login;
            w.secrets.password = [spec.password.clone(), spec.password.clone()];
        }
        _ => {}
    }
    Ok(())
}

/// The index of the disk the spec names: by name, or with `disk = *` the one disk that holds the
/// partition under `require`; a named disk must hold it too when `require` is given.
pub fn target(disks: &[DiskInfo], spec: &Spec) -> Result<usize, HeadlessError> {
    let holds = |d: &DiskInfo| {
        spec.require
            .as_ref()
            .is_none_or(|p| d.partitions.iter().any(|n| n == p))
    };
    if spec.disk == ANY_DISK {
        if spec.require.is_none() {
            return Err(HeadlessError::Required);
        }
        let mut found = disks.iter().enumerate().filter(|(_, d)| holds(d));
        let (index, _) = found.next().ok_or(HeadlessError::Required)?;
        if found.next().is_some() {
            return Err(HeadlessError::Ambiguous);
        }
        return Ok(index);
    }
    let index = disks
        .iter()
        .position(|d| d.name == spec.disk)
        .ok_or(HeadlessError::NoSuchDisk)?;
    if !holds(&disks[index]) {
        return Err(HeadlessError::Required);
    }
    Ok(index)
}

/// Walks the wizard from its first step to the summary and confirms the installation there:
/// the plan to write and the confirmation for exactly its target. `report` hears every step
/// before it is left. Reads the disks, writes nothing.
pub fn confirm(
    spec: &Spec,
    source: PathBuf,
    disks: Vec<DiskInfo>,
    report: &mut dyn FnMut(Step),
) -> Result<(EraseConfirmation, Plan), HeadlessError> {
    if spec.erase != spec.disk {
        return Err(HeadlessError::EraseNotConfirmed);
    }
    let mut w = Wizard::new(source, disks);
    // the headless installer builds test images and the developer machine (make-vmware.sh): plain
    // data, as before; the graphical installer always encrypts (VS-1, docs/integration/installer-boot.md)
    w.encryption = crate::wizard::Encryption::None;
    if spec.encrypt_lab {
        let pin = std::str::from_utf8(ultar_slots::seal::LAB_PIN).unwrap_or_default();
        w.encryption = crate::wizard::Encryption::Tpm;
        w.secrets.passphrase = [Secret::new(pin), Secret::new(pin)];
    }
    while w.step != Step::Summary {
        let step = w.step;
        fill(&mut w, step, spec)?;
        report(step);
        w.advance()
            .map_err(|reason| HeadlessError::Blocked(step, reason))?;
    }
    report(Step::Summary);
    // the erase box of the summary: ticked because the spec names this very disk under `erase`
    w.erase_confirmed = true;
    w.confirm_install()
        .map_err(|reason| HeadlessError::Blocked(Step::Summary, reason))
}

/// The spec file's text (never more than a spec may be long, plus one byte to notice it).
pub fn read_spec(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|e| format!("spec: {}", e.kind()))?
        .take(MAX_SPEC_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("spec: {}", e.kind()))?;
    Ok(text)
}

/// Overwrites every `password` line of the spec file at `path` in place (same bytes, same length, then
/// `fsync`) with a comment: the clear-text password does not stay on the medium after it was read, and a
/// spec read a second time (the stick started again) is refused (`Missing("password")`) instead of
/// installing once more. In place rather than a new file, so that the medium's old clusters do not keep
/// the text (HW-13 part 2, G1 2026-12-21: the spec stayed on the stick, readable for every local user of the
/// installed system, register N-16). `Ok(n)`: lines overwritten.
pub fn scrub_spec(path: &Path) -> std::io::Result<usize> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_SPEC_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let (scrubbed, n) = scrub_password_lines(&bytes);
    if n > 0 {
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&scrubbed)?;
        file.sync_all()?;
    }
    Ok(n)
}

/// `bytes` with each line whose key is `password` replaced by `#` and spaces up to its old length.
pub fn scrub_password_lines(bytes: &[u8]) -> (Vec<u8>, usize) {
    let mut out = bytes.to_vec();
    let mut n = 0;
    let mut start = 0;
    while start < out.len() {
        let end = out[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(out.len(), |i| start + i);
        let line = String::from_utf8_lossy(&out[start..end]).into_owned();
        let is_password = line
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "password" && !line.trim_start().starts_with('#'));
        if is_password {
            let body_end = if end > start && out[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            out[start] = b'#';
            for b in &mut out[start + 1..body_end] {
                *b = b' ';
            }
            n += 1;
        }
        start = end + 1;
    }
    (out, n)
}

/// The log beside the spec: how a remote installation went.
pub const LOG_NAME: &str = "ultar-fern.log";
/// Largest log written.
const MAX_LOG_BYTES: u64 = 64 * 1024;
/// The line after which the target disk is no longer as it was.
pub const WRITING: &str = "writing";

/// The prepared log file beside the spec. Every line is written at once, in place and padded with spaces to
/// the length the file has: the kernel writes a file of `ULTAR-INSTALL` only at its own length (register
/// N-16), so `fern-stick.sh put` and the device check put an empty one (4 KiB of spaces) there – and an
/// installer that hangs or is ended leaves the last step it reached. What does not fit is cut at the front:
/// the reason stands at the end. An earlier start's lines stay: a medium started twice finds its password
/// blackened, and only the first start's lines tell why. The lines are the ones of the console – steps,
/// disks, partition names and the reason, never a value of the spec's `password`.
#[derive(Debug)]
pub struct Log {
    file: std::fs::File,
    len: usize,
    lines: Vec<String>,
}

impl Log {
    /// Opens the prepared file at `path`; an error when there is none (it is never created).
    pub fn open(path: &Path) -> std::io::Result<Log> {
        use std::io::Read;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?;
        let len = file.metadata()?.len();
        if len > MAX_LOG_BYTES {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut old = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_LOG_BYTES)
            .read_to_end(&mut old)?;
        let mut lines: Vec<String> = String::from_utf8_lossy(&old)
            .lines()
            .map(|l| l.trim_end().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        lines.push("--- start of the medium".to_owned());
        Ok(Log {
            file,
            len: len as usize,
            lines,
        })
    }

    /// Adds `line` and writes the file.
    pub fn add(&mut self, line: &str) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        self.lines.push(line.to_owned());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&log_bytes(&self.lines, self.len))?;
        self.file.sync_all()
    }
}

/// The last lines that fit into `len` bytes, then spaces and a line end.
fn log_bytes(lines: &[String], len: usize) -> Vec<u8> {
    let mut first = lines.len();
    let mut used = 1;
    while first > 0 && used + lines[first - 1].len() < len {
        used += lines[first - 1].len() + 1;
        first -= 1;
    }
    let mut out = Vec::with_capacity(len);
    for line in &lines[first..] {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    out.resize(len.saturating_sub(1), b' ');
    out.resize(len, b'\n');
    out
}

/// The catalog key that explains `reason` (an error of the remote installation): the key it names
/// itself (a step's or the engine's), otherwise the group it belongs to.
pub fn reason_key(reason: &str) -> &str {
    if let Some(at) = reason.find("installer.") {
        let key = &reason[at..];
        let end = key
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
            .unwrap_or(key.len());
        return key[..end].trim_end_matches('.');
    }
    if reason.starts_with("spec: ") {
        "installer.remote.spec"
    } else {
        "installer.remote.disk"
    }
}

/// Reads every offered disk and says one line for each: size and partition names, or why it cannot be
/// read (such a disk is not a target).
pub fn offered(disks: &[(PathBuf, String)], say: &mut dyn FnMut(String)) -> Vec<DiskInfo> {
    let mut found = Vec::new();
    for (path, name) in disks {
        match crate::engine::inspect(path, name) {
            Ok(d) => {
                say(format!(
                    "disk {name}: {} MiB, partitions {:?}",
                    d.bytes >> 20,
                    d.partitions
                ));
                found.push(d);
            }
            Err(e) => say(format!("disk {name}: not readable: {e}")),
        }
    }
    say(format!("disks offered: {}", found.len()));
    found
}

/// Installs what `spec` says from `source` onto one of `disks` (path, name): confirms through the
/// wizard, then writes. `say` hears one line per step, per tenth written and the disks offered.
/// Returns the number of partitions written.
pub fn install(
    spec: &Spec,
    source: PathBuf,
    disks: &[(PathBuf, String)],
    say: &mut dyn FnMut(String),
) -> Result<usize, String> {
    let disks = offered(disks, say);
    let mut steps = Vec::new();
    let confirmed = confirm(spec, source, disks, &mut |step| steps.push(step));
    for step in steps {
        say(format!("step={step:?}"));
    }
    let (confirmation, plan) = confirmed.map_err(|e| e.to_string())?;
    say(WRITING.to_owned());
    let mut tenth = 0;
    let mut progress = |done: u64, total: u64| {
        let now = done.saturating_mul(10) / total.max(1);
        if now > tenth {
            tenth = now;
            say(format!("written {} %", now * 10));
        }
    };
    crate::engine::write::execute(&plan, &confirmation, &mut progress)
        .map_err(|e| e.to_string())?;
    Ok(ultar_slots::install::parts(&plan.layout).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log keeps the file's length (the kernel writes the medium's start partition only so), ends with the
    /// reason also when it is too short for everything, and is not created where none was prepared.
    #[test]
    fn the_log_is_written_in_place_and_keeps_the_reason() {
        let dir = std::env::temp_dir().join(format!("fernlog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(LOG_NAME);
        let lines: Vec<String> = (0..40)
            .map(|i| format!("step={i}"))
            .chain(["failed: step Encryption refused: installer.reason.tpm".to_owned()])
            .collect();
        let write = |lines: &[String]| {
            let mut log = Log::open(&path)?;
            lines.iter().try_for_each(|l| log.add(l))
        };
        assert_eq!(
            write(&lines).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        for len in [4096usize, 100, 1, 0] {
            std::fs::write(&path, vec![b' '; len]).unwrap();
            write(&lines).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text.len(), len);
            assert_eq!(text.contains("installer.reason.tpm"), len >= 100, "{len}");
            assert_eq!(
                text.starts_with("--- start of the medium\nstep=0\n"),
                len == 4096,
                "{len}"
            );
        }
        // ended in the middle: the last step is there; the second start of the same medium adds its lines
        std::fs::write(&path, vec![b' '; 4096]).unwrap();
        write(&lines[..2]).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .trim_end()
            .ends_with("step=1"));
        write(&["failed: spec: password missing".to_owned()]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.len(), 4096);
        assert!(text.find("step=1") < text.find("password missing"), "{text}");
        assert_eq!(text.matches("--- start").count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_reason_has_a_text() {
        use crate::engine::EngineError;
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar);
        let reasons = [
            HeadlessError::Blocked(Step::Encryption, "installer.reason.tpm").to_string(),
            HeadlessError::NoSuchDisk.to_string(),
            HeadlessError::EraseNotConfirmed.to_string(),
            HeadlessError::Required.to_string(),
            HeadlessError::Ambiguous.to_string(),
            EngineError::TargetChanged.to_string(),
            EngineError::Gpt.to_string(),
            format!("spec: {}", SpecError::Missing("password")),
        ];
        for r in &reasons {
            assert!(tr.has(reason_key(r)), "{r}: {}", reason_key(r));
        }
        assert_eq!(reason_key(&reasons[0]), "installer.reason.tpm");
        assert_eq!(reason_key(&reasons[5]), "installer.error.target_changed");
        assert_eq!(reason_key(&reasons[7]), "installer.remote.spec");
    }

    const MINIMAL: &str = "disk = nvme0n1\nerase = nvme0n1\nuser = anas\npassword = 24680135792\n";

    #[test]
    fn the_password_line_is_overwritten_in_place_and_the_spec_no_longer_installs() {
        let text = "disk = *\nerase = *\nrequire = ultar-data\nuser = anas\npassword = geheim-12345\r\nlang = ar\n";
        let dir = std::env::temp_dir().join(format!("scrub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ultar-fern.conf");
        std::fs::write(&path, text).unwrap();
        assert!(Spec::parse(text).is_ok());
        assert_eq!(scrub_spec(&path).unwrap(), 1);
        let after = std::fs::read(&path).unwrap();
        assert_eq!(
            after.len(),
            text.len(),
            "same length: written over in place"
        );
        let after = String::from_utf8(after).unwrap();
        assert!(!after.contains("geheim"), "{after}");
        assert!(after.contains("user = anas") && after.contains("lang = ar"));
        assert_eq!(
            Spec::parse(&after).err(),
            Some(SpecError::Missing("password"))
        );
        // a second read changes nothing more
        assert_eq!(scrub_spec(&path).unwrap(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_comment_that_names_the_password_stays() {
        let (out, n) = scrub_password_lines(b"# password = in a comment\nuser = u\n");
        assert_eq!(n, 0);
        assert_eq!(out, b"# password = in a comment\nuser = u\n");
    }

    #[test]
    fn reads_the_required_keys_and_keeps_the_wizards_defaults() {
        let s = Spec::parse(MINIMAL).unwrap();
        assert_eq!((s.disk.as_str(), s.erase.as_str()), ("nvme0n1", "nvme0n1"));
        assert_eq!(s.user, "anas");
        assert_eq!((s.lang, s.keyboard, s.timezone), (0, 0, 0));
        assert_eq!(s.device, None);
        assert_eq!(s.password, Secret::new("24680135792"));
    }

    #[test]
    fn reads_choices_comments_and_values_with_an_equals_sign() {
        let text = format!(
            "# test medium\n\n{MINIMAL}lang=en\nkeyboard = de\ntimezone = UTC\nfull_name = Anas = K\ndevice = box-1\n"
        );
        let s = Spec::parse(&text).unwrap();
        assert_eq!((s.lang, s.keyboard, s.timezone), (1, 2, 5));
        assert_eq!(s.full_name, "Anas = K");
        assert_eq!(s.device.as_deref(), Some("box-1"));
    }

    fn disk(name: &str, parts: &[&str]) -> DiskInfo {
        DiskInfo {
            path: PathBuf::from(format!("/dev/ultar/disk/{name}")),
            name: name.to_owned(),
            bytes: 1 << 40,
            partitions: parts.iter().map(|p| (*p).to_owned()).collect(),
            table: None,
        }
    }

    #[test]
    fn the_target_holds_the_required_partition_and_star_picks_the_only_one() {
        let disks = [
            disk("nvme0n1", &["", "", ""]),
            disk("nvme1n1", &["ULTAR-EFI", "ultar-data"]),
        ];
        let spec = |text: &str| {
            Spec::parse(&format!("user = anas\npassword = 24680135792\n{text}")).unwrap()
        };
        let star = spec("disk = *\nerase = *\nrequire = ultar-data\n");
        assert_eq!(target(&disks, &star), Ok(1));
        // named: only when it holds the partition
        assert_eq!(
            target(
                &disks,
                &spec("disk = nvme1n1\nerase = nvme1n1\nrequire = ultar-data\n")
            ),
            Ok(1)
        );
        assert_eq!(
            target(
                &disks,
                &spec("disk = nvme0n1\nerase = nvme0n1\nrequire = ultar-data\n")
            ),
            Err(HeadlessError::Required)
        );
        // `*` never without `require`, never with two candidates, never with none
        assert_eq!(
            target(&disks, &spec("disk = *\nerase = *\n")),
            Err(HeadlessError::Required)
        );
        let two = [disk("a", &["ultar-data"]), disk("b", &["ultar-data"])];
        assert_eq!(target(&two, &star), Err(HeadlessError::Ambiguous));
        assert_eq!(target(&disks[..1], &star), Err(HeadlessError::Required));
        // without `require` a named disk is taken as before
        assert_eq!(
            target(&disks, &spec("disk = nvme0n1\nerase = nvme0n1\n")),
            Ok(0)
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        let with = |line: &str| Spec::parse(&format!("{MINIMAL}{line}\n"));
        assert_eq!(
            Spec::parse("disk = a\nerase = a\nuser = u\n"),
            Err(SpecError::Missing("password"))
        );
        assert_eq!(
            Spec::parse("disk = \nerase = a\nuser = u\npassword = p\n"),
            Err(SpecError::Missing("disk"))
        );
        assert_eq!(with("wipe = all"), Err(SpecError::UnknownKey(5)));
        assert_eq!(with("disk = sda"), Err(SpecError::Twice(5)));
        assert_eq!(with("lang = fr"), Err(SpecError::Choice(5)));
        assert_eq!(with("install now"), Err(SpecError::Line(5)));
        assert_eq!(
            Spec::parse(&"#".repeat(MAX_SPEC_BYTES + 1)),
            Err(SpecError::TooLong)
        );
    }
}
