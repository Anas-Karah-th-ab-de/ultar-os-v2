//! The command line of `ultar-accountd`.

use crate::link;
use std::path::PathBuf;

/// The kernel's control file of the encrypted data partition (`none`, `locked`, `open`).
pub const CRYPT_STATE: &str = ultar_hal_system::crypt::CONTROL;

/// Command line of `ultar-accountd`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// Bus socket.
    pub bus: PathBuf,
    /// The service's own directory.
    pub dir: PathBuf,
    /// Directory of the home folders.
    pub homes: PathBuf,
    /// `ids.toml` of the system.
    pub ids: PathBuf,
    /// Bus policy (who may set up the first account).
    pub policy: PathBuf,
    /// First and last id for people.
    pub uids: (u32, u32),
    /// Log service socket.
    pub log_socket: Option<PathBuf>,
    /// Bus token file.
    pub token_file: Option<PathBuf>,
    /// Start even as root (development).
    pub allow_root: bool,
    /// Host of the Ultar account server (default [`link::DEFAULT_SERVER`]).
    pub account_server: String,
    /// Where the mesh service reads the relay token (none: no relay).
    pub relay_token: Option<PathBuf>,
    /// The group the relay token is readable by (shared only with the mesh service).
    pub relay_group: Option<u32>,
    /// Where the mesh service publishes its public key (none: its key is not bound).
    pub mesh_key: Option<PathBuf>,
    /// Where the mesh service reads the binding of its key to the device key.
    pub mesh_binding: Option<PathBuf>,
    /// The kernel's state of the encrypted data partition (automatic sign-in only with `open`).
    pub crypt_state: PathBuf,
}

/// Why the command line was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageError;

impl std::fmt::Display for UsageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid options")
    }
}

impl std::error::Error for UsageError {}

#[derive(Default)]
struct Raw {
    bus: Option<PathBuf>,
    dir: Option<PathBuf>,
    homes: Option<PathBuf>,
    ids: Option<PathBuf>,
    policy: Option<PathBuf>,
    log_socket: Option<PathBuf>,
    token_file: Option<PathBuf>,
    uids: (u32, u32),
    allow_root: bool,
    account_server: Option<String>,
    relay_token: Option<PathBuf>,
    relay_group: Option<u32>,
    mesh_key: Option<PathBuf>,
    mesh_binding: Option<PathBuf>,
    crypt_state: Option<PathBuf>,
}

/// Reads the command line (`None`: help).
pub fn parse(
    words: impl IntoIterator<Item = String>,
    env_socket: Option<String>,
) -> Result<Option<Args>, UsageError> {
    let mut raw = Raw {
        bus: env_socket.filter(|s| !s.is_empty()).map(PathBuf::from),
        uids: (1000, 19_999),
        ..Raw::default()
    };
    let mut it = words.into_iter();
    while let Some(word) = it.next() {
        let mut value = || it.next().ok_or(UsageError);
        let mut path = || value().map(PathBuf::from);
        match word.as_str() {
            "--help" | "-h" => return Ok(None),
            "--bus" => raw.bus = Some(path()?),
            "--dir" => raw.dir = Some(path()?),
            "--homes" => raw.homes = Some(path()?),
            "--ids" => raw.ids = Some(path()?),
            "--policy" => raw.policy = Some(path()?),
            "--log-socket" => raw.log_socket = Some(path()?),
            "--token-file" => raw.token_file = Some(path()?),
            "--account-server" => raw.account_server = Some(value()?),
            "--relay-token" => raw.relay_token = Some(path()?),
            "--mesh-key" => raw.mesh_key = Some(path()?),
            "--mesh-binding" => raw.mesh_binding = Some(path()?),
            "--crypt-state" => raw.crypt_state = Some(path()?),
            "--relay-group" => {
                raw.relay_group = Some(value()?.parse().map_err(|_| UsageError)?);
            }
            "--uids" => {
                let v = value()?;
                let (a, b) = v.split_once('-').ok_or(UsageError)?;
                raw.uids = (
                    a.parse().map_err(|_| UsageError)?,
                    b.parse().map_err(|_| UsageError)?,
                );
            }
            "--allow-root" => raw.allow_root = true,
            _ => return Err(UsageError),
        }
    }
    finish(raw).map(Some)
}

fn finish(raw: Raw) -> Result<Args, UsageError> {
    let args = Args {
        bus: raw.bus.ok_or(UsageError)?,
        dir: raw.dir.ok_or(UsageError)?,
        homes: raw.homes.ok_or(UsageError)?,
        ids: raw.ids.ok_or(UsageError)?,
        policy: raw.policy.ok_or(UsageError)?,
        uids: raw.uids,
        log_socket: raw.log_socket,
        token_file: raw.token_file,
        allow_root: raw.allow_root,
        account_server: raw
            .account_server
            .unwrap_or_else(|| link::DEFAULT_SERVER.to_owned()),
        relay_token: raw.relay_token,
        relay_group: raw.relay_group,
        mesh_key: raw.mesh_key,
        mesh_binding: raw.mesh_binding,
        crypt_state: raw.crypt_state.unwrap_or_else(|| CRYPT_STATE.into()),
    };
    let paths = [&args.bus, &args.dir, &args.homes, &args.ids, &args.policy];
    let ids_ok = args.uids.0 >= 1000 && args.uids.0 <= args.uids.1 && args.uids.1 < 20_000;
    let abs = paths.iter().all(|p| p.is_absolute())
        && args
            .log_socket
            .iter()
            .chain(&args.token_file)
            .chain(&args.relay_token)
            .chain(&args.mesh_key)
            .chain(&args.mesh_binding)
            .chain(Some(&args.crypt_state))
            .all(|p| p.is_absolute())
        && !args.account_server.is_empty();
    (abs && ids_ok).then_some(args).ok_or(UsageError)
}

#[cfg(test)]
#[path = "daemon_tests.rs"]
mod tests;
