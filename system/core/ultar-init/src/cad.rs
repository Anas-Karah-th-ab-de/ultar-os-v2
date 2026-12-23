//! Ctrl+Alt+Del in the installer's session (boot profile `installer`): an ordered restart, from PID 1 and so
//! without the compositor or the installer. That session has no desktop, no lock and no other program: when its
//! only window was gone, the power switch was the one way out (device G1, 2026-12-23). In the installed system
//! the keys stay with the session (compositor, secure attention) – this watcher is not started there.
//!
//! The keyboards are read beside the compositor (an event node gives every reader its own copy).

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

/// Boot profile of the installation medium (`rootfs/etc/ultar/services/installer.toml`).
pub const PROFILE: &str = "installer";
const KEY_LEFTCTRL: u16 = 29;
const KEY_LEFTALT: u16 = 56;
const KEY_RIGHTCTRL: u16 = 97;
const KEY_RIGHTALT: u16 = 100;
const KEY_DELETE: u16 = 111;
/// The keyboards are looked for again this often (one plugged in later counts too).
const SCAN: Duration = Duration::from_secs(3);
/// So long the ordered end may take (services get `shutdown_grace_ms` each wave).
const ORDERED: Duration = Duration::from_secs(60);
const EV_KEY: u16 = 1;
const EVENT: usize = 24;

/// Which of the modifier keys are down.
#[derive(Debug, Default, PartialEq)]
struct Held {
    ctrl: [bool; 2],
    alt: [bool; 2],
}

impl Held {
    /// Takes one key event (`value`: 0 up, 1 down, 2 repeated); `true` for Del pressed with Ctrl and Alt down.
    fn key(&mut self, code: u16, value: i32) -> bool {
        let down = value != 0;
        match code {
            KEY_LEFTCTRL => self.ctrl[0] = down,
            KEY_RIGHTCTRL => self.ctrl[1] = down,
            KEY_LEFTALT => self.alt[0] = down,
            KEY_RIGHTALT => self.alt[1] = down,
            KEY_DELETE => {
                return value == 1 && self.ctrl.contains(&true) && self.alt.contains(&true)
            }
            _ => {}
        }
        false
    }

    fn any(&self) -> bool {
        self.ctrl.contains(&true) || self.alt.contains(&true)
    }

    /// The events of one read of an event node.
    fn events(&mut self, bytes: &[u8]) -> bool {
        bytes.chunks_exact(EVENT).any(|e| {
            u16::from_ne_bytes([e[16], e[17]]) == EV_KEY
                && self.key(
                    u16::from_ne_bytes([e[18], e[19]]),
                    i32::from_ne_bytes([e[20], e[21], e[22], e[23]]),
                )
        })
    }
}

/// Starts the watcher (PID 1 in the profile [`PROFILE`] only).
pub fn start() {
    let _ = std::thread::Builder::new()
        .name("ctrl-alt-del".into())
        .spawn(|| {
            watch();
            crate::log("Ctrl+Alt+Del: restart");
            // as from outside: the service manager ends every service in order, then the machine restarts
            let _ =
                nix::sys::signal::kill(nix::unistd::Pid::this(), nix::sys::signal::Signal::SIGINT);
            // the service manager itself stopped (its panic hook only waits): the machine restarts all the same
            std::thread::sleep(ORDERED);
            crate::log("Ctrl+Alt+Del: no ordered end, restart now");
            nix::unistd::sync();
            let _ = nix::sys::reboot::reboot(nix::sys::reboot::RebootMode::RB_AUTOBOOT);
        });
}

/// Returns when the keys were pressed.
fn watch() {
    use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
    let mut held = Held::default();
    let mut boards = Vec::new();
    let mut scanned: Option<Instant> = None;
    let mut buf = [0u8; EVENT * 32];
    loop {
        if !held.any() && scanned.is_none_or(|t| t.elapsed() >= SCAN) {
            boards = keyboards();
            scanned = Some(Instant::now());
        }
        if boards.is_empty() {
            std::thread::sleep(SCAN);
            continue;
        }
        let mut fds: Vec<PollFd> = boards
            .iter()
            .map(|b| PollFd::new(b.as_fd(), PollFlags::POLLIN))
            .collect();
        let _ = poll(&mut fds, PollTimeout::from(1000u16));
        drop(fds);
        let before = boards.len();
        let mut pressed = false;
        boards.retain_mut(|b| loop {
            match b.read(&mut buf) {
                Ok(0) => return false,
                Ok(n) => pressed |= held.events(&buf[..n]),
                Err(e) => return e.kind() == std::io::ErrorKind::WouldBlock,
            }
        });
        if pressed {
            return;
        }
        if boards.len() < before {
            // unplugged: a key held on it is not coming up any more
            held = Held::default();
        }
    }
}

/// The event nodes with a Del key.
fn keyboards() -> Vec<File> {
    let Ok(dir) = std::fs::read_dir(ultar_hal_system::seat_nodes::INPUT_DIR) else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| {
            OpenOptions::new()
                .read(true)
                .custom_flags(nix::libc::O_NONBLOCK | nix::libc::O_CLOEXEC)
                .open(e.path())
                .ok()
        })
        .filter(|f| {
            let mut bits = [0u8; ultar_sys::KEY_BITS_BYTES];
            ultar_sys::key_bits(f.as_fd(), &mut bits).is_ok()
                && bits[usize::from(KEY_DELETE / 8)] & (1 << (KEY_DELETE % 8)) != 0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_del_with_ctrl_and_alt_down_counts() {
        let mut h = Held::default();
        assert!(!h.key(KEY_DELETE, 1), "Del alone");
        assert!(!h.key(KEY_LEFTCTRL, 1));
        assert!(!h.key(KEY_DELETE, 1), "Ctrl+Del");
        assert!(!h.key(KEY_RIGHTALT, 1));
        assert!(!h.key(KEY_DELETE, 0), "Del released");
        assert!(!h.key(KEY_DELETE, 2), "Del repeated");
        assert!(h.key(KEY_DELETE, 1));
        assert!(!h.key(KEY_LEFTCTRL, 0));
        assert!(!h.key(KEY_DELETE, 1), "Ctrl released before");
        assert!(h.any());
        assert!(!h.key(KEY_RIGHTALT, 0));
        assert_eq!(h, Held::default());
    }

    #[test]
    fn reads_event_records() {
        let event = |ty: u16, code: u16, value: i32| {
            let mut e = [0u8; EVENT];
            e[16..18].copy_from_slice(&ty.to_ne_bytes());
            e[18..20].copy_from_slice(&code.to_ne_bytes());
            e[20..24].copy_from_slice(&value.to_ne_bytes());
            e
        };
        let mut h = Held::default();
        let keys = [
            event(EV_KEY, KEY_LEFTCTRL, 1),
            event(0, 0, 0),
            event(EV_KEY, KEY_LEFTALT, 1),
        ];
        assert!(!h.events(&keys.concat()));
        // the same numbers of another event type are no key
        assert!(!h.events(&event(4, KEY_DELETE, 1)));
        assert!(h.events(&event(EV_KEY, KEY_DELETE, 1)));
    }
}
