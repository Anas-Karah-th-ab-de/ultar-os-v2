//! The X display of the cell: the sockets programs connect to, and the server behind them, which
//! starts with the first connection.

use rustix::io::{fcntl_setfd, FdFlags};
use std::io::ErrorKind;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// The server of the Linux area.
const SERVER: &str = "/usr/bin/Xwayland";
/// Where programs look for a display.
const FOLDER: &str = "/tmp/.X11-unix";
/// Numbers tried.
const NUMBERS: u32 = 64;

/// A display programs can connect to.
pub struct Display {
    /// Its number (`DISPLAY=:<number>`).
    pub number: u32,
    sockets: Vec<UnixListener>,
}

/// The socket in the name space without files, where libX11 looks first. It is shared by every
/// cell with the same network: taking the name first keeps others from answering in its place.
fn nameless(path: &str) -> std::io::Result<UnixListener> {
    UnixListener::bind_addr(&SocketAddr::from_abstract_name(path)?)
}

impl Display {
    /// The first free display; `None`: the area has no server, or no display is free.
    pub fn listen() -> Option<Self> {
        Path::new(SERVER).is_file().then_some(())?;
        let _ = std::fs::create_dir(FOLDER);
        let _ = std::fs::set_permissions(FOLDER, std::fs::Permissions::from_mode(0o1777));
        (0..NUMBERS).find_map(|number| {
            let path = format!("{FOLDER}/X{number}");
            let mut sockets = match nameless(&path) {
                Ok(socket) => vec![socket],
                Err(e) if e.kind() == ErrorKind::AddrInUse => return None,
                // a kernel without such names
                Err(_) => Vec::new(),
            };
            sockets.push(UnixListener::bind(&path).ok()?);
            Some(Self { number, sockets })
        })
    }

    /// Readable when the first program comes.
    pub fn fds(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.sockets.iter().map(AsFd::as_fd)
    }

    /// Starts the server; it takes over the sockets, speaks Wayland on `wayland` and takes the
    /// window manager's connection on `manager`.
    pub fn serve(&self, wayland: UnixStream, manager: UnixStream) -> std::io::Result<Child> {
        let mut cmd = Command::new(SERVER);
        cmd.arg(format!(":{}", self.number))
            // every window a surface of its own; pixels in shared memory: the cell has no
            // graphics card; it stays while the program runs
            .args(["-rootless", "-shm", "-noreset", "-nolisten", "tcp"])
            .arg("-wm")
            .arg(manager.as_raw_fd().to_string());
        for socket in &self.sockets {
            cmd.arg("-listenfd").arg(socket.as_raw_fd().to_string());
        }
        cmd.env("WAYLAND_SOCKET", wayland.as_raw_fd().to_string())
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        // as in `run`: fork and exec
        std::os::unix::process::CommandExt::uid(&mut cmd, rustix::process::getuid().as_raw());
        let given: Vec<OwnedFd> = vec![wayland.into(), manager.into()];
        let all = || self.fds().chain(given.iter().map(AsFd::as_fd));
        // only this one start inherits them (nothing else is started at the same time)
        for fd in all() {
            fcntl_setfd(fd, FdFlags::empty())?;
        }
        let child = cmd.spawn();
        for fd in all() {
            let _ = fcntl_setfd(fd, FdFlags::CLOEXEC);
        }
        child
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(format!("{FOLDER}/X{}", self.number));
    }
}
