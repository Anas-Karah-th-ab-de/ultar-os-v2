//! The bridge's life: connect to the compositor, offer the Wayland socket,
//! start the program, move events both ways until the program ends.

use crate::args::{Args, SOCKET_NAME};
use crate::msg::{Lang, Msg};
use crate::seat::{Keymap, Seat};
use crate::state::{Objects, Serials, State};
use crate::{events, limits, transfers};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_surface::client::{Client as NativeClient, ClientError};
use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::{Display, ListeningSocket};

/// Exit code when the bridge itself fails (EX_SOFTWARE-like).
pub const EXIT_BRIDGE: i32 = 70;
/// Exit code when the program cannot start.
pub const EXIT_START: i32 = 127;
/// Longest sleep of the loop (the program's end is noticed within it).
const TICK: Duration = Duration::from_millis(50);
/// How long a program that has files of the person goes on after the cell was asked to end, before
/// it is asked itself: one that is on its way out has just written them – its windows are closed
/// before the device goes off. (The launcher ends the cell after three seconds – later only while
/// a save is under way.)
const LEAVE: Duration = Duration::from_millis(1500);

struct Conn;

impl ClientData for Conn {
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// The end of the cell, as the launcher asks for it (`SIGTERM`): the bridge stays until the program
/// ended and what it saved is in the person's files.
#[derive(Default)]
struct Leaving {
    since: Option<Instant>,
    /// The program was asked as well.
    told: bool,
}

impl Leaving {
    /// One look: asks the program once its time is over.
    fn look(&mut self, child: &Child, holds: bool) {
        if self.told || !ultar_hal_linux::process::asked_to_end() {
            return;
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        if !holds || since.elapsed() >= LEAVE {
            self.told = true;
            let program = rustix::process::Pid::from_child(child);
            let _ = rustix::process::kill_process(program, rustix::process::Signal::TERM);
        }
    }
}

/// Runs the bridge; returns the exit code (the program's, or a bridge failure).
pub fn run(args: Args, lang: Lang) -> i32 {
    // (where that is refused the signal ends the bridge at once, as it would any program)
    let _ = ultar_hal_linux::process::note_terminate();
    let dir = runtime_dir(&args);
    let Ok(native) = NativeClient::connect_retry(
        &args.compositor,
        &args.app_id,
        20,
        Duration::from_millis(100),
    ) else {
        eprintln!("ultar-wayland: {}", Msg::CompositorFailed.text(lang));
        return EXIT_BRIDGE;
    };
    let Some((mut display, listener, mut state)) = setup(native, &dir) else {
        eprintln!("ultar-wayland: {}", Msg::SocketFailed.text(lang));
        return EXIT_BRIDGE;
    };
    let files = crate::files::Files::start(&dir, windows(&args));
    let x11 = state.x11.listen();
    let Ok(mut child) = spawn(&args, &dir, files.as_ref(), x11) else {
        eprintln!("ultar-wayland: {}", Msg::StartFailed.text(lang));
        return EXIT_START;
    };
    let mut leaving = Leaving::default();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            let _ = display.flush_clients();
            finish(files, leaving.told);
            return exit_code(status);
        }
        leaving.look(
            &child,
            files.as_ref().is_some_and(crate::files::Files::given),
        );
        wait(&display, &listener, &state);
        accept(&listener, &mut display, &mut state);
        // An error here is the poll itself failing; the next round retries.
        let _ = display.dispatch_clients(&mut state);
        native_events(&mut state);
        crate::xdg::settle(&mut state);
        crate::x11::pump(&mut state);
        transfers::pump(&mut state);
        let _ = display.flush_clients();
        if state.native_failed {
            eprintln!("ultar-wayland: {}", Msg::CompositorGone.text(lang));
            let _ = child.kill();
            let _ = child.wait();
            finish(files, true);
            return EXIT_BRIDGE;
        }
    }
}

/// Whether the program is the wrapper of a Windows program (`tools/foreign/wine/ultar-wine-app`).
fn windows(args: &Args) -> bool {
    let program = args.program.first().map(std::path::Path::new);
    program.and_then(std::path::Path::file_name) == Some("ultar-wine-app".as_ref())
}

/// The program ended (`cut`: it was ended): what it saved goes into the person's files.
fn finish(files: Option<crate::files::Files>, cut: bool) {
    if let Some(files) = files {
        files.finish(cut);
    }
}

fn runtime_dir(args: &Args) -> PathBuf {
    let dir = args
        .runtime_dir
        .clone()
        .or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from))
        .unwrap_or_else(|| {
            PathBuf::from(format!(
                "/tmp/ultar-wayland-{}",
                rustix::process::getuid().as_raw()
            ))
        });
    let _ = std::fs::create_dir_all(&dir);
    let _ = rustix::fs::chmod(&dir, rustix::fs::Mode::from_raw_mode(0o700));
    dir
}

fn setup(
    native: NativeClient,
    dir: &std::path::Path,
) -> Option<(Display<State>, ListeningSocket, State)> {
    let display: Display<State> = Display::new().ok()?;
    let dh = display.handle();
    crate::globals::create(&dh);
    let listener = ListeningSocket::bind_absolute(dir.join(SOCKET_NAME)).ok()?;
    let keymap = Keymap::new(&crate::keymap::keymap_text()).ok()?;
    let rights = native.rights();
    let outputs = native.outputs().to_vec();
    let mut state = State {
        dh,
        native: crate::native::Native::new(native),
        rights,
        objects: Objects::default(),
        seat: Seat::new(keymap),
        outputs: Default::default(),
        clipboard: Default::default(),
        drags: Default::default(),
        transfers: Default::default(),
        texts: Default::default(),
        x11: Default::default(),
        serials: Serials::default(),
        start: Instant::now(),
        native_failed: false,
    };
    for info in outputs {
        crate::output::update(&mut state, info);
    }
    Some((display, listener, state))
}

fn spawn(
    args: &Args,
    dir: &std::path::Path,
    files: Option<&crate::files::Files>,
    x11: Option<String>,
) -> std::io::Result<Child> {
    let mut cmd = Command::new(&args.program[0]);
    // Wayland first; X11 for a program that can do nothing else
    let toolkit = |first: &str, second: &str| match x11 {
        Some(_) => format!("{first}{second}"),
        None => first.to_owned(),
    };
    cmd.args(&args.program[1..])
        .env("XDG_RUNTIME_DIR", dir)
        .env("WAYLAND_DISPLAY", SOCKET_NAME)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("GDK_BACKEND", toolkit("wayland", ",x11"))
        .env("QT_QPA_PLATFORM", toolkit("wayland", ";xcb"))
        .env("SDL_VIDEODRIVER", toolkit("wayland", ",x11"))
        .env("SDL_VIDEO_DRIVER", toolkit("wayland", ",x11"))
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("CLUTTER_BACKEND", "wayland")
        .env("_JAVA_AWT_WM_NONREPARENTING", "1")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove(ultar_surface::client::ACTIVATION_ENV)
        .env_remove(ultar_bus::cellfiles::CHANNEL_ENV);
    if let Some(display) = &x11 {
        cmd.env("DISPLAY", display);
    }
    if let Some(files) = files {
        // the channel stays the bridge's; the program finds the portal on its own bus
        cmd.envs(files.env());
        if files.takes_input {
            cmd.stdin(std::process::Stdio::null());
        }
    }
    // Fork + exec instead of posix_spawn: the Ultar kernel releases a vfork
    // parent only when the child exits (kernel gap K10, docs/archiv/COMPOSITOR.md).
    // Setting the unchanged user id makes std take the fork path.
    std::os::unix::process::CommandExt::uid(&mut cmd, rustix::process::getuid().as_raw());
    cmd.spawn()
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Sleeps until something is ready (or a tick passed).
fn wait(display: &Display<State>, listener: &ListeningSocket, state: &State) {
    let extra = transfers::poll_fds(state);
    let mut fds = vec![
        PollFd::from_borrowed_fd(display.as_fd(), PollFlags::IN),
        PollFd::from_borrowed_fd(listener.as_fd(), PollFlags::IN),
        PollFd::from_borrowed_fd(state.native.client.fd(), PollFlags::IN),
    ];
    let x11 = state.x11.poll_fds().into_iter().map(|fd| (fd, false));
    for (fd, write) in extra.into_iter().chain(x11) {
        fds.push(PollFd::from_borrowed_fd(
            fd,
            if write { PollFlags::OUT } else { PollFlags::IN },
        ));
    }
    let tick = Timespec {
        tv_sec: 0,
        tv_nsec: TICK.as_nanos() as i64,
    };
    let _ = poll(&mut fds, Some(&tick));
}

fn accept(listener: &ListeningSocket, display: &mut Display<State>, state: &mut State) {
    while let Ok(Some(stream)) = listener.accept() {
        let handle = state.dh.backend_handle();
        state
            .objects
            .connections
            .retain(|c| handle.get_client_data(c.clone()).is_ok());
        if state.objects.connections.len() >= limits::MAX_CLIENTS {
            continue;
        }
        if let Ok(client) = display.handle().insert_client(stream, Arc::new(Conn)) {
            state.objects.connections.push(client.id());
        }
    }
}

fn native_events(state: &mut State) {
    for _ in 0..4096 {
        match state.native.client.next_event(Some(Duration::ZERO)) {
            Ok(Some(event)) => events::handle(state, event),
            Ok(None) => return,
            Err(ClientError::Timeout) => return,
            Err(_) => {
                state.native_failed = true;
                return;
            }
        }
    }
}
