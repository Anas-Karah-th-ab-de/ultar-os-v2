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
//! ```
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
const KEYS: [&str; 10] = [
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
}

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
}

impl std::fmt::Display for HeadlessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeadlessError::NoSuchDisk => write!(f, "the disk named in the spec is not offered"),
            HeadlessError::EraseNotConfirmed => write!(f, "erase does not name the target disk"),
            HeadlessError::Blocked(step, reason) => write!(f, "step {step:?} refused: {reason}"),
        }
    }
}

/// Fills in what the page of `step` asks for.
fn fill(w: &mut Wizard, step: Step, spec: &Spec) -> Result<(), HeadlessError> {
    match step {
        Step::Language => w.prefs.lang = spec.lang,
        Step::Keyboard => w.prefs.keyboard = spec.keyboard,
        Step::TimeZone => w.prefs.timezone = spec.timezone,
        Step::Disk => {
            let index = w
                .disks
                .iter()
                .position(|d| d.name == spec.disk)
                .ok_or(HeadlessError::NoSuchDisk)?;
            w.choose_disk(index);
        }
        Step::Account => {
            w.account[0].clone_from(&spec.full_name);
            w.account[1].clone_from(&spec.user);
            if let Some(device) = &spec.device {
                w.account[2].clone_from(device);
            }
            w.account[3].clone_from(&spec.ssh_key);
            w.secrets.password = [spec.password.clone(), spec.password.clone()];
        }
        _ => {}
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "disk = nvme0n1\nerase = nvme0n1\nuser = anas\npassword = 24680135792\n";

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
