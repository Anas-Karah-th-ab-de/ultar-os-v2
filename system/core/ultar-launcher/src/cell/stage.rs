//! The two helper stages and the platform probe (see the module above).
//! These functions run in fresh, single-threaded helper processes.
//!
//! Signals (review L-5): the launcher signals **only stage 1**, its own
//! child – whose number cannot be given to another process before the
//! launcher has reaped it, which it does only after it stopped signalling.
//! Stage 1 passes them on to stage 2 (its own child, same rule), stage 2 to
//! the app (its own child):
//!
//! | to stage 1 | stage 1 does | stage 2 does |
//! |---|---|---|
//! | `SIGTERM` | `SIGTERM` to stage 2 | `SIGTERM` to the app |
//! | `SIGUSR1` (end the cell) | `SIGKILL` to stage 2 (pid 1: the whole cell); without a pid namespace `SIGUSR1` | `SIGKILL` to the app |
//!
//! Both stages block these signals before anything else, so a signal that
//! comes early waits instead of ending a stage half way. Each stage dies
//! with its parent where the kernel offers that (`PR_SET_PDEATHSIG`).

use super::more::{Lines, MAX_MORE};
use super::{view, CellFailure, CellPlan, NetGuard, StatusLine, CELL_INIT_ARG, STATUS_ENV};
use crate::platform::{
    PROBE_BASE, PROBE_CELL, PROBE_FILE_BIND, PROBE_IPC, PROBE_NET, PROBE_NET_GUARD,
};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use ultar_sys::cell::{self as sys_cell, BindMode, Ended, Namespaces, StopSignal};
use ultar_sys::{Errno, Identity, Resource};

/// Highest descriptor number a stage closes at its start.
const CLOSE_UPPER: i32 = 1024;
/// `SIGUSR1`: end the cell.
const SIGUSR1: i32 = 10;
/// `SIGTERM`: passed on.
const SIGTERM: i32 = 15;
/// `SIGCHLD`: a child ended.
const SIGCHLD: i32 = 17;
/// The signals the stages handle.
const MASK: u64 = 1 << (SIGUSR1 - 1) | 1 << (SIGTERM - 1) | 1 << (SIGCHLD - 1);
/// Size of one `signalfd_siginfo` record.
const SIGINFO: usize = 128;
/// Exit codes of stage 2 above this are `128 + signal` of the app (the
/// shell's convention; an app's own exit code 129–192 reads as a signal).
const SIGNALLED: i32 = 128;

/// The status pipe of this stage, taken over first thing (every other
/// inherited descriptor above the standard streams is closed).
fn take_status() -> Option<File> {
    let number: i32 = std::env::var(STATUS_ENV).ok()?.parse().ok()?;
    let mut inherited = ultar_sys::take_inherited(&[number], true, CLOSE_UPPER).ok()?;
    inherited.take(number).map(File::from)
}

fn report(status: &mut File, line: StatusLine) {
    // A launcher that went away cannot be told; the stage goes on.
    let _ = status.write_all(format!("{}\n", line.render()).as_bytes());
}

fn failed(status: &mut File, failure: CellFailure) -> i32 {
    report(status, StatusLine::Fail(failure));
    failure as i32
}

/// What a stage's signal loop is told to do with a signal.
enum Relay {
    /// Send this to the child.
    Send(StopSignal),
    /// Nothing (a child ended: look at the children).
    Reap,
}

/// Waits for `child` to end, passing signals on after `relay`. Returns
/// how it ended. Any other child is reaped and forgotten.
fn relay_until_ended(child: &Child, relay: impl Fn(i32) -> Relay) -> Result<Ended, CellFailure> {
    let mut signals = File::from(ultar_sys::signal_fd(MASK).map_err(|_| CellFailure::Setup)?);
    let pid = child.id();
    let mut info = [0u8; SIGINFO];
    loop {
        // also before the first wait: the child may have ended already
        while let Ok(Some((reaped, ended))) = sys_cell::reap_any() {
            if reaped == pid {
                return Ok(ended);
            }
        }
        signals
            .read_exact(&mut info)
            .map_err(|_| CellFailure::Setup)?;
        let signal = i32::from_le_bytes([info[0], info[1], info[2], info[3]]);
        if let Relay::Send(what) = relay(signal) {
            let _ = sys_cell::send_signal(pid, what);
        }
    }
}

/// This program (stage 2 is the same binary); where the kernel cannot name
/// it, the path it was started by.
fn this_program() -> std::io::Result<std::path::PathBuf> {
    std::env::current_exe().or_else(|_| {
        std::env::args_os()
            .next()
            .map(std::path::PathBuf::from)
            .ok_or(std::io::ErrorKind::NotFound.into())
    })
}

/// Group and namespaces of stage 1.
fn enter(plan: &CellPlan) -> Result<(), CellFailure> {
    if let Some(dir) = &plan.group_dir {
        std::fs::write(dir.join("cgroup.procs"), std::process::id().to_string())
            .map_err(|_| CellFailure::Group)?;
    }
    if plan.namespaces != Namespaces::default() && sys_cell::unshare(plan.namespaces).is_err() {
        return Err(CellFailure::Namespaces);
    }
    if plan.namespaces.mount && sys_cell::make_mounts_private().is_err() {
        return Err(CellFailure::Mounts);
    }
    // the barrier: set in stage 1, so stage 2 and the app inherit it and cannot drop it
    if let Some(guard) = plan.net_guard {
        if !matches!(set_net_guard(guard), Ok(true)) {
            return Err(CellFailure::Namespaces);
        }
    }
    Ok(())
}

/// Sets the barrier and reads it back.
fn set_net_guard(guard: NetGuard) -> Result<bool, Errno> {
    match guard {
        NetGuard::Internet => {
            ultar_sys::ultar_net_guard()?;
            ultar_sys::ultar_net_guarded()
        }
        NetGuard::Lan => {
            ultar_sys::ultar_net_guard_lan()?;
            ultar_sys::ultar_net_guarded_lan()
        }
    }
}

/// Stage 1: group, namespaces, stage 2, then pass signals on until stage 2
/// ended. Returns the exit code.
pub fn stage_one(words: &[String]) -> i32 {
    let Some(mut status) = take_status() else {
        return CellFailure::Arguments as i32;
    };
    if ultar_sys::block_signals(MASK).is_err() {
        return failed(&mut status, CellFailure::Setup);
    }
    // ends with the launcher (Linux): stage 2 then ends with it
    let _ = sys_cell::kill_with_parent();
    let Some(plan) = CellPlan::parse(words) else {
        return failed(&mut status, CellFailure::Arguments);
    };
    if let Err(failure) = enter(&plan) {
        return failed(&mut status, failure);
    }
    let spawned = this_program().and_then(|me| {
        ultar_sys::set_inherited(&status, true)
            .map_err(|e| std::io::Error::from_raw_os_error(e.0))?;
        let child = Command::new(me).arg(CELL_INIT_ARG).args(words).spawn();
        let _ = ultar_sys::set_inherited(&status, false);
        child
    });
    let Ok(child) = spawned else {
        return failed(&mut status, CellFailure::Spawn);
    };
    report(&mut status, StatusLine::Cell(child.id()));
    let whole_cell = plan.namespaces.pid;
    let ended = relay_until_ended(&child, |signal| match signal {
        SIGTERM => Relay::Send(StopSignal::Terminate),
        SIGUSR1 if whole_cell => Relay::Send(StopSignal::Kill),
        SIGUSR1 => Relay::Send(StopSignal::KillRequest),
        _ => Relay::Reap,
    });
    let line = match ended {
        Ok(Ended::Code(code)) if code > SIGNALLED && code <= SIGNALLED + 64 => {
            StatusLine::Signal(code - SIGNALLED)
        }
        Ok(Ended::Code(code)) => StatusLine::Exit(code),
        Ok(Ended::Signal(signal)) => StatusLine::Signal(signal),
        Err(_) => StatusLine::Exit(-1),
    };
    report(&mut status, line);
    0
}

/// The programs in a cell for a program of another system may signal each other, as on Linux: Wine's
/// server ends and wakes the threads of Windows processes. A kernel without it runs them as well –
/// there they cannot end each other.
fn let_peers_signal(plan: &CellPlan) {
    if plan.foreign.runtime.is_some() && plan.limits.drop_rights.is_some() {
        let _ = ultar_sys::ultar_cell_signals();
    }
}

/// Ids, limits, rights and signals of stage 2 (after the view is built).
fn confine(plan: &CellPlan) -> Result<(), CellFailure> {
    // An app with file areas (the files group is its only supplementary group) makes what belongs to
    // the person: every app with the area works on it. Its own group has no other member, its data
    // directory is 0700 and its /tmp private, so nothing else opens with 007.
    ultar_sys::set_umask(if plan.groups.is_empty() { 0o077 } else { 0o007 });
    ultar_sys::set_limit(Resource::Core, 0, 0).map_err(|_| CellFailure::Setup)?;
    // The limit counts every process and thread of the user. An app gets a user of its own
    // and with it this limit; a cell that stays the launcher's own user (a build under
    // test, started without the right to change users) would count that user's other
    // programs too and could not start – there the limit is not set.
    if let (Some(n), Some(_)) = (plan.limits.nproc, plan.identity) {
        ultar_sys::set_limit(Resource::Processes, n, n).map_err(|_| CellFailure::Setup)?;
    }
    if let Some((uid, gid)) = plan.identity {
        let identity = Identity {
            uid,
            gid,
            groups: plan.groups.clone(),
        };
        ultar_sys::switch_identity(&identity).map_err(|_| CellFailure::Identity)?;
    }
    // Linux forgets it when the ids change: set again after the switch
    let _ = sys_cell::kill_with_parent();
    // A kernel without the flag honours no set-id bits either: detected by
    // its answer; any other refusal stops the start.
    match ultar_sys::set_no_new_privileges() {
        Ok(()) | Err(Errno::ENOSYS | Errno::EINVAL) => {}
        Err(_) => return Err(CellFailure::Rights),
    }
    let_peers_signal(plan);
    if let Some(mask) = plan.limits.drop_rights {
        ultar_sys::ultar_drop_rights(mask).map_err(|_| CellFailure::Rights)?;
        let left = ultar_sys::ultar_rights().map_err(|_| CellFailure::Rights)?;
        if left & mask != 0 {
            return Err(CellFailure::Rights);
        }
    }
    // last: the system call filter (security roadmap S4) – after the view, the ids and the rights,
    // which need calls the profile forbids; stage 2 and the app inherit it and cannot widen it
    if let Some(profile) = plan.limits.syscalls {
        ultar_sys::ultar_syscall_profile(profile).map_err(|_| CellFailure::Rights)?;
        if !matches!(ultar_sys::ultar_syscalls_filtered(), Ok(true)) {
            return Err(CellFailure::Rights);
        }
        // and the argument rules of `app` (OFFEN-PLAN 7.13 (3)): every cell under `app` – apps and jobs
        if profile == ultar_sys::sysfilter::Profil::App {
            ultar_sys::ultar_syscall_args().map_err(|_| CellFailure::Rights)?;
        }
    }
    Ok(())
}

/// Stage 2: view, ids, rights, then the app. Returns the app's end as an
/// exit code (`128 + signal` for a signal).
pub fn stage_two(words: &[String]) -> i32 {
    let Some(mut status) = take_status() else {
        return CellFailure::Arguments as i32;
    };
    let _ = sys_cell::kill_with_parent();
    let Some(plan) = CellPlan::parse(words) else {
        return failed(&mut status, CellFailure::Arguments);
    };
    let workdir = if plan.namespaces.mount {
        if let Err(failure) = view::build(&plan) {
            return failed(&mut status, failure);
        }
        Path::new(view::DATA).to_owned()
    } else {
        plan.data.clone()
    };
    if std::env::set_current_dir(&workdir).is_err() {
        return failed(&mut status, CellFailure::Setup);
    }
    if let Err(failure) = confine(&plan) {
        return failed(&mut status, failure);
    }
    match supervise(status, &plan) {
        Ok(Ended::Code(code)) => code,
        Ok(Ended::Signal(signal)) => SIGNALLED + signal,
        Err(failure) => failure as i32,
    }
}

/// Stage 2 stays the cell's pid 1 (a pid 1 gets no default signal
/// actions, the app must): starts the app as pid 2 with no blocked signal,
/// passes `SIGTERM` on (`SIGUSR1`: `SIGKILL` to the app), reaps every
/// child, and ends with the app – the kernel then ends the rest of the
/// cell. After `READY` the status pipe is closed (review L-9): pid 1 runs as
/// the app's user, and the app must not be able to reach it; stage 1
/// reports the end.
///
/// With `limits.more_windows` its standard input brings further windows of the app ([`super::more`]):
/// each one another process, and the cell then ends with the last of them.
fn supervise(mut status: File, plan: &CellPlan) -> Result<Ended, CellFailure> {
    // the app starts with an empty mask; this process blocks only now
    ultar_sys::set_signal_mask(0).map_err(|_| CellFailure::Setup)?;
    let mut first = Command::new(&plan.program.exec);
    first.args(&plan.program.args).env_remove(STATUS_ENV);
    if plan.limits.more_windows {
        // the lines are for this process
        first.stdin(Stdio::null());
    }
    let started = first.spawn();
    let app = match started {
        Ok(app) => app,
        Err(_) => {
            report(&mut status, StatusLine::Fail(CellFailure::Exec));
            return Err(CellFailure::Exec);
        }
    };
    if ultar_sys::block_signals(MASK).is_err() {
        report(&mut status, StatusLine::Fail(CellFailure::Setup));
        let _ = sys_cell::send_signal(app.id(), StopSignal::Kill);
        return Err(CellFailure::Setup);
    }
    report(&mut status, StatusLine::Ready);
    drop(status);
    let relay = |signal| match signal {
        SIGTERM => Relay::Send(StopSignal::Terminate),
        SIGUSR1 => Relay::Send(StopSignal::Kill),
        _ => Relay::Reap,
    };
    if plan.limits.more_windows {
        return relay_windows(&app, plan, relay);
    }
    relay_until_ended(&app, relay)
}

/// [`relay_until_ended`] for an app that may get further windows: signals go to every process of
/// it, and the end is that of the last one – told as the first one's unless that went well.
fn relay_windows(
    app: &Child,
    plan: &CellPlan,
    relay: impl Fn(i32) -> Relay,
) -> Result<Ended, CellFailure> {
    let mut signals = File::from(ultar_sys::signal_fd(MASK).map_err(|_| CellFailure::Setup)?);
    let mut windows = vec![app.id()];
    let (mut end, mut lines, mut open, mut stopping) = (None, Lines::default(), true, false);
    let stdin = std::io::stdin().as_fd().try_clone_to_owned();
    let mut stdin = File::from(stdin.map_err(|_| CellFailure::Setup)?);
    loop {
        while let Ok(Some((reaped, ended))) = sys_cell::reap_any() {
            let before = windows.len();
            windows.retain(|pid| *pid != reaped);
            if windows.len() < before && !matches!(end, Some(Ended::Code(1..) | Ended::Signal(_))) {
                end = Some(ended);
            }
        }
        if let (true, Some(ended)) = (windows.is_empty(), end) {
            return Ok(ended);
        }
        let waiting = [signals.as_fd(), stdin.as_fd()];
        let waiting = &waiting[..if open { 2 } else { 1 }];
        let ready = ultar_sys::poll_readable(waiting, None).map_err(|_| CellFailure::Setup)?;
        if ready.first() == Some(&true) {
            let mut info = [0u8; SIGINFO];
            let read = signals.read_exact(&mut info);
            read.map_err(|_| CellFailure::Setup)?;
            let signal = i32::from_le_bytes([info[0], info[1], info[2], info[3]]);
            if let Relay::Send(what) = relay(signal) {
                stopping = true;
                for pid in &windows {
                    let _ = sys_cell::send_signal(*pid, what);
                }
            }
        }
        if ready.get(1) == Some(&true) {
            let mut bytes = [0u8; 4096];
            // 0: the launcher is gone, no further window will come
            let read = stdin.read(&mut bytes).unwrap_or(0);
            open = read > 0;
            for more in lines.push(&bytes[..read]) {
                if !stopping && windows.len() <= MAX_MORE {
                    // it inherits the mask: with `SIGTERM` blocked it could not be stopped. One that
                    // comes in this moment is lost, as at the first start; the stop then escalates
                    let _ = ultar_sys::set_signal_mask(0);
                    let started = more.command(&plan.program).spawn();
                    ultar_sys::block_signals(MASK).map_err(|_| CellFailure::Setup)?;
                    if let Err(e) = &started {
                        // the app's log: the launcher was told that the window comes
                        eprintln!("ultar-launcher: a further window did not start: {e}");
                    }
                    windows.extend(started.map(|child| child.id()));
                }
            }
        }
    }
}

fn can_bind_a_node(scratch: &Path) -> bool {
    let node = scratch.join("node");
    sys_cell::make_mounts_private().is_ok()
        && sys_cell::mount_tmpfs(scratch, "size=65536,mode=0700").is_ok()
        && File::create(&node).is_ok()
        && sys_cell::bind(
            &Path::new(sys_cell::DEV).join(sys_cell::DEV_NODES[0]),
            &node,
            BindMode::Device,
        )
        .is_ok()
}

/// The platform probe (`--probe DIR`): tries the namespaces and a bind of
/// one device node onto a file in `DIR` (inside its own mount namespace,
/// nothing reaches the host). Exit code: [`PROBE_BASE`] + bits.
pub fn probe(scratch: &Path) -> i32 {
    let mut bits = 0;
    let cell = Namespaces {
        mount: true,
        pid: true,
        ..Namespaces::default()
    };
    if sys_cell::unshare(cell).is_ok() {
        bits |= PROBE_CELL;
        if can_bind_a_node(scratch) {
            bits |= PROBE_FILE_BIND;
        }
    }
    if sys_cell::unshare(Namespaces {
        net: true,
        ..Namespaces::default()
    })
    .is_ok()
    {
        bits |= PROBE_NET;
        // the probe is a throwaway process: setting the one-way barrier here costs nothing
        if matches!(set_net_guard(NetGuard::Internet), Ok(true)) {
            bits |= PROBE_NET_GUARD;
        }
    }
    if sys_cell::unshare(Namespaces {
        ipc: true,
        ..Namespaces::default()
    })
    .is_ok()
    {
        bits |= PROBE_IPC;
    }
    PROBE_BASE + bits
}
