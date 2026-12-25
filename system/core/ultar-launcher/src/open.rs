//! What a start may ask an app to open (the desktop shell's request): one
//! URI of a scheme the app's manifest declares. The launcher checks it
//! strictly and hands it to the app as data (`ULTAR_OPEN_URI`); it never
//! interprets it.

use crate::error::LaunchError;
use crate::instances::{Instance, Key};
use crate::launcher::{app_id, lock, Core, Launcher};
use crate::manifest::ManifestError;
use crate::plan::Room;
use std::fmt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ultar_bus::messages::launcher::MAX_URI;
use ultar_bus::messages::launcher::{InstanceState, Role, StartReply};

/// Environment variable with the URI for a fresh instance (not the command
/// line: other users can read command lines).
pub const OPEN_ENV: &str = "ULTAR_OPEN_URI";
/// Most schemes one manifest declares.
pub const MAX_SCHEMES: usize = 16;
/// Longest scheme name.
const MAX_SCHEME: usize = 32;

/// What the caller of a start asks for besides the app.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Opening {
    /// The compositor's activation token for the window.
    pub token: Option<u64>,
    /// A URI to open (checked with [`check`]).
    pub uri: Option<String>,
    /// Another window even when the app runs.
    pub new_window: bool,
}

/// Why a URI is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UriError {
    /// Empty or longer than `MAX_URI` bytes.
    Length,
    /// A control character (also line feeds, tabs, NUL, DEL).
    Control,
    /// No `scheme:` at its start, or a malformed scheme.
    Scheme,
    /// A scheme the app does not declare.
    Undeclared,
}

impl fmt::Display for UriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "launcher.uri.length",
            Self::Control => "launcher.uri.control",
            Self::Scheme => "launcher.uri.scheme",
            Self::Undeclared => "launcher.uri.undeclared",
        })
    }
}

impl std::error::Error for UriError {}

/// Whether `name` is a scheme name: a lower-case letter, then lower-case
/// letters, digits, `+ - .`, at most 32 bytes (RFC 3986, lower case only).
pub fn scheme_ok(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.len() <= MAX_SCHEME
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+-.".contains(b))
}

/// Whether `arg` may be an `[open] page_arg`: an option word (`--` and 1–30 lower-case
/// letters, digits or `-`).
pub fn page_arg_ok(arg: &str) -> bool {
    let Some(word) = arg.strip_prefix("--") else {
        return false;
    };
    (1..=30).contains(&word.len())
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !word.starts_with('-')
}

/// The page a URI names for an app with an `[open] page_arg`: the first part after
/// `<scheme>://` (`settings://network/vpn` → `network`), 1–32 lower-case letters, digits,
/// `_` or `-`. Anything else names no page (the app then opens at its start).
pub fn page(uri: &str) -> Option<&str> {
    let (_, rest) = uri.split_once("://")?;
    let page = rest.split(['/', '?', '#']).next()?;
    let ok = (1..=32).contains(&page.len())
        && page
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !page.starts_with('-');
    ok.then_some(page)
}

/// The `[open] schemes` of a manifest, checked.
pub fn schemes(names: Vec<String>) -> Result<Vec<String>, ManifestError> {
    if names.len() > MAX_SCHEMES || !names.iter().all(|n| scheme_ok(n)) {
        return Err(ManifestError::Permission);
    }
    Ok(names)
}

/// Whether `uri` is one the launcher may have checked: short, no control character, a scheme.
pub(crate) fn check_text(uri: &str) -> bool {
    let schemes: Vec<String> = uri.split(':').take(1).map(str::to_owned).collect();
    check(uri, &schemes).is_ok()
}

/// Checks `uri` against the app's declared `schemes`.
pub fn check(uri: &str, schemes: &[String]) -> Result<(), UriError> {
    if uri.is_empty() || uri.len() > MAX_URI {
        return Err(UriError::Length);
    }
    if uri.chars().any(char::is_control) {
        return Err(UriError::Control);
    }
    let (scheme, _) = uri.split_once(':').ok_or(UriError::Scheme)?;
    if !scheme_ok(scheme) {
        return Err(UriError::Scheme);
    }
    if !schemes.iter().any(|s| s == scheme) {
        return Err(UriError::Undeclared);
    }
    Ok(())
}

/// Where further windows of a running app are asked for ([`crate::cell::more`]), and the memory
/// they get.
#[derive(Debug)]
pub(crate) struct Further {
    cell: UnixStream,
    /// The app's memory group.
    group: Option<PathBuf>,
    room: Room,
    /// Windows asked for since the app started, the first one included. The launcher does not
    /// learn which of them are closed: the room grows and goes back when the app ends.
    pub(crate) windows: u64,
}

impl Further {
    /// Another window is another process with its own copy of everything: with the room of one
    /// window the kernel would end the app at the third or fourth, unsaved work and all.
    fn make_room(&mut self) {
        self.windows = (self.windows + 1).min(crate::cell::more::MAX_MORE as u64 + 1);
        if let Some(group) = &self.group {
            let bytes = self.room.of(self.windows).to_string();
            let _ = std::fs::write(group.join("memory.max"), bytes);
        }
    }
}

impl Instance {
    /// Asks the running cell for a further window; `false`: it takes none.
    pub(crate) fn open_more(&mut self, opening: &Opening) -> bool {
        use std::io::Write;
        let running = matches!(self.state, InstanceState::Starting | InstanceState::Running);
        let Some(further) = self.more.as_mut().filter(|_| running) else {
            return false;
        };
        further.make_room();
        let cell = &mut further.cell;
        let more = crate::cell::more::More {
            token: opening.token.unwrap_or(0),
            uri: opening.uri.clone(),
        };
        let line = more.render();
        let sent = cell.write(line.as_bytes()).is_ok_and(|n| n == line.len());
        if !sent {
            // half a line must not run into the next one
            self.more = None;
        }
        sent
    }
}

impl Core {
    /// Checks a URI against the app's manifest (and that only a window is
    /// asked to open one). Returns whether the app opens more windows.
    pub(crate) fn check_opening(&self, key: &Key, opening: &Opening) -> Result<bool, LaunchError> {
        if opening.uri.is_none() && !opening.new_window {
            return Ok(false);
        }
        self.installed(&key.0)?;
        let manifest = self.manifest(&key.0)?;
        if let Some(uri) = &opening.uri {
            if key.1 != Role::Ui {
                return Err(LaunchError::Invalid);
            }
            check(uri, &manifest.open.schemes).map_err(|_| LaunchError::Invalid)?;
        }
        Ok(manifest.open.multi_window)
    }
}

impl Launcher {
    /// The cell of `key` takes further windows over `cell`; `room`: the memory of one.
    pub(crate) fn takes_more(&self, key: &Key, generation: u64, cell: UnixStream, room: Room) {
        let mut core = lock(&self.core);
        let instance = core.instances.get_mut(key);
        if let Some(i) = instance.filter(|i| i.generation == generation) {
            // the role's group lies in the app's, which has the limits (`plan.rs`)
            let group = i.group.as_ref().and_then(|role| role.parent());
            i.more = Some(Further {
                cell,
                group: group.map(Path::to_owned),
                room,
                windows: 1,
            });
        }
    }

    /// Starts `role` of `app`; a running instance is reported, not started
    /// twice. `token`: the compositor's activation token for the window.
    pub fn start(
        self: &Arc<Self>,
        app: &str,
        role: Role,
        token: Option<u64>,
    ) -> Result<StartReply, LaunchError> {
        let opening = Opening {
            token,
            ..Opening::default()
        };
        self.start_opening(app, role, &opening)
    }

    /// Starts `role` of `app` to open `opening` (a URI, another window).
    pub fn start_opening(
        self: &Arc<Self>,
        app: &str,
        role: Role,
        opening: &Opening,
    ) -> Result<StartReply, LaunchError> {
        let key = (app_id(app)?, role);
        let started = self.start_key(key.clone(), opening, false);
        if !matches!(started, Err(LaunchError::NoOpen)) || !self.hand_to_running(&key.0, opening) {
            return started;
        }
        // it runs (or, ended this moment, starts and asks for what waits)
        let running = Opening {
            token: opening.token,
            ..Opening::default()
        };
        let reply = self.start_key(key, &running, false)?;
        Ok(StartReply {
            opened: true,
            ..reply
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_of_uris_and_page_arguments() {
        assert_eq!(page("settings://network"), Some("network"));
        assert_eq!(page("settings://network/vpn"), Some("network"));
        assert_eq!(page("settings://apps/org.x?y"), Some("apps"));
        assert_eq!(page("settings://"), None);
        assert_eq!(page("settings://--help"), None);
        assert_eq!(page("settings://Net"), None);
        assert_eq!(page("settings:network"), None);
        assert_eq!(page("settings://a b"), None);
        assert!(page_arg_ok("--area"));
        assert!(!page_arg_ok("area") && !page_arg_ok("---x") && !page_arg_ok("--"));
        assert!(!page_arg_ok("--a=b"));
    }

    /// Without it the kernel ended the app at the third or fourth window (`memory_mb` is what one
    /// takes), with everything unsaved in the others.
    #[test]
    fn every_further_window_brings_its_memory_up_to_the_most_of_the_profile() {
        let group = std::env::temp_dir().join(format!("ultar-open-room-{}", std::process::id()));
        std::fs::create_dir_all(&group).unwrap();
        let limit = || std::fs::read_to_string(group.join("memory.max")).unwrap_or_default();
        let (cell, _other) = UnixStream::pair().unwrap();
        let mut app = Instance::new(1, None);
        assert!(
            !app.open_more(&Opening::default()),
            "no cell that takes any"
        );
        app.more = Some(Further {
            cell,
            group: Some(group.clone()),
            room: Room {
                each: 120,
                most: 300,
            },
            windows: 1,
        });
        for expected in ["240", "300", "300"] {
            assert!(app.open_more(&Opening::default()));
            assert_eq!(limit(), expected);
        }
        // a stopped app gets neither a window nor memory
        std::fs::remove_file(group.join("memory.max")).unwrap();
        app.state = InstanceState::Stopping;
        assert!(!app.open_more(&Opening::default()));
        assert_eq!(limit(), "");
        let _ = std::fs::remove_dir_all(&group);
        let small = Room { each: 512, most: 1 };
        assert_eq!(
            (small.of(0), small.of(4)),
            (512, 512),
            "never below one's own"
        );
    }

    fn declared() -> Vec<String> {
        vec!["trash".into(), "settings".into(), "file".into()]
    }

    #[test]
    fn declared_uris_pass() {
        for uri in [
            "trash:///",
            "settings://network",
            "file:///data/a%20b.txt",
            "settings:",
        ] {
            assert_eq!(check(uri, &declared()), Ok(()), "{uri}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        let long = format!("trash:///{}", "a".repeat(MAX_URI));
        let cases: [(&str, UriError); 12] = [
            ("", UriError::Length),
            (&long, UriError::Length),
            ("trash:///\n", UriError::Control),
            ("trash:///\u{0}", UriError::Control),
            ("trash:///\u{7f}", UriError::Control),
            ("trash:///\u{9b}", UriError::Control),
            ("trash:///\t", UriError::Control),
            ("no-scheme", UriError::Scheme),
            ("Trash:///", UriError::Scheme),
            ("1x:///", UriError::Scheme),
            (":///", UriError::Scheme),
            ("store://app/x", UriError::Undeclared),
        ];
        for (uri, error) in cases {
            assert_eq!(check(uri, &declared()), Err(error), "{uri:?}");
            assert!(error.to_string().starts_with("launcher.uri."));
        }
        assert_eq!(check("trash:///", &[]), Err(UriError::Undeclared));
    }

    #[test]
    fn scheme_lists_are_bounded_and_checked() {
        assert!(schemes(vec!["a+b.c-d".into()]).is_ok());
        assert_eq!(schemes(vec!["A".into()]), Err(ManifestError::Permission));
        assert_eq!(
            schemes(vec!["x".repeat(33)]),
            Err(ManifestError::Permission)
        );
        let many = (0..=MAX_SCHEMES).map(|n| format!("s{n}")).collect();
        assert_eq!(schemes(many), Err(ManifestError::Permission));
    }
}
