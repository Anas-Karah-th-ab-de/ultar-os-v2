//! The spec file of an installation without a screen ([`crate::headless`]): one `key = value` per
//! line (UTF-8, at most [`MAX_SPEC_BYTES`]), empty lines and lines starting with `#` are skipped.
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
//!                          required for the remote installation, `headless`)
//! assistant = stick        the assistant with the model pack from the stick (`ultar-models/`) that
//!                          suits this machine best; without one nothing is installed. Default off:
//!                          it is set up later in Settings › Assistant
//! ```
//!
//! `disk = *` (with `erase = *`) picks the one offered disk that holds the partition named under
//! `require` – the disk names of the installation medium need not be known (Linux and the Ultar
//! kernel number disks differently). No such disk or more than one: nothing is installed.
//!
//! A key given twice, an unknown key or an unknown choice is refused: a spec that is not
//! understood as a whole installs nothing. The file holds a password in clear text
//! ([`scrub_spec`]).

use crate::secret::Secret;
use crate::wizard::{KEYBOARDS, TIMEZONES};
use std::path::Path;

/// Largest spec file read.
pub const MAX_SPEC_BYTES: usize = 16 * 1024;
/// The languages of the first step, in the wizard's order.
const LANGS: [&str; 3] = ["ar", "en", "de"];
/// Every key a spec may have.
const KEYS: [&str; 16] = [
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
    "assistant",
];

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
    /// What only a test installation asks for.
    pub lab: Lab,
}

/// What only a test installation asks for (all off by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lab {
    /// `encrypt = labor`: the data partition encrypted with the device chip and the known laboratory
    /// PIN (`ultar_slots::seal::LAB_PIN`), which a laboratory loader enters by itself when the start
    /// partition carries the marker – the remote installation needs no person at the start. Without
    /// it the data stays plain, as before.
    pub encrypt: bool,
    /// `lock = off`: the first account signs in by itself (`users.auto_login`); the account service
    /// allows it only on an encrypted, opened data partition or under a laboratory kernel.
    pub auto_login: bool,
    /// `assistant = stick`: the assistant with the model pack of the stick that suits the machine
    /// best, as the graphical installer preselects it (OFFEN-PLAN 5.14c).
    pub model: bool,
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
            lab: Lab {
                encrypt: choice("encrypt", &["off", "labor"])? == 1,
                auto_login: choice("lock", &["on", "off"])? == 1,
                model: choice("assistant", &["off", "stick"])? == 1,
            },
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
