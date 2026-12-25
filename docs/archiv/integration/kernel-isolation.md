# Ultar kernel – isolation stage 1: mount and pid namespaces, per-process rights

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (`prctl`: unknown options are `EINVAL`; branch `offen/prod-kern`) / 2026-12-22 (Firewall: impossible senders, fragments, loopback-bound sockets, table of allowed connections; branch `offen/inv-kern`) / 2026-12-21 (symbolic links: `eigentmp`, branch `offen/fn3-kern`, Linux) / 2026-12-10 · checked against `main` 03ea567b (branch `offen/p4-fehler-fuzz`); sections "Firewall" and "Profiles of the shipped services" against branch `claude/project-thread-xyrk2o` (remediation plan 5.6, 5.7, 6.3) · Evidence: QEMU (`zelltest`, `zell-ext4.sh`, `filtertest`, `sysfuzz.sh` in `ci.sh`; firewall, `angriff-test.sh`, `filtertest` part 7 and `RECHTETEST-INIT` with the CI of that branch, pending); Linux (2026-12-10: 20 host tests of `drivers/kernel/firewall`, `ultar-init` `shipped_services.rs`, `init_rights.rs`); device: cells in use (`jobs` 10/10 on 2026-12-05), a run of `zelltest` or of the system call filter on the device is not recorded

## Purpose

Stage 1 of process isolation (`docs/PLAN.md` §3.7): mount namespaces, pid namespaces and the foundation of
per-process rights, with escape tests. A launcher builds a cell from them: a process that sees only its own file
tree and its own processes and holds only the rights it was left. Later stages build on it: resource groups
(`kernel-memory-groups.md`), identities (`kernel-identities.md`), network isolation (`zell-netz.md`), single-file
binds and `cell_chown` (`zell-chown.md`), and the system call filter per process (security roadmap S4, section
"System call filter" below).

## Structure

### Files

| File | Change |
|---|---|
| `kernel/ultar-kern/src/isolation/` (8 files, 1283 lines, English, no `unsafe`, no `unwrap`) | `rights.rs` bit set · `pid.rs` pid namespaces · `signals.rs` who may signal whom · `mount.rs` mount table · `tmpfs.rs` private RAM trees + symbolic links · `path.rs` path walk inside a view · `calls.rs` the new system calls · `mod.rs` `Isolation`, `ViewTag`, `NsRef` |
| `src/proc.rs` | `Group.iso`, `Group.exe_host`, `Proc.link`; `FdKind::Dir` remembers view path + view tag; `FdKind::Ns`; `load_elf` gets a reader for the dynamic loader; end of a namespace's pid 1 kills the namespace; `infos()` = reader's pid view |
| `src/syscall.rs` | `resolve` → `locate` (every path call), pid translation, right checks, new dispatch entries, `sys_kill`/`sys_tgkill` via `isolation::signals`, `execve` through the view |
| `src/fs.rs`, `src/ext4.rs` | private prefix routed to `isolation::tmpfs`; `disk_link` / `Ext4::link_at` (read a link without following) |
| `src/procfs.rs` | reader's pid namespace, `/proc/<pid>/ns/{mnt,pid}`, `/proc/mounts` of the reader's namespace, `/proc/ultar` only for the initial pid namespace |
| `src/signal.rs` | unused `send` removed (its two callers now go through the permission check) |
| `src/selftest.rs`, `user/Makefile`, `scripts/build-kern.sh` | `zelltest` built, copied to the image, part of the hardware self test |
| `user/zelltest.c`, `zelltest-zelle.c`, `zelltest.h` | the escape tests (129 checks) |
| `tools/kern-test/ci.sh` | adds `/bin/zelltest` + `ZELLTEST: ALLES OK`, the ext4 link test, `BUSCK=` for a prebuilt bus selfcheck |
| `tools/kern-test/zell-ext4.sh` | boots with an ext4 disk and runs `zelltest --ext4` |
| `tools/kern-test/qtest.py` | **harness fix, see "Gate"**: incremental UTF-8 decoding of the serial log |

### System calls added / changed

Added: `unshare` (272), `setns` (308), `pivot_root` (155), `chroot` (161), `symlink` (88), `symlinkat` (266)
– the last two only on tmpfs mounts, elsewhere `EPERM` as before.

Changed:
* `clone` (56): `CLONE_NEWNS`, `CLONE_NEWPID`; other `CLONE_NEW*` now `EINVAL` (were silently ignored).
* `mount` (165), `umount2` (166): real inside a non-initial mount namespace (tmpfs, bind, proc, devtmpfs,
  read-only, remount, `MNT_DETACH`); **in the initial namespace still "return 0, no effect"** as before, plus
  the `MOUNT` right check.
* `prctl` (157): `PR_CAPBSET_READ`/`PR_CAPBSET_DROP` for the modelled capabilities, `PR_ULTAR_RIGHTS_GET`
  (0x554c5200), `PR_ULTAR_RIGHTS_DROP` (0x554c5201), the other Ultar options named below, and since 2026-12-23 exactly
  these options of Linux (`ultar_sysfilter::prctl`, host-tested): `PR_SET/GET_NAME` (per thread, 15 bytes; also shown as
  `/proc/<pid>/comm` – the kernel's own lists and messages keep the program's name), `PR_SET/GET_PDEATHSIG`,
  `PR_SET/GET_DUMPABLE`, `PR_SET/GET_KEEPCAPS`, `PR_SET/GET_NO_NEW_PRIVS` (`NoNewPrivs:` in `/proc/<pid>/status`),
  `PR_GET/SET_SPECULATION_CTRL`. A child inherits the values, `execve` leaves only no_new_privs. The kernel writes no
  memory dumps, shows nobody another program's memory or descriptors, honours no set-id bits and keeps rights over a
  change of user, so these switches need no further effect. **Every other option is `EINVAL`** and named once in the
  kernel log (`[prctl] option … is not provided`). Before, an unknown option returned 0: a program took a protection
  for switched on that does not exist (`PR_SET_SECCOMP`, `PR_SET_MDWE`, `PR_SET_SECUREBITS`), and `PR_GET_NAME` left the
  buffer as it was. `PR_CAP_AMBIENT` is `EINVAL` on purpose: rights always pass to a child and over `execve`, there is no
  second set to clear.
* Path calls now resolve through the caller's view: `open`, `openat`, `stat`, `lstat` (now really no-follow,
  only matters where links exist), `newfstatat`, `access`, `faccessat`, `mkdir(at)`, `unlink(at)`, `rmdir`,
  `rename(at)`, `readlink(at)`, `chdir`, `execve` (program, `#!` interpreter, ld.so), `bind`/`connect` of
  Unix sockets. `open` honours `O_NOFOLLOW`. `rename` into `/proc` or `/dev` is `EPERM`.
* Pid calls translate numbers: `getpid`, `gettid`, `getppid`, `getpgrp`/`getpgid`, `setsid`/`getsid`,
  `set_tid_address`, `fork`/`vfork`/`clone` results and `*_SETTID`, `wait4`, `kill`, `tkill`, `tgkill`.
  `tgkill(.., 0)` now returns 0 for an existing thread (was `ESRCH`).
* Right gates: `reboot` (169), `init_module`/`delete_module`/`finit_module` (175/176/313),
  `settimeofday`/`clock_settime`/`adjtimex`/`clock_adjtime` (164/227/159/305) → `EPERM` without the right;
  with it unchanged (`reboot` works, the others are still `ENOSYS`). Opening `/dev/fb0`, `/dev/input/*` needs
  `RAW_DEVICE`, writing `/proc/ultar/firewall|verbund` needs `NET_ADMIN` (`EACCES`).

Defaults: every program started by the kernel has all rights, the initial namespaces and root `/`; for such a
process path resolution is the same lexical normalisation as before (no extra lookups).

### Firewall (remediation plan 5.7, SECURITY-AUDIT S-10, 2026-12-10)

Rules and the decision per packet are the host-tested crate `drivers/kernel/firewall` (`ultar-firewall`, `no_std`,
no `unsafe`, 27 tests in the crate loop of `tools/kern-test/ci.sh`); the kernel (`src/firewall.rs`) holds one rule
set and the counters. Inbound is closed by default: only answers to own connections, the loopback and ports opened
with `offen [tcp|udp] <port> [nutzer <uid>]` get in. With `nutzer` a port counts only for sockets that this user
created (the kernel keeps the creator's effective uid per socket, `Sock::uid`): `offen 47810 nutzer 833` makes the
mesh port reachable only while `ultar-mesh` is on and listens itself – off, crashed or another program (root
included) on the port means closed, and the service needs no `net_admin`. The developer access opens 2222 the same
way for uid 850 (`start.rs`, `integration/ssh.md`). Frames from a network card with a loopback source or destination are dropped
(before, any `127.x` sender passed – a one-way UDP injection into services that trust the loopback). Since
2026-12-22 also dropped: a sender nobody can be (`0.0.0.0/8`, multicast, reserved, broadcast) or that is this device's
own address, and every IP fragment (the kernel reassembles nothing; `ultar_firewall::ipv4`). The rules are for what
comes from outside: what the device sends to its own network address reaches a service there without `offen`, like
over the loopback (2026-12-24, finding N-2; a cell is refused before, `zell-netz.md`). A socket bound to
`127.0.0.0/8` gets nothing sent to another address, even on an opened port (`gebunden_fuer`). Outbound is open
by default except `sperre [tcp|udp] <port>` and `sperre ziel <a.b.c.d>[/n]` (lifted with `entsperre …`): `connect`
and `sendto` end with `EPERM`, the loopback is never blocked; the kernel's own traffic (DHCP client, kernel mesh, echo
answers) does not pass these rules. Shipped is one block, the cloud metadata service `169.254.169.254`. Why not closed
by default: DHCP, DNS, updates, mesh, relay, browser and cell networks would break, and what a cell may do is already
its `network` right. A bad line of the rule file does not apply and is reported in the kernel log; a line a program writes
to `/proc/ultar/firewall` holds at once, a bad one is told to its writer (`EINVAL`, since 2026-12-25; before, a write without
`O_TRUNC` mixed the line with the old text and nobody heard of it). Per card and per user (2026-12-25, `karten.rs`,
`netz-ton-mehrfach.md` N5/N6): `karte <name> zu` lets nothing uninvited in over this card, also on an opened port;
`nutzer <uid> nur <card>[,…]|aus` keeps what this user sends on these cards. QEMU:
`angriff-test.sh` in `ci.sh` (`ANGRIFF: ALLES OK`, port only for uid 4242 stays invisible to a root service) and
`nettest` (outgoing blocks on all four network cards).

What is allowed, exactly (read from the code 2026-12-22, `firewall.rs`, `socket.rs`, `isolation/net.rs`,
`rootfs/etc/ultar/firewall`). **There is no default deny for outgoing traffic.**

| Direction | Who | Allowed |
|---|---|---|
| in | everybody | answers: an own TCP connection, a UDP peer the socket sent to (the last 16) or is connected to |
| in, new | uid 833 (`ultar-mesh`) | TCP and UDP 47810, only while it listens |
| in, new | uid 854 (`ultar-printd`) | UDP 5353, only during a search |
| in, new | uid 850 (`ultar-sshd`) | the developer access's port, only when it is switched on |
| in | – | ping is not answered (`ping aus`); closed ports stay silent (no reset, no ICMP) |
| out | every process in the host's network namespace – **services included, whatever right they hold** | everything but `sperre …` (shipped: `169.254.169.254`, all protocols, since 2026-12-22 ping too) |
| out | cell with the `network` right | internet and the configured DNS servers on port 53; no private or link-local range, not this device |
| out | cell without it | nothing (`ENETUNREACH`) |

A socket needs no right of its own: `AF_INET` stream and datagram sockets are open to every process, also for ports
below 1024; raw sockets exist only for ICMP echo and only for uid 0; `AF_PACKET` exists only for the frames of a sign-in at a cable (EAPOL, right `NET_ADMIN`, `netz-anmeldung.md`), IPv6 is off unless the firewall file says `ipv6 an` (`ipv6.md`). "No network" in the
comment of a service file (`docsignd`, `modeld`, `ocrd`, the driver processes) therefore describes what the program
does, not a barrier the kernel enforces.

### Profiles of the shipped services (remediation plan 5.6, SECURITY-AUDIT S-09, 2026-12-10)

Every service runs under a filter profile (since SEC-7, 2026-12-21; before, `launcher` and `foreign` ran
unfiltered): `app`, or the service profiles `time` (`app` + `clock_settime`, `netd`), `mount` (`app` +
`mount`/`umount2`, `volumed`) and `cell` (`app` + `unshare`, `pivot_root`, `mount`, `umount2`; `launcher` and
`foreign`, which build cells), which a service file may name only together with the matching kernel right (`time` →
`set_time`, `mount` and `cell` → `mount`; test `a_profile_beyond_app_goes_only_with_its_right`). Every cell the two
build narrows `cell` to `app` before its program runs – app cells, the mesh jobs' cells (`ultar-launcher` `jobs.rs`
`limits`) and the installation/inspection cells of foreign packages (`ultar-foreign` `cellrun.rs` `cell_filter`;
before SEC-7 these two ran without a filter). As root run
only `ident` (`/proc/ultar/ident` is shown to uid 0 only) and `firstboot` (once); `updated` runs as 841.
`ultar-init/tests/shipped_services.rs` keeps the root list with reasons and the list of the eight network-facing
services (none root, each with its profile); `dienste-e2e` and `init-e2e` read `/proc/ultar/rechte` in QEMU. PID 1
itself starts with `Rights::INIT` (every right but `load_driver`, `integration/ultar-init.md`).

### System call filter (security roadmap S4, 2026-12-05)

An **allowlist per thread**: a bitmap over the call numbers 0–511 (`ultar_sysfilter::Filter`, 64 bytes). The logic
(bitmap, profiles, "only narrower", inheritance) is the pure, host-tested crate `system/core/ultar-sysfilter`
(`no_std`, 7 unit tests); the kernel part is `src/isolation/sysfilter.rs`.

| Piece | Where | What |
|---|---|---|
| `Proc.sysfilter: Option<Arc<Filter>>` | `src/proc.rs` | `None` = unfiltered (everything the kernel starts); `clone` (thread or process) copies the parent's `Arc`, `execve` keeps it |
| check | `proc::on_syscall` | in the lookup of the calling thread it does anyway (under `PROCS`, no lock of its own): one bit test; the result goes to `syscall::dispatch(f, allowed)`, whose first arm answers a refused call with `EPERM` before anything else runs. `syscall` and `int 0x80` both enter here |
| `prctl(PR_ULTAR_SYSCALLS_LIMIT 0x554c5205, ptr)` | `isolation/sysfilter.rs` | new filter = the 64-byte bitmap at `ptr`, only if it is a subset of the current one; a wider one is `EPERM` and changes nothing; bad pointer `EFAULT` |
| `prctl(PR_ULTAR_SYSCALLS_PROFILE 0x554c5206, n)` | same | current filter ∩ profile `n` (1 = `app`, 2 = `time`, 3 = `mount`, 4 = `cell`); unknown number `EINVAL`; can only narrow |
| `prctl(PR_ULTAR_SYSCALLS_GET 0x554c5207, ptr)` | same | 0 unfiltered / 1 filtered; with `ptr` ≠ 0 the bitmap is written there |
| log | same | `[filter] <pid> <name>: Aufruf <nr> verweigert (EPERM, <n> insgesamt)`, at most 8 lines per second, the rest only counted |
| `prctl(PR_ULTAR_SYSCALLS_ARGS 0x554c520f, 1)` | same | switches on the **argument rules** of `app` (`ultar_sysfilter::argumente`) for the thread and every later child, never off; `0` reads them (0/1). Under them `clone` with a namespace flag, `ioctl` `TIOCSTI`/`TIOCLINUX`, `socket`/`socketpair` other than `AF_UNIX`, `AF_INET`, `AF_INET6` and Netlink `NETLINK_ROUTE`, and the `prctl` options that set id or device windows, the protection probes and `PR_SET_MM` are `EPERM` (checked in `syscall::dispatch` before the call, counted like a refused number). Every cell switches them on after `app` (launcher stage, mesh jobs, foreign-package cells); services with `syscalls = "app"` do not (`devd`, `seat`, `compositor` read device events over Netlink) – since SEC-7 (2026-12-21, OFFEN-PLAN 7.13 (3)) |
| `/proc/ultar/sysfilter` | same, `src/procfs.rs` | `verweigert <n>` (refused calls since start) and `letzter <nr>` (`-` before the first); readable by all, since SEC-7 (2026-12-21, `schutztest`) |
| `/proc/<pid>/status` `Seccomp:` | `src/procfs.rs` | 0 without, 2 with a filter (as Linux) |
| `prctl(PR_ULTAR_NET_OFF 0x554c5210)` / `_GET 0x554c5211` | `isolation/net.rs`, `Isolation::netz_aus` | not part of the filter, but set beside it by `ultar-init` (`netz = "aus"`): `socket(AF_INET, …)` (TCP, UDP, ICMP) is `EACCES` for the process and every later child, across `execve` and in a new network namespace; no option clears it. A socket another process hands over (`SCM_RIGHTS`) keeps working. Driver processes the kernel starts itself carry it too. Since 2026-12-23 (`zell-netz-e2e.sh`) |
| `/proc/ultar/rechte` column `netz` | `src/procfs.rs` | `aus` with that lock, else `an`; `init-e2e.sh` and `dienste-e2e.sh` compare it with the service file |
| `/proc/ultar/rechte` column `filter` | same | number of allowed calls, `-` = none |

Profile `app` (`Profil::App`): every number Linux x86_64 has assigned (0–334, 424–469) except 67 calls an app never
needs – `ptrace`, `process_vm_readv/writev`, `kcmp`, `pidfd_getfd`, `process_madvise`; `mount`, `umount2`,
`pivot_root`, `chroot`, `unshare`, `setns`, the new mount API (`open_tree`, `move_mount`, `fsopen`, `fsconfig`,
`fsmount`, `fspick`, `mount_setattr`, `open_tree_attr`); `init_module`, `finit_module`, `delete_module`, `kexec_*`;
`reboot`, `swapon/off`, `iopl`, `ioperm`, `syslog`, `acct`, `quotactl(_fd)`, setting the clock and host names;
`bpf`, `perf_event_open`, `userfaultfd`, `io_uring_*`, `name_to_handle_at`/`open_by_handle_at`, the key ring, and
the dead legacy calls (list: `APP_VERBOTEN` in the crate). 314 numbers stay allowed. `clone3`, `statx`, `rseq` and
other calls the kernel may not have stay allowed on purpose: the C library takes its fallback only on `ENOSYS`,
never on `EPERM`. Numbers nobody assigned (335–423, 470 and above, x32 numbers) are refused.

Who sets it: the app launcher in stage 2 of every app cell on the Ultar kernel, last in `confine` (after the view,
the ids and the rights, which need calls the profile forbids; `--syscalls app`, `CellLimits.syscalls`, read back
with `PR_ULTAR_SYSCALLS_GET`), and `ultar-init --launch` for every service whose file says `syscalls = "app"`
(last step before `execve`, only on a kernel with rights). Shipped with it (06.12.2026, PRE-PRODUCTION-READY P1.3): every service except eleven that needed a call the profile refuses; since 2026-12-10 (plan 5.6) and SEC-7 (2026-12-21, profile `cell`) none is left. The list (`UNFILTERED`, now empty) is a test: `ultar-busd` `every_service_runs_under_the_system_call_filter_unless_listed` fails for a service that is neither filtered nor listed with its reason. A refused call fails `init-e2e.sh`, `svc-e2e.sh`, `dienste-e2e.sh`, `desktop-e2e.sh` and the VMware gate (`tools/vm/vmware-input-e2e.sh`, the serial log of the installed system).

Why per thread and not per group: only the thread itself changes its filter, so the bit test needs no
synchronisation with siblings on other cores (Linux seccomp without `TSYNC` behaves the same). Why no
`no_new_privs` requirement: the kernel honours no set-id bits (`cred.rs`), so a filter cannot be used to make a
privileged program fail half way.

### Design (stage 1)

Scope of this stage: **mount namespaces + pid namespaces + the foundation of per-process rights**, with escape
tests (`user/zelltest.c`). Everything else of §3.7 (net/uts/ipc/user/dev namespaces, the group tree, profiles)
is out of scope and listed at the end.

#### 1. What exists today

* `proc.rs`: thread groups (`Group`: address space, fds, cwd, exe) and threads (`Proc`: pid/tgid/ppid/pgid, all
  global numbers), one global list `PROCS` under one spin lock, round-robin scheduler, `end_group` for exits.
* `fs.rs`: **one global, path-keyed tree**. A path string is looked up in the RAM layer, then in the disk mounts
  (`MOUNTS`, FAT/ext4, set once at boot), `/dev` and `/proc` are synthetic prefixes. There are no inodes or
  dentries; file descriptors remember the *path string* (`FdKind::File{path}`, `FdKind::Dir{path}`).
  Symbolic links exist only inside ext4 (followed inside `Ext4::lookup`, relative to that filesystem's root);
  `symlink(2)` returns `EPERM`.
* `syscall.rs`: Linux numbers. `resolve(dirfd, path)` = lexical normalisation against cwd or the directory fd.
  `mount`/`umount2` (165/166) are **no-op stubs returning 0**; `chroot`, `pivot_root`, `unshare`, `setns` are
  not implemented (`ENOSYS`); `clone` silently ignores every `CLONE_NEW*` flag; `prctl` returns 0 for
  everything; every process is "root" and may do everything (reboot, kill anything, open the frame buffer,
  write the firewall).
* No capabilities, no sandbox, no cgroups in the kernel (`docs/legacy/KERN.md` K4 lists namespaces as open;
  `SICHERHEIT-KERN.md` names "rights per program" as the next step; `ZELLEN.md` describes cells on Linux).

#### 2. Model

Three coordinate systems for paths:

| Name | Meaning |
|---|---|
| host path (H) | key in the kernel's global tree, what `fs::open` takes (unchanged) |
| namespace path (N) | path in the mount tree of one mount namespace; the mount table maps N → H |
| view path (V) | what the process passes to system calls; `N = root ⊕ V` (`root` = chroot directory) |

**Every** path a process hands to the kernel is a V path. It is normalised component by component in V
coordinates (`..` is clamped at the view root, symbolic links are resolved in V coordinates, an absolute link
target restarts at the *view* root) and only the final result is translated V → N → H. Nothing a process stores
(cwd, exe, the base of a directory fd) is ever an H path that is fed back into resolution, so there is no input
from which a path outside the root could be formed. That is the whole escape argument; the tests attack each
of its three inputs (`..`, links, directory fds).

##### 2.1 Data structures (new module `src/isolation/`)

```
MountNs   { id, epoch: AtomicU64, mounts: Mutex<Vec<Mount>> }      // table is never empty: "/" always exists
Mount     { at: String (N path), source: Source, read_only: bool }
Source    = Tree(String)              // a subtree of the host tree (bind, proc, devtmpfs, the initial "/")
          | Tmpfs(Arc<Tmpfs>, sub)    // (a directory of) a private RAM tree; freed with its last mount
PidNs     { id, level, parent: Option<Arc<PidNs>>, next: AtomicU64, init: AtomicU64, dead: AtomicBool,
            map: Mutex<Vec<(local, global)>> }
PidLink   { ns: Arc<PidNs>, global }  // one per thread; Drop removes its numbers from every level
Rights(u64)                           // bit set, only ever shrinks
Isolation { mnt: Arc<MountNs>, root: String (N path), root_id, pid_ns_children, rights }           // in Group
ViewTag   { ns id, ns epoch, root id }  // identity of a view, stored in every directory descriptor
```

* `Group` gets one field `iso: Isolation` (threads of a group share view, pid namespace and rights – a thread
  with other rights than its siblings in the same address space would be meaningless) and `exe_host` (the host
  path of the running program, for `/proc/<pid>/exe`; `exe` stays the view path the process itself sees).
* `Proc` gets one field `link: PidLink` (it also names the pid namespace the thread lives in).
* Files: `isolation/{mod,rights,pid,signals,mount,tmpfs,path,calls}.rs`; hooks in `proc.rs` (fields, exit of
  pid 1, `/proc` view), `syscall.rs` (`locate` replaces `resolve`, pid translation), `fs.rs` (private
  prefix, `disk_link`), `ext4.rs` (`link_at`), `procfs.rs` (reader's view, `ns/`).
* Kernel-internal numbers stay **global** (`pid`, `tgid`, `ppid`, `pgid`, scheduler, `Wait::Child`); numbers
  are translated only at the system-call boundary and in `/proc`.
* A tmpfs is stored in the existing RAM layer under a host prefix that contains a NUL byte
  (`/\0tmpfs/<id>`). No path coming from a C string can contain NUL, so it is unreachable except through a
  mount; `fs.rs` treats the prefix as RAM-only and hides it from the listing of `/`.
* Lock order: `PROCS` → (`MountNs.mounts` | `PidNs.map` | tmpfs registry → `RAM`). `PROCS` is never taken
  while one of the inner locks is held. Path walking snapshots the view under `PROCS` and walks without it
  (because `/proc` lookups take `PROCS` themselves).

##### 2.2 Mount namespace

* `clone(CLONE_NEWNS)` / `unshare(CLONE_NEWNS)`: new namespace with a **copy** of the caller's table. All
  namespaces are private; there is no propagation (`MS_PRIVATE`/`MS_SLAVE` are accepted as no-ops, `MS_SHARED`
  is `EINVAL`).
* `mount(2)` inside a non-initial namespace: `tmpfs`/`ramfs` (fresh private RAM tree), `MS_BIND` (alias of an
  existing directory of the caller's view; sub-mounts of the namespace are not carried over, i.e. non-recursive),
  `proc` (pid-namespace aware, see 2.3), `devtmpfs`. `MS_RDONLY` is recorded and enforced (`EROFS` on
  create/write-open/mkdir/unlink/rename/symlink); `MS_REMOUNT` changes only that flag. Anything else: `ENODEV`.
  At most 256 mounts per namespace (`ENOSPC`).
* `umount2(2)`: the target must be a mount point (`EINVAL`), `/` cannot be unmounted (`EINVAL`), child mounts
  → `EBUSY` unless `MNT_DETACH`, which removes the whole subtree.
* `pivot_root(new_root, put_old)`: `new_root` must be a mount point, `put_old` a directory strictly below it;
  the table is re-prefixed (mounts under `new_root` move to `/`, everything else under `put_old`), the
  namespace epoch is bumped. `umount2(put_old, MNT_DETACH)` afterwards removes every mount of the old tree from
  the table: after that there is no table entry through which an outside path could be named at all.
* `chroot(2)`: sets `root` of the calling group (N path). Works in every namespace including the initial one.
* **The initial namespace is the kernel's base tree and is not changed by `mount(2)`**: there `mount`/`umount2`
  keep today's behaviour (return 0, no effect; only the new right check is added). Reason: kernel-internal
  code (console, self test, DHCP writing `/etc/resolv.conf`, `/run/ultar/...`) works on host paths, and
  existing init programs call `mount` and expect 0. Making the base tree mutable is a later step.
* Deviation from Linux, deliberate: `chroot`, `pivot_root`, `setns(mnt)` set cwd to `/` of the new view
  (on Linux a stale cwd outside the new root is the classic chroot escape; here cwd is a V path and can never
  point outside, resetting it only avoids a silently re-interpreted cwd).
* Symbolic links: `symlink(2)`/`symlinkat(2)` work on tmpfs mounts and, since 2026-12-25, for an app in its own data
  on a disk, where only the app follows them (`zell-chown.md`, "Links of an app"); elsewhere `EPERM` as before, nothing
  changes in the legacy tree; the host's shared `/tmp` keeps `EPERM` – decided 2026-12-10, OFFEN-PLAN 3.13.
  A program that needs links in its scratch folder runs under `eigentmp` (`kernel/ultar-kern/user/eigentmp.c`):
  own mount namespace, a tmpfs at `/tmp/eigentmp` as `TMPDIR`, then exec – the link tests of `handover.rs` and
  `files_gate.rs` on the device (`eigentmp --pruefen` in `ci.sh`). `readlink`, `lstat`, `O_NOFOLLOW`, `unlink`, `rename` handle them. For a
  *confined* view (not initial namespace with root `/`), ext4 links are also resolved by the walker (ext4's own
  internal following would resolve an absolute target against the filesystem root, i.e. outside a bind
  mount). The unconfined legacy view keeps the old behaviour and the old cost exactly.

**The fd rule.** A directory fd remembers the view path it was opened with and a *view tag*
`(mount namespace id, namespace epoch, root id)`. `openat`/`fstatat`/`mkdirat`/`unlinkat`/`renameat`/
`readlinkat`/`faccessat`/`symlinkat` with that fd as base:
1. tag differs from the caller's current view (other namespace, `pivot_root` or `chroot` since the open)
   → `EXDEV`;
2. otherwise the relative path is resolved from the remembered *view* path inside the caller's view (so
   `fd + "../../.."` is clamped at the root like any other path).
Reading the listing of an inherited directory fd (`getdents`) and reading/writing inherited *file* fds stays
possible: an open file is a deliberate hand-over by whoever opened it (that is how a launcher passes a single
file into a cell). `fchdir` does not exist in this kernel (`ENOSYS`), so a directory fd cannot become cwd.

##### 2.3 PID namespace

* `clone(CLONE_NEWPID)`: the child is pid 1 of a new namespace. `unshare(CLONE_NEWPID)`: the *next children*
  go into a new namespace (the caller keeps its pid), like Linux. Nesting up to 8 levels (`ENOSPC` beyond).
* Every thread has one number per level from its own namespace up to the initial one. A process is *visible*
  in a namespace iff it has a number there (its own namespace and all ancestors). The parent namespace sees the
  real (its own) numbers.
* Translated at the boundary: `getpid`, `gettid`, `getppid` (0 if the parent is not visible), `getpgid`/
  `getpgrp`/`getsid`/`setsid`, `set_tid_address`, return value of `fork`/`vfork`/`clone` and
  `PARENT_SETTID`/`CHILD_SETTID`, `wait4` (argument and result), `kill`, `tkill`, `tgkill`.
  `kill(-1)`, `kill(0)` and `kill(-pgid)` only reach visible processes (`kill(-1)` never the pid 1 of the
  sender's own namespace). An invisible pid is `ESRCH`.
* Process groups (since 2026-12-10, `isolation/signals.rs` `set_group`/`group_of`; until then `setpgid` was
  accepted and did nothing): `setpgid(pid, pgid)` moves only the caller or a child of its own (else `ESRCH`), into
  a new group named after it or into a group with a living member the caller sees (else `EPERM`); every thread of
  the process moves. `getpgid(pid)` names the group in the caller's namespace (0 when its leader is not visible
  there). `setsid` makes the caller lead a new group (there are no sessions). Joining a group gives no power over
  its members: `kill(-pgid)` asks the signal verdict for each of them. The terminal stops a program with what it
  started this way (`apps/ultar-terminal/src/run.rs`). Check: `spawntest` part 4 (in `ci.sh`, CI job `kernel`);
  not run locally on 2026-12-10 (no QEMU in the checking container).
* pid 1 semantics: (a) when the first process of a namespace ends, every other process in the namespace (and
  nested ones) is killed with `SIGKILL` and the namespace is closed (`fork` into it → `ENOMEM`, as Linux);
  (b) a signal sent to the namespace's pid 1 **from inside** is dropped unless pid 1 installed a handler for
  it (`SIGKILL`/`SIGSTOP` from inside are always dropped); from an ancestor namespace it is an ordinary process.
  Not done: re-parenting of orphans to pid 1 – this kernel has no re-parenting at all (orphans get ppid 0 and
  are reaped by the kernel), and that stays the same inside a namespace.
* `/proc` shows the **reader's** pid namespace: only visible processes, with the reader's numbers; `self` is
  the reader. `/proc/<n>` of an invisible process does not exist (`ENOENT`). `/proc/ultar/*` (kernel log,
  firewall, mesh) exists only for readers in the initial pid namespace. `/proc/<pid>/ns/{mnt,pid}` can be
  opened (namespace handle fd) and `readlink` gives `mnt:[id]` / `pid:[id]`.
  (Linux binds a proc mount to the pid namespace of the mounter; binding to the reader is simpler and never
  shows more than the reader may see.)
* `setns(fd, CLONE_NEWNS)`: caller must hold `MOUNT`, be single-threaded and not be chrooted; root and cwd
  become `/` of the target. `setns(fd, CLONE_NEWPID)`: target must be the caller's pid namespace or a
  descendant; affects future children.

##### 2.4 Rights

Bit set per thread group, all bits set for programs started by the kernel (so nothing changes for existing
programs), inherited by `fork`/`clone`/`execve`, can only be dropped, never regained (there is no call that
sets a bit).

| Right | Linux capability it answers to | Checked at |
|---|---|---|
| `MOUNT` | `CAP_SYS_ADMIN` (21) | `mount`, `umount2`, `pivot_root`, `chroot`, `unshare`/`clone` with `CLONE_NEW*`, `setns` → `EPERM` |
| `NET_ADMIN` | `CAP_NET_ADMIN` (12) | opening `/proc/ultar/firewall` for writing → `EACCES` (and nothing can be renamed into `/proc` or `/dev`: `EPERM`) |
| `LOAD_DRIVER` | `CAP_SYS_MODULE` (16) | `init_module`, `finit_module`, `delete_module` → `EPERM` (with the right: `ENOSYS` as today) |
| `KILL_ANY` | `CAP_KILL` (5) | `kill`/`tkill`/`tgkill`: without it only the own group and descendants → `EPERM` |
| `SET_TIME` | `CAP_SYS_TIME` (25) | `settimeofday`, `clock_settime`, `adjtimex` → `EPERM` (with the right: `ENOSYS` as today) |
| `RAW_DEVICE` | `CAP_SYS_RAWIO` (17) | opening `/dev/fb0`, `/dev/input/*` → `EACCES` |
| `REBOOT` | `CAP_SYS_BOOT` (22) | `reboot` → `EPERM` |

Interface: `prctl(PR_CAPBSET_READ=23, cap)` → 1/0 and `prctl(PR_CAPBSET_DROP=24, cap)` with the Linux
capability numbers above (existing container tools already issue these), plus Ultar-native
`prctl(PR_ULTAR_RIGHTS_GET=0x554c5200)` → bit mask and `prctl(PR_ULTAR_RIGHTS_DROP=0x554c5201, mask)`.
Profiles (§3.7) will later be applied by the kernel at process start through the same drop path.

#### 3. Linux-compatible calls added or changed

`clone` (56: `CLONE_NEWNS`, `CLONE_NEWPID`; other `CLONE_NEW*` → `EINVAL` instead of being ignored),
`unshare` (272), `setns` (308), `mount` (165), `umount2` (166), `pivot_root` (155), `chroot` (161),
`symlink` (88), `symlinkat` (266), `prctl` (157), `readlink`/`readlinkat`, `lstat`/`newfstatat(AT_SYMLINK_NOFOLLOW)`,
`open`/`openat` (`O_NOFOLLOW`, fd rule, device right), all path calls (view translation), all pid calls (2.3),
`reboot`, `init_module`/`delete_module`/`finit_module`, `settimeofday`/`clock_settime`/`adjtimex` (right checks).

#### 4. Deliberately out of scope for stage 1

* net / uts / ipc / user / dev namespaces (`clone`/`unshare` with those flags fail with `EINVAL`).
* The group tree (cgroups): no memory/CPU/process-count limits; a tmpfs has no size limit (it lives in the same
  RAM layer as today's `/tmp`).
* System-call filters, per-path file permissions, uid/gid (every process is still uid 0), signed profiles.
* Mutable initial namespace (`mount` in the base tree), mount propagation, recursive bind, bind of single
  files, real device/disk filesystems inside a namespace, `mount_setattr`/`open_tree`/`move_mount`, `openat2`.
* Re-parenting of orphans to a namespace's pid 1; `fchdir`; `SCM_RIGHTS` (not in the kernel yet, so a directory
  fd cannot be sent into a cell anyway).
* Unix-socket paths are translated through the view (so they are separated by the mount namespace), abstract
  sockets are not separated further (that belongs to the net namespace stage).

#### 5. How a launcher builds a cell (what `zelltest` does)

```
clone(CLONE_NEWNS | CLONE_NEWPID | SIGCHLD)          child is pid 1 of the cell
mount("tmpfs", <dir>, "tmpfs")                        the cell's root (must be a mount point)
mount(<host dir>, <dir>/bin, MS_BIND | MS_RDONLY)     what the cell may see of the host, read-only
pivot_root(<dir>, <dir>/alt); chdir("/"); umount2("/alt", MNT_DETACH)
mount("proc", "/proc", "proc")                        optional: shows only the cell's processes
prctl(PR_ULTAR_RIGHTS_DROP, mask)                     at least MOUNT, so the view is final
execve(...)
```
Descriptors the launcher leaves open are handed over on purpose (files: usable; directories: listable, not a
base for paths; a namespace handle is only usable with `MOUNT`). A launcher closes what the cell must not get.

## Behaviour and limits

### Limits

* Out of scope of this stage: uts/ipc/user/dev namespaces, profiles. The system call filter came later (section
  "System call filter"): numbers only, no argument checks (`clone` flags, `ioctl` requests, `prctl` options pass
  if the number does); one profile (`app`); `unshare` with `CLONE_NEWNET` is refused in a filtered cell, so a
  cell must make its namespaces before the filter (the launcher does). User and
  group ids came later (`kernel-identities.md`).
  (Network namespaces and the "internet only" barrier came later – `zell-netz.md`.)
  (The group tree with memory and process limits came with stage 2 – `kernel-memory-groups.md`; a cell can
  no longer exhaust RAM. CPU time per group is counted (`cpu.stat`); CPU limits and weights are missing.)
  A cell can still reach host services on 127.0.0.1 unless it is in a network namespace of its own
  (`zell-netz.md`).
* `mount`/`umount2` in the **initial** namespace are still the old no-op that returns 0 (kept on purpose so
  existing init programs and the kernel's own host-path users do not change; see design §2.2).
* No re-parenting of orphans to a namespace's pid 1 (the kernel has no re-parenting; orphans are reaped by
  the kernel as before).
* Bind mounts: not recursive; single files onto files since `docs/integration/zell-chown.md`; `MS_MOVE`, shared propagation → `EINVAL`; no device/disk
  file systems inside a namespace (`ENODEV`). A process that keeps `MOUNT` can remount a read-only bind
  read-write – a cell must drop `MOUNT` (the tests do).
* Symbolic links are created on tmpfs, by the install cell and by an app in its own data (`zell-chown.md`) only.
* `/proc` is bound to the reader's pid namespace, not to the mounter's (design §2.3).
* A descriptor gives no more than the mount it was opened below: opened once more through `/proc/self/fd/N`, a file of a
  read-only bind stays read-only (`EROFS`; until 2026-12-24 a cell could write to it that way), and `/proc/self/fd/N/name`
  leads into the folder with the same checks as the folder itself. `noexec` holds for files of every size (until then not for
  those the kernel does not hold in memory, from 64 MiB on).
* `LOAD_DRIVER` guards the driver control files (`kernel-device-interfaces.md`); `SET_TIME` guards setting the
  clock (built 2026-12-03, checked by `zelltest`).
* Not tested: nested pid namespaces deeper than one level and the 8-level limit; the 256-mount limit;
  `setns(CLONE_NEWPID)`; `kill` of a cell's pid 1 from the host while cell threads run on another core
  (the code path is the same as the tested normal exit, but there is no dedicated test); ext4 as a *writable*
  root (`ultar-compat`) with cells – tested was ext4 read-only root + FAT.
* Cost: in a confined view every path component is checked for a link (on ext4: one directory lookup per
  component, no cache yet). Unconfined processes are not affected. Pid lookup in a namespace is linear in the
  number of threads of that namespace.

## Verification

### What the escape tests cover

1. Files outside the root: `..` chains (absolute, relative, from a sub-directory) → `ENOENT`; absolute and
   relative symbolic links, a link loop → `ENOENT` / `ELOOP`; a directory fd inherited from the host, one opened
   by the cell before `pivot_root`, one inherited into a chroot → `EXDEV` for `openat`, `fstatat`, `mkdirat`,
   `unlinkat`; `fchdir` fails; ext4 links (absolute, relative, directory link) inside a chroot → `ENOENT`.
2. Processes outside: `kill(2..300, 0)`, `kill(-1)`, `tkill`, `tgkill`, `waitpid` on host numbers → `ESRCH` /
   `ECHILD`; `/proc` lists exactly pid 1; the host bystander is alive afterwards.
3. Mounting over the host tree: a tmpfs over `/bin` in the cell – the host checks at that moment that its
   `/bin` is intact; after the cell: no file, link or directory of the cell exists in the host tree and the
   private trees never appear in the host's `/` listing.
4. Rights: after dropping, `mount`, `umount2`, `unshare`, `clone(CLONE_NEWPID)`, `chroot`, `pivot_root`,
   `setns` (with an inherited handle of the host's namespace), `reboot`, set clock, load driver → `EPERM`,
   `/dev/fb0` → `EACCES`; `prctl` tricks, `fork` and `execve` do not bring a right back; without `KILL_ANY`
   a sibling and pid 1 cannot be signalled; without `NET_ADMIN` the firewall cannot be opened for writing.
5. `/proc` of the parent: entries and namespace handles of host pids → `ENOENT`; kernel log and firewall
   (`/proc/ultar/*`) → `ENOENT`.
Positive: files, links, rename, directories, read-only bind (`EROFS`), `openat` with an own directory fd,
fork/exec/kill/wait inside the cell (pid 2, parent 1), pid 1 shielded from `SIGKILL` from inside, end of pid 1
ends the rest of the cell, the host sees real pids and can `setns` into the cell, `unshare(CLONE_NEWPID)`,
six cells at once (20 rounds each of files, links and forks) see only themselves.

System call filter: `user/filtertest.c` (`FILTERTEST: ALLES OK`, step of `ci.sh`, QEMU TCG 2026-12-05, 25 checks):
profile `app` refuses `mount`, `umount2`, `pivot_root`, `chroot`, `unshare`, `setns`, `ptrace`, the module and
`kexec` calls, `bpf`, `io_uring_setup`, `open_by_handle_at`, `settimeofday`, `swapon`, `iopl`, `keyctl`, `reboot`
(with its magic numbers), 400, 600, `1<<30` and −1 with `EPERM`; files, `mmap`, `socketpair`, the clock, `getpid`
and `prctl` still work; a forked child, a thread and the program after `execve` carry the same bitmap; a wider
bitmap (all bits, or one bit more) is `EPERM` and changes nothing, a narrower one holds, taking a bit back is
`EPERM`, the profile again keeps the narrower set; the unfiltered parent is untouched; `/proc/self/status` shows
`Seccomp: 0`/`2`. Fuzzing: 16 batches of 250 random numbers (0–1023, every 16th any 64-bit value) with random
arguments, as user 65534 without rights in a pid namespace of its own, each batch ended after 1 s; every number
outside the filter came back `EPERM` (counted in shared memory, also for batches a signal ended) and the kernel
went on. (Until 2026-12-06 `MAP_SHARED|MAP_ANONYMOUS` was private in this kernel, so that count never reached
the parent and this check could not fail; it counts since the fix, see `kernel-compositor-gaps.md`.)

Fuzzing of the whole entry (OFFEN-PLAN P4.7, 2026-12-06): `user/sysfuzz.c`, `tools/kern-test/sysfuzz.sh` (step
5q of `ci.sh`, `SYSFUZZ: ALLES OK`). Random numbers – assigned (0–459), unassigned up to 1023, negative, any
64-bit value – with random and edge-case arguments: 0, −1, small numbers, a pointer into 64 KiB of memory with
random content (which itself holds pointers into it, so iovecs and message headers point somewhere), the same
unaligned or at its end, a read-only page, an unmapped page, the last page of the user half and across its end,
addresses of the kernel's identity map and of the upper half, huge lengths. Each batch is a child of a cell
(pid 1 of its own pid namespace, root, so a batch cannot end it) that becomes user 65534 without rights, with
stdin/stdout/stderr on `/dev/null`; `clone`/`fork`/`vfork`/`clone3` run through a trampoline whose child ends
without touching the stack, so their random flags and pointers are fuzzed too. A batch that makes no progress is
interrupted with `SIGUSR1`, killed after 600 ms, and must be gone 3 s after `SIGKILL`. The seed is printed;
`sysfuzz <seed> <batches> <calls> frei laut` repeats a run and writes each call before it is made. The test
runs a fixed seed (4711), a new seed per run, and the new seed under the filter profile `app`, 500 batches of
500 calls each (about 210 000 calls per run, QEMU TCG, about 1.5 min in all); afterwards the parent checks a
file, `mmap` and `fork`. Runs on 2026-12-06: seeds 1, 2, 7, 8, 11, 12, 13, 4711 and two time seeds, 1.25
million calls in one boot among them – no kernel stop, no hang, no batch that could not be ended, **but only
under TCG**, which lets a return to an address that is not canonical fault in user mode. On the CI runner (KVM,
run 47696793166) batch 2 of seed 4242 (`Saat 4242012728`, call 218: `rt_sigreturn` with a stack word
`0x5e6ceca27285084c` as instruction pointer) stopped a core: `#GP` at the `iretq` of `ultar_trap_restore`
(`trap.rs`, the address `0x…6c2` of the stop line), the batch on that core could no longer be ended. Under TCG
the same kernel returned to such an address about 25 times per `sysfuzz.sh` run (a signal handler, a
ucontext's `rip`, both from random memory). Fixed 2026-12-06: `signal::deliver` ends the group with `SIGSEGV`
for a handler outside the user half, `signal::sigreturn` does the same for such an `rip` (Linux: the faulting
`iret` becomes `SIGSEGV`), `load_elf` refuses an entry point there (`ENOEXEC`; Linux kills after the point of
no return), and `clone(CLONE_SETTLS)` with a thread pointer outside the user half is `EPERM` as in Linux and
`arch_prctl` (the scheduler's `wrmsr FS_BASE` would raise `#GP` on a real processor). Since then `sysfuzz`
first tries these edge cases once as user 65534 (`ok     Grenzfälle: …`), and `sysfuzz.sh`/`zuteilfehler.sh`
fail on any user fault whose instruction pointer lies outside the user half (what TCG shows of such a return)
and on `AUSNAHME im Kern`/`KERNEL EXCEPTION` (an exception stops only its core; before, the run just stopped
reporting). After the fix (QEMU TCG, 2026-12-06): `sysfuzz.sh` with seeds 4242 and 1796592021 (twice), each
`SYSFUZZ: ALLES OK`, 0 such faults; before it, the same image with the old kernel failed both checks. A run
under KVM is not recorded here (no `/dev/kvm` on the test machine): the next CI run is that evidence. Root, `ptrace`
and the other rights are not fuzzed (a root batch could end the machine or change the test image). With the filter on: `init-e2e.sh` (`logd`, `bus`, `settingsd` show 314 allowed calls in
`/proc/ultar/rechte`, `devd` none; all end with code 0) and `launcher-e2e.sh` (the test app reports `syscalls=app`;
the attack app's `unshare` and `mount` are logged as refused). Unit tests: `cargo test -p ultar-sysfilter`
(inheritance, only narrower, unknown numbers refused, profile contents), `ultar-init` (service file key
`syscalls`), `ultar-launcher` (`--syscalls` on the cell command line).

`zelltest` (129 checks at the time of this stage, `ZELLTEST: ALLES OK`) and `tools/kern-test/zell-ext4.sh`
(`ZELLTEST-EXT4: ALLES OK`) are steps of `tools/kern-test/ci.sh`; `zelltest` is also part of the hardware self
test. The gate of the stage ran three times at `SMP=2` and once at `SMP=4` in QEMU (TCG). `qtest.py` decodes the
serial log incrementally since then (a UTF-8 character split across two reads had made a check fail).

### User namespaces (OFFEN-PLAN 3.18, built 2026-12-21, ranges and nesting 2026-12-24)

Names for ids, not a privilege path (`src/isolation/userns.rs`: maps and rules, pure and tested on the host in
`tools/fuzz/kern`, `userns_tests.rs`; `isolation/idmaps.rs`: the kernel's door; hooks in `cred.rs`, `perm.rs`,
`syscall.rs`, `uds.rs`, `scm.rs`, `procfs.rs`).

1. **One id space.** Credentials, owners of files and peers of sockets are always ids of the initial namespace. What a
   program names (`set*id`, `setgroups`, `chown`, `uid=`/`gid=` of a tmpfs, `SCM_CREDENTIALS`) is looked up in its
   namespace's map, what it is shown (`get*id`, `getgroups`, `stat`, `SO_PEERCRED`, `/proc/<pid>/status`,
   `/proc/net/tcp`) goes the other way. An id without a name is shown as 65534 and cannot be named (`EINVAL`). Root
   inside is therefore an ordinary user outside, at every place, without a rule of its own.
2. **Who may make one** (`unshare(CLONE_NEWUSER)`, `clone(CLONE_NEWUSER)`): with the right `set_id`, single-threaded,
   under an id that has a name in the namespace around, and at the first level only if the id window allows a root
   inside (no window, or one with `root_in_cell`); else `EPERM`/`EINVAL`. Under the argument rules of `app` both
   stay `EPERM`.
3. **Maps** (`/proc/<pid>/uid_map`, `gid_map`): written once, at most five lines `inside outside count`, by a process of
   the namespace or by the one that made it, from right outside. Every outside id must be one of the writer's own ids
   or lie as a whole in its id window. From then on the window of every process in the namespace is no wider than
   the map. Reading shows the outside ids as the reader's namespace names them; before the first write the identity map
   `0 0 4294967295`, and ids are shown as outside (Linux: `nobody`).
4. **Nested** up to 32 deep, once the outer namespace has both maps; the inner map names ids of the outer one, a range
   must lie in one of its lines.
5. `/proc/<pid>/setgroups`: `deny` is kept and makes `setgroups` `EPERM`, `allow` after `deny` is `EPERM`.
6. `setns` on `/proc/<pid>/ns/user`: only into a namespace below the caller's own, made by its own user, with `set_id`.
7. Inside, uid 0 holds no kernel right (rights stay per process and only shrink); no capability set is emulated.
   A program that expects `CAP_SYS_ADMIN` inside (mounting, `sethostname`) needs the right `mount` from its unit.

Checked: `userns_tests` (8 host tests) and `zelltest` (`zelltest-kennungen.c`: every case from inside and from outside,
with ranges, sockets, groups, a second and a third level, maps written from outside, `setns`). A container with a range of
ids runs only for a service whose unit gives it one (`id_window` with `id_window_cell_root`); no shipped unit holds a
range today (`ultar-foreign`: the single id 65534).

## Open

* OFFEN-PLAN 3.13 – `symlink()` outside a private tmpfs gives `EPERM` (decided); the link tests run under `eigentmp` on the device.
* OFFEN-PLAN 7.13 – system call filter: device run (remaining services, cells and argument checks built 2026-12-21, SEC-7).
* OFFEN-PLAN P4.7 – fuzzing of the system call entry: what is not covered yet (see there).
