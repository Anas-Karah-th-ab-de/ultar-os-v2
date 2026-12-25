//! Processes and signals: send a signal, prepare a child between `fork` and `exec`
//! (group, namespaces, control group), fork a single-threaded process, CPU affinity, nice
//! value, free space, the effective user id, and terminate handlers: one removes a socket, one
//! notes the request.
//!
//! The raw calls stay in this file, each with a `SAFETY` comment.
#![allow(unsafe_code)]

use rustix::io::Errno;
use std::ffi::CString;
use std::io;
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sends `signal` to the process `pid` (`kill(2)`). Only single processes: `pid` 0 or below
/// (process groups, "every process") is `EINVAL`.
pub fn send_signal(pid: i32, signal: i32) -> io::Result<()> {
    if pid <= 0 {
        return Err(Errno::INVAL.into());
    }
    // SAFETY: `kill(2)` takes integers and touches no memory.
    if unsafe { libc::kill(pid, signal) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Makes the child of `command` give up the group `gid`: if its effective group id is `gid`
/// between `fork` and `exec`, its group ids are set to its real user id (the user's own group).
/// Errors of `setgid` are ignored, as before.
pub fn child_drop_group(command: &mut std::process::Command, gid: u32) {
    use std::os::unix::process::CommandExt;
    let hook = move || {
        // SAFETY: `getegid`, `getuid` and `setgid` take integers and touch no memory.
        unsafe {
            if libc::getegid() == gid {
                libc::setgid(libc::getuid());
            }
        }
        Ok(())
    };
    // SAFETY: the hook runs in the child after `fork`; it only calls three async-signal-safe
    // system calls, neither allocates nor takes a lock.
    unsafe { command.pre_exec(hook) };
}

/// Isolates the child of `command` between `fork` and `exec`: joins the network namespace
/// `net_ns` (`setns(CLONE_NEWNET)`), then leaves into new namespaces (`unshare(unshare_flags)`,
/// `CLONE_*` bits), then writes `0` to `<cgroup>/cgroup.procs` (moves itself into that control
/// group; a failure there is ignored). A failing `setns` or `unshare` makes `spawn` fail with
/// that error. A `cgroup` path with a NUL byte is `EINVAL`, nothing is installed then.
pub fn child_isolate(
    command: &mut std::process::Command,
    net_ns: OwnedFd,
    unshare_flags: i32,
    cgroup: Option<&std::path::Path>,
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    let procs = match cgroup {
        Some(g) => Some(
            CString::new(g.join("cgroup.procs").as_os_str().as_bytes())
                .map_err(|_| io::Error::from(Errno::INVAL))?,
        ),
        None => None,
    };
    let hook = move || {
        // SAFETY: `setns(2)` and `unshare(2)` take a descriptor owned by this closure (open until
        // `exec` closes it, `O_CLOEXEC`) and integers; neither touches memory of this process.
        unsafe {
            if libc::setns(net_ns.as_raw_fd(), libc::CLONE_NEWNET) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::unshare(unshare_flags) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if let Some(path) = &procs {
            // SAFETY: `open`, `write` and `close` are async-signal-safe; `path` is a C string made
            // before the fork, the written byte is a static string, the descriptor is closed once.
            unsafe {
                let fd = libc::open(
                    path.as_ptr(),
                    libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC,
                    0o666,
                );
                if fd >= 0 {
                    libc::write(fd, b"0".as_ptr().cast(), 1);
                    libc::close(fd);
                }
            }
        }
        Ok(())
    };
    // SAFETY: the hook runs in the child after `fork`; it only makes the async-signal-safe calls
    // above on data prepared before the fork, neither allocates nor takes a lock.
    unsafe { command.pre_exec(hook) };
    Ok(())
}

/// `prctl` option of the Ultar kernel: the caller's rights as a bit mask
/// (`kernel/ultar-kern/src/isolation/calls.rs`); other kernels answer `EINVAL`.
const PR_ULTAR_RIGHTS_GET: libc::c_int = 0x554c_5200;
/// `prctl` option of the Ultar kernel: drop the rights of the mask (rights only shrink).
const PR_ULTAR_RIGHTS_DROP: libc::c_int = 0x554c_5201;

/// Drops every Ultar kernel right but those in `keep` and reads back what is left: `None` on a
/// kernel without such rights. Only raw `prctl` calls with integers: safe between `fork` and
/// `exec` as well.
fn drop_rights_but(keep: u64) -> Option<u64> {
    let none: libc::c_ulong = 0;
    // SAFETY: both options take integers only (the mask by value) and touch no memory.
    let left = unsafe {
        libc::prctl(
            PR_ULTAR_RIGHTS_DROP,
            !keep as libc::c_ulong,
            none,
            none,
            none,
        );
        libc::prctl(PR_ULTAR_RIGHTS_GET, none, none, none, none)
    };
    u64::try_from(left).ok()
}

/// Keeps only the Ultar kernel rights in `keep` for this process: every other right is dropped
/// (`PR_ULTAR_RIGHTS_DROP`, there is no way back) and the rest is read back. `Ok(None)`: the
/// kernel has no such rights (Linux). An error when a right outside `keep` is still held.
pub fn keep_rights(keep: u64) -> io::Result<Option<u64>> {
    match drop_rights_but(keep) {
        Some(left) if left & !keep != 0 => Err(Errno::PERM.into()),
        left => Ok(left),
    }
}

/// Confines the child of `command` between `fork` and `exec`, after the ids of
/// `CommandExt::uid`/`gid` were set: with `uid`, its real and effective user id must be `uid`;
/// it keeps only the Ultar kernel rights in `keep` (read back: a right left over fails the start
/// with `EPERM`), gets `no_new_privs` (no set-user-id program gives it more) and `SIGKILL` when
/// its parent ends. Any failure makes `spawn` fail; nothing runs half-confined.
pub fn child_confine(command: &mut std::process::Command, uid: Option<u32>, keep: u64) {
    use std::os::unix::process::CommandExt;
    let refused = || io::Error::from_raw_os_error(libc::EPERM);
    let hook = move || {
        if let Some(uid) = uid {
            // SAFETY: `getuid` and `geteuid` take no argument and touch no memory.
            if unsafe { libc::getuid() != uid || libc::geteuid() != uid } {
                return Err(refused());
            }
        }
        if drop_rights_but(keep).is_some_and(|left| left & !keep != 0) {
            return Err(refused());
        }
        let (on, kill): (libc::c_ulong, libc::c_ulong) = (1, libc::SIGKILL as libc::c_ulong);
        let none: libc::c_ulong = 0;
        // SAFETY: both options take integers only and touch no memory.
        let failed = unsafe {
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, on, none, none, none) != 0
                || libc::prctl(libc::PR_SET_PDEATHSIG, kill, none, none, none) != 0
        };
        if failed {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // SAFETY: the hook runs in the child after `fork`; it only makes the integer system calls
    // above (`getuid`, `geteuid`, `prctl`), neither allocates nor takes a lock.
    unsafe { command.pre_exec(hook) };
}

/// The processes (ids) that run as user `uid`: real, effective, saved or file system user id
/// (`Uid:` of `/proc/<pid>/status`). Unreadable entries are left out.
pub fn processes_of(uid: u32) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let status = std::fs::read_to_string(entry.path().join("status")).ok()?;
            let ids = status.lines().find_map(|l| l.strip_prefix("Uid:"))?;
            ids.split_whitespace()
                .any(|id| id.parse() == Ok(uid))
                .then_some(pid)
        })
        .collect()
}

/// Parent and process group of `pid` (`/proc/<pid>/stat`, the two numbers after the state).
fn parent_and_group(pid: i32) -> Option<(i32, i32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // the name may hold blanks and brackets: the fields begin after the last ")"
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

/// The process `root` with what it started and has not let go, as `/proc` shows it now: the
/// members of the process group `root` leads and every process that descends from `root`
/// (children, their children, …; a shell with job control gives each job a group of its own).
/// `root` itself is in the list while it lives. A process that left the group **and** whose
/// parent ended is not found; a `root` of 1 or below gives nothing.
pub fn family_of(root: i32) -> Vec<i32> {
    if root <= 1 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let all: Vec<(i32, i32, i32)> = entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let (parent, group) = parent_and_group(pid)?;
            Some((pid, parent, group))
        })
        .collect();
    let mut family: Vec<i32> = all
        .iter()
        .filter(|(pid, _, group)| *pid == root || *group == root)
        .map(|(pid, ..)| *pid)
        .collect();
    // children of members join until nobody new is found (the list of `/proc` is finite)
    let mut at = 0;
    while at < family.len() {
        let parent = family[at];
        for (pid, of, _) in &all {
            if *of == parent && !family.contains(pid) {
                family.push(*pid);
            }
        }
        at += 1;
    }
    family
}

/// Number of threads of this process (`Threads:` in `/proc/self/status`).
fn thread_count() -> io::Result<usize> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    status
        .lines()
        .find_map(|l| l.strip_prefix("Threads:"))
        .and_then(|n| n.trim().parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Threads: fehlt"))
}

/// Runs `child` in a forked copy of this process and waits for it: the copy ends with
/// `std::process::exit(child())`. Returns the exit status, or `None` when the copy ended by a
/// signal. Only for single-threaded processes: with more than one thread (whose locks the copy
/// would inherit held) nothing is forked and the result is an `Unsupported` error.
pub fn fork_and_wait(child: impl FnOnce() -> i32) -> io::Result<Option<i32>> {
    if thread_count()? != 1 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "fork_and_wait: mehr als ein Thread",
        ));
    }
    // SAFETY: the process has exactly one thread (checked just above, and only this thread
    // could start another), so the copy inherits no lock held by another thread and may run
    // any Rust code; it never returns from this function (`exit`).
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid == 0 {
        std::process::exit(child());
    }
    let mut status = 0;
    loop {
        // SAFETY: reaps our own child; `status` is a local `c_int`.
        let r = unsafe { libc::waitpid(pid, &mut status, 0) };
        if r == pid {
            break;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    Ok(libc::WIFEXITED(status).then(|| libc::WEXITSTATUS(status)))
}

/// Effective user id of this process.
pub fn effective_uid() -> u32 {
    // SAFETY: `geteuid(2)` takes no argument, touches no memory and cannot fail.
    unsafe { libc::geteuid() }
}

/// The most memory this process had in use so far, in KiB (`VmHWM`); `None`: the kernel does not
/// say.
pub fn peak_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
    line.split_whitespace().next()?.parse().ok()
}

/// Bytes an unprivileged user may still write on the file system that holds `path`
/// (`f_bavail * f_frsize` from `statvfs(3)`).
pub fn free_space(path: impl AsRef<std::path::Path>) -> io::Result<u64> {
    let s = rustix::fs::statvfs(path.as_ref())?;
    Ok(s.f_bavail.saturating_mul(s.f_frsize))
}

/// Restricts the calling thread (and threads it starts afterwards) to the CPUs in `cpus`
/// (`sched_setaffinity(2)`). An empty list or a CPU number past `CPU_SETSIZE` is `EINVAL`.
pub fn pin_to_cpus(cpus: &[usize]) -> io::Result<()> {
    let max = libc::CPU_SETSIZE as usize;
    if cpus.is_empty() || cpus.iter().any(|&c| c >= max) {
        return Err(Errno::INVAL.into());
    }
    // SAFETY: `cpu_set_t` is a plain bit array, all zeros is the empty set; every index passed
    // to `CPU_SET` is below `CPU_SETSIZE` (checked above); `sched_setaffinity` only reads the
    // local set, whose size is given exactly.
    let r = unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in cpus {
            libc::CPU_SET(c, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set)
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Sets the nice value of this process to `nice` (`setpriority(PRIO_PROCESS, 0, nice)`).
pub fn set_nice(nice: i32) -> io::Result<()> {
    // SAFETY: `setpriority(2)` takes integers and touches no memory.
    let r = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Path [`unlink_on_terminate`] removes; set once, read by the signal handler.
static TERM_UNLINK: std::sync::OnceLock<CString> = std::sync::OnceLock::new();

extern "C" fn on_terminate(_signal: libc::c_int) {
    if let Some(path) = TERM_UNLINK.get() {
        // SAFETY: `unlink(2)` is async-signal-safe; `path` is a NUL-terminated string that lives
        // in a static and is never changed after it was set.
        unsafe { libc::unlink(path.as_ptr()) };
    }
    // SAFETY: `_exit(2)` is async-signal-safe and ends the process without running destructors.
    unsafe { libc::_exit(0) }
}

/// On `SIGTERM` and `SIGINT`: removes `path` (if not empty) and ends the process with status 0
/// at once (`_exit`). The path is fixed by the first call; later calls only reinstall the handler.
pub fn unlink_on_terminate(path: &str) -> io::Result<()> {
    if !path.is_empty() {
        let c = CString::new(path).map_err(|_| io::Error::from(Errno::INVAL))?;
        let _ = TERM_UNLINK.set(c);
    }
    for signal in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: `signal(2)` with `on_terminate`, an `extern "C"` function that only calls the
        // async-signal-safe `unlink(2)` and `_exit(2)` on a string prepared beforehand.
        let r = unsafe {
            libc::signal(
                signal,
                on_terminate as extern "C" fn(libc::c_int) as libc::sighandler_t,
            )
        };
        if r == libc::SIG_ERR {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Set by the handler of [`note_terminate`].
static ASKED_TO_END: AtomicBool = AtomicBool::new(false);

extern "C" fn on_asked(_signal: libc::c_int) {
    ASKED_TO_END.store(true, Ordering::Relaxed);
}

/// From now on `SIGTERM` does not end the process, it is noted ([`asked_to_end`]). A program it
/// starts is ended by the signal as usual.
pub fn note_terminate() -> io::Result<()> {
    // SAFETY: `signal(2)` with `on_asked`, an `extern "C"` function that only sets a flag that no
    // lock guards.
    let r = unsafe {
        libc::signal(
            libc::SIGTERM,
            on_asked as extern "C" fn(libc::c_int) as libc::sighandler_t,
        )
    };
    if r == libc::SIG_ERR {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Whether a `SIGTERM` came since [`note_terminate`].
pub fn asked_to_end() -> bool {
    ASKED_TO_END.load(Ordering::Relaxed)
}

/// Ignores `SIGPIPE`: writing to a closed pipe or socket then fails with `EPIPE` instead of
/// ending the process.
pub fn ignore_sigpipe() -> io::Result<()> {
    // SAFETY: `signal(2)` with `SIG_IGN` installs no code and touches no memory.
    if unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) } == libc::SIG_ERR {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn the_peak_of_the_memory_is_said() {
        // a test program takes more than a megabyte, and less than all of a machine
        let kib = peak_memory().unwrap();
        assert!((1024..64 * 1024 * 1024).contains(&kib), "{kib}");
    }

    #[test]
    fn effective_uid_matches_proc_status() {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with("Uid:")).unwrap();
        let euid: u32 = line.split_whitespace().nth(2).unwrap().parse().unwrap();
        assert_eq!(effective_uid(), euid);
    }

    #[test]
    fn free_space_reports_errors_and_a_value() {
        assert!(free_space(std::env::temp_dir()).is_ok());
        let e = free_space("/gibt/es/nicht/hal-kernel").unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::ENOENT));
    }

    #[test]
    fn pin_to_cpus_rejects_empty_and_out_of_range_lists() {
        assert_eq!(
            pin_to_cpus(&[]).unwrap_err().raw_os_error(),
            Some(libc::EINVAL)
        );
        let past = libc::CPU_SETSIZE as usize;
        assert_eq!(
            pin_to_cpus(&[0, past]).unwrap_err().raw_os_error(),
            Some(libc::EINVAL)
        );
    }

    #[test]
    fn unlink_on_terminate_rejects_a_path_with_nul() {
        let e = unlink_on_terminate("a\0b").unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EINVAL));
        assert!(TERM_UNLINK.get().is_none());
    }

    #[test]
    fn a_terminate_that_is_noted_ends_nothing() {
        note_terminate().unwrap();
        assert!(!asked_to_end());
        send_signal(std::process::id() as i32, libc::SIGTERM).unwrap();
        let begin = std::time::Instant::now();
        while !asked_to_end() {
            assert!(begin.elapsed().as_secs() < 10, "it was not noted");
            std::thread::yield_now();
        }
        // a program started now is ended by it
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        send_signal(child.id() as i32, libc::SIGTERM).unwrap();
        assert_eq!(child.wait().unwrap().code(), None);
    }

    #[test]
    fn send_signal_refuses_groups_and_reports_missing_processes() {
        for pid in [0, -1, -5] {
            assert_eq!(
                send_signal(pid, 0).unwrap_err().raw_os_error(),
                Some(libc::EINVAL)
            );
        }
        send_signal(std::process::id() as i32, 0).unwrap();
        assert_eq!(
            send_signal(i32::MAX, 0).unwrap_err().raw_os_error(),
            Some(libc::ESRCH)
        );
    }

    #[test]
    fn fork_and_wait_reports_the_exit_status_or_refuses_threads() {
        // The test harness runs tests in threads: more than one thread is the normal case here.
        let one = thread_count().unwrap() == 1;
        match fork_and_wait(|| 7) {
            Ok(code) => {
                assert!(one);
                assert_eq!(code, Some(7));
            }
            Err(e) => {
                assert!(!one);
                assert_eq!(e.kind(), io::ErrorKind::Unsupported);
            }
        }
    }

    #[test]
    fn child_isolate_rejects_a_cgroup_path_with_nul() {
        let ns = OwnedFd::from(File::open("/proc/self/status").unwrap());
        let mut c = std::process::Command::new("true");
        let e = child_isolate(&mut c, ns, 0, Some(std::path::Path::new("a\0b"))).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EINVAL));
    }

    #[test]
    fn keep_rights_on_linux_has_no_rights_to_keep() {
        // Linux does not know the Ultar options: nothing is held, nothing is refused.
        assert_eq!(keep_rights(0).unwrap(), None);
    }

    #[test]
    fn child_confine_gives_no_new_privs_and_checks_the_user() {
        let mut c = std::process::Command::new("cat");
        c.arg("/proc/self/status");
        child_confine(&mut c, None, 0);
        let out = c.output().unwrap();
        assert!(out.status.success());
        let status = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(status.lines().any(|l| l == "NoNewPrivs:\t1"), "{status}");
        // a user the child does not have: refused before `exec`
        let mut c = std::process::Command::new("true");
        child_confine(&mut c, Some(effective_uid().wrapping_add(1)), 0);
        assert_eq!(c.status().unwrap_err().raw_os_error(), Some(libc::EPERM));
    }

    #[test]
    fn family_of_finds_the_group_and_the_descendants_that_left_it() {
        use std::os::unix::process::CommandExt;
        // two jobs in the group of the shell, one in a session of its own (as a shell with job
        // control would start it)
        let mut shell = std::process::Command::new("sh");
        shell
            .args(["-c", "sleep 30 & setsid sleep 30 & sleep 30 & wait"])
            .process_group(0);
        let mut child = shell.spawn().unwrap();
        let root = child.id() as i32;
        let mut family = Vec::new();
        for _ in 0..200 {
            family = family_of(root);
            let left = family
                .iter()
                .filter(|pid| parent_and_group(**pid).is_some_and(|(_, group)| group != root))
                .count();
            if family.len() >= 4 && left >= 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(family.contains(&root) && family.len() >= 4, "{family:?}");
        assert!(!family.contains(&(std::process::id() as i32)));
        for pid in &family {
            let _ = send_signal(*pid, libc::SIGKILL);
        }
        let _ = child.wait();
        // gone, or ended and waiting for whoever adopted it (no init in every test container)
        let runs = |pid: &i32| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|stat| Some(stat.rsplit_once(')')?.1.trim_start().starts_with('Z')))
                == Some(false)
        };
        for _ in 0..200 {
            if !family.iter().any(runs) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!family.iter().any(runs), "{family:?}");
        assert!(family_of(1).is_empty() && family_of(0).is_empty() && family_of(-5).is_empty());
    }

    #[test]
    fn processes_of_finds_this_process_and_nobody_for_an_unused_user() {
        assert!(processes_of(effective_uid()).contains(&(std::process::id() as i32)));
        assert!(processes_of(4_000_000_000).is_empty());
    }

    #[test]
    fn child_drop_group_keeps_other_groups() {
        // The effective group is not u32::MAX, so the child keeps its groups and runs.
        let mut c = std::process::Command::new("true");
        child_drop_group(&mut c, u32::MAX);
        assert!(c.status().unwrap().success());
    }
}
