# Ultar kernel – isolation stage 1: integration notes

Mount namespaces + pid namespaces + foundation of per-process rights (PLAN.md §3.7, phase P2c without the
group tree), with escape tests. Design and escape argument: the section "Design (stage 1)" below. Patch against the repo:
`CHANGES.patch` (`patch -p1` in the repo root; checked: applies cleanly to the originals and reproduces `work/`).

## What changed

| File | Change |
|---|---|
| `kernel/ultar-kern/src/isolation/` (new, 8 files, 1283 lines, English, no `unsafe`, no `unwrap`) | `rights.rs` bit set · `pid.rs` pid namespaces · `signals.rs` who may signal whom · `mount.rs` mount table · `tmpfs.rs` private RAM trees + symbolic links · `path.rs` path walk inside a view · `calls.rs` the new system calls · `mod.rs` `Isolation`, `ViewTag`, `NsRef` |
| `src/proc.rs` | `Group.iso`, `Group.exe_host`, `Proc.link`; `FdKind::Dir` remembers view path + view tag; `FdKind::Ns`; `load_elf` gets a reader for the dynamic loader; end of a namespace's pid 1 kills the namespace; `infos()` = reader's pid view |
| `src/syscall.rs` | `resolve` → `locate` (every path call), pid translation, right checks, new dispatch entries, `sys_kill`/`sys_tgkill` via `isolation::signals`, `execve` through the view |
| `src/fs.rs`, `src/ext4.rs` | private prefix routed to `isolation::tmpfs`; `disk_link` / `Ext4::link_at` (read a link without following) |
| `src/procfs.rs` | reader's pid namespace, `/proc/<pid>/ns/{mnt,pid}`, `/proc/mounts` of the reader's namespace, `/proc/ultar` only for the initial pid namespace |
| `src/signal.rs` | unused `send` removed (its two callers now go through the permission check) |
| `src/selftest.rs`, `user/Makefile`, `scripts/build-kern.sh` | `zelltest` built, copied to the image, part of the hardware self test |
| `user/zelltest.c`, `zelltest-zelle.c`, `zelltest.h` (new) | the escape tests (129 checks) |
| `tools/kern-test/ci.sh` | adds `/bin/zelltest` + `ZELLTEST: ALLES OK`, the ext4 link test, `BUSCK=` for a prebuilt bus selfcheck |
| `tools/kern-test/zell-ext4.sh` (new) | boots with an ext4 disk and runs `zelltest --ext4` |
| `tools/kern-test/qtest.py` | **harness fix, see "Gate"**: incremental UTF-8 decoding of the serial log |

## System calls added / changed

Added: `unshare` (272), `setns` (308), `pivot_root` (155), `chroot` (161), `symlink` (88), `symlinkat` (266)
– the last two only on tmpfs mounts, elsewhere `EPERM` as before.

Changed:
* `clone` (56): `CLONE_NEWNS`, `CLONE_NEWPID`; other `CLONE_NEW*` now `EINVAL` (were silently ignored).
* `mount` (165), `umount2` (166): real inside a non-initial mount namespace (tmpfs, bind, proc, devtmpfs,
  read-only, remount, `MNT_DETACH`); **in the initial namespace still "return 0, no effect"** as before, plus
  the `MOUNT` right check.
* `prctl` (157): `PR_CAPBSET_READ`/`PR_CAPBSET_DROP` for the modelled capabilities, `PR_ULTAR_RIGHTS_GET`
  (0x554c5200), `PR_ULTAR_RIGHTS_DROP` (0x554c5201); everything else returns 0 as before.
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

## Gate (run on the final tree)

Build: `IMG=1 bash scripts/build-kern.sh` → 41 compiler warnings, the same 41 as the untouched tree (compared
line by line; one existing "never used" warning got shorter because `Shared::same` is used now).

`tools/kern-test/ci.sh` three times with `SMP=2`, once more with `SMP=4` (logs in `logs/`):

```
== gate run 1 (SMP=2)
ok    alle Geräte haben einen Treiber
ok    Ergebnis: ALLES OK
ok    BUS SELFCHECK OK
ok    ZELLTEST: ALLES OK
[kern] bereit nach 145 ms
ok    ZELLTEST-EXT4: ALLES OK
== gate run 2 (SMP=2)
ok    alle Geräte haben einen Treiber
ok    Ergebnis: ALLES OK
ok    BUS SELFCHECK OK
ok    ZELLTEST: ALLES OK
[kern] bereit nach 148 ms
ok    ZELLTEST-EXT4: ALLES OK
== gate run 3 (SMP=2)
ok    alle Geräte haben einen Treiber
ok    Ergebnis: ALLES OK
ok    BUS SELFCHECK OK
ok    ZELLTEST: ALLES OK
[kern] bereit nach 146 ms
ok    ZELLTEST-EXT4: ALLES OK
== extra run (SMP=4)
ok    alle Geräte haben einen Treiber
ok    Ergebnis: ALLES OK
ok    BUS SELFCHECK OK
ok    ZELLTEST: ALLES OK
[kern] bereit nach 161 ms
ok    ZELLTEST-EXT4: ALLES OK
```
Each run: 129 `ok` lines, 0 `FEHLER`, no panic. Additionally the whole `zelltest` and `kerntest` with an ext4
disk as `/` and the FAT disk as `/boot/efi` (`logs/run-ext4root.log`): `ZELLTEST: ALLES OK`, `Ergebnis: ALLES OK`.

**One failed run before these, and what it was:** in my first series of three, run 1 reported
`FAIL alle Geräte haben einen Treiber` although the kernel had printed that line. Cause: `qtest.py` decoded each
chunk read from QEMU's serial port separately, so a UTF-8 character split across two reads became `��` in the
log and `grep` no longer matched "Geräte" (in that run the whole boot text arrived byte-wise). This is in the
untouched harness too. I changed `qtest.py` to decode incrementally; the expected texts in `ci.sh` are
unchanged, no check was weakened. After that fix and two small kernel changes from my own review (`rename` onto a symbolic link replaces the
link instead of writing through it, with a new check; `/proc` name lookups skip the process scan for non-pid
names) the series above
was run from scratch.

Tail of gate run 3 (`logs/gate-3.log`):
```
ok     Wirt: sieht danach den Baum der Zelle
ok     Wirt: setns mit falscher Art -> Invalid argument
ok     Wirt: private Bäume der Zelle erscheinen nicht in /
ok     Rechte: Zelle hält anfangs alle
ok     Rechte: Linux-Weg PR_CAPBSET_DROP(CAP_SYS_ADMIN)
ok     Rechte: alle abgeben
ok     Rechte: mount ohne Recht -> Operation not permitted
ok     Rechte: umount2 ohne Recht -> Operation not permitted
ok     Rechte: unshare(CLONE_NEWNS) ohne Recht -> Operation not permitted
ok     Rechte: clone(CLONE_NEWPID) ohne Recht -> Operation not permitted
ok     Rechte: chroot ohne Recht -> Operation not permitted
ok     Rechte: pivot_root ohne Recht -> Operation not permitted
ok     Rechte: setns in den geerbten Wirts-Namensraum -> Operation not permitted
ok     Rechte: reboot ohne Recht -> Operation not permitted
ok     Rechte: Uhr stellen ohne Recht -> Operation not permitted
ok     Rechte: Treiber laden ohne Recht -> Operation not permitted
ok     Rechte: Rohgerät /dev/fb0 ohne Recht -> Permission denied
ok     Zelle: /dev/null bleibt nutzbar
ok     Rechte: nichts zurückgewonnen (prctl-Versuche)
ok     Rechte: mount weiterhin verweigert -> Operation not permitted
ok     Rechte: Kind erbt die leere Menge
ok     Rechte: Kind darf nicht einhängen -> Operation not permitted
ok     Zelle: pid 1 hält seine Rechte (Abgabe wirkt nur im Kind)
ok     Wirt: Zelle beendet, alle Prüfungen in der Zelle bestanden
ok     Wirt: Ende von pid 1 beendet die übrigen Prozesse der Zelle
ok     Wirt: sechs Zellen gleichzeitig, jede sieht nur sich
ok     Wirt: /bin/kerntest und /liesmich.txt unverändert
ok     Wirt: eigene Datei in /tmp unverändert
ok     Wirt: Dateien der Zelle sind im Wirt nicht entstanden
ok     Wirt: Zuschauer-Prozess lebt (kill aus der Zelle traf ihn nicht)
ok     Wirt: Zuschauer beenden
ok     Wirt: Rechte und Namensraum des Wirts unverändert
ZELLTEST: ALLES OK
ultar-kern:/> 
```
Tail of gate run 1:
```
ok     Rechte: Kind erbt die leere Menge
ok     Rechte: Kind darf nicht einhängen -> Operation not permitted
ok     Zelle: pid 1 hält seine Rechte (Abgabe wirkt nur im Kind)
ok     Wirt: Zelle beendet, alle Prüfungen in der Zelle bestanden
ok     Wirt: Ende von pid 1 beendet die übrigen Prozesse der Zelle
ok     Wirt: sechs Zellen gleichzeitig, jede sieht nur sich
ok     Wirt: /bin/kerntest und /liesmich.txt unverändert
ok     Wirt: eigene Datei in /tmp unverändert
ok     Wirt: Dateien der Zelle sind im Wirt nicht entstanden
ok     Wirt: Zuschauer-Prozess lebt (kill aus der Zelle traf ihn nicht)
ok     Wirt: Zuschauer beenden
ok     Wirt: Rechte und Namensraum des Wirts unverändert
ZELLTEST: ALLES OK
ultar-kern:/> 
```
Tail of gate run 2:
```
ok     Rechte: Kind erbt die leere Menge
ok     Rechte: Kind darf nicht einhängen -> Operation not permitted
ok     Zelle: pid 1 hält seine Rechte (Abgabe wirkt nur im Kind)
ok     Wirt: Zelle beendet, alle Prüfungen in der Zelle bestanden
ok     Wirt: Ende von pid 1 beendet die übrigen Prozesse der Zelle
ok     Wirt: sechs Zellen gleichzeitig, jede sieht nur sich
ok     Wirt: /bin/kerntest und /liesmich.txt unverändert
ok     Wirt: eigene Datei in /tmp unverändert
ok     Wirt: Dateien der Zelle sind im Wirt nicht entstanden
ok     Wirt: Zuschauer-Prozess lebt (kill aus der Zelle traf ihn nicht)
ok     Wirt: Zuschauer beenden
ok     Wirt: Rechte und Namensraum des Wirts unverändert
ZELLTEST: ALLES OK
ultar-kern:/> 
```
ext4 link test (`VERBOSE=1 tools/kern-test/zell-ext4.sh`):
```
ZELLTEST: ext4-Verknüpfungen
ok     ext4: Wirt liest /etc/geheim über die Verknüpfung (Verhalten wie bisher)
ok     ext4: chroot /zelle
ok     ext4: Verknüpfung innerhalb der Wurzel wird gefolgt
ok     Ausbruch ext4: absolute Verknüpfung nach /etc/geheim -> No such file or directory
ok     Ausbruch ext4: relative Verknüpfung mit .. -> No such file or directory
ok     Ausbruch ext4: Verzeichnis-Verknüpfung nach /etc -> No such file or directory
ok     Ausbruch ext4: stat durch die Verknüpfung -> No such file or directory
ok     ext4: lstat und readlink zeigen die Verknüpfung selbst
ZELLTEST-EXT4: ALLES OK
```

## What the escape tests cover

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

## How to wire it

* Apply `CHANGES.patch`. `work/` needs `assets/fonts` to build (the kernel includes the fonts from
  `../../../assets`); I used a symlink to the repo's `assets` while building and removed it from the delivery.
* `ci.sh` in the repo builds the bus selfcheck from the workspace as before; `BUSCK=` is only for running
  outside the workspace (I built it read-only from the repo into my own target directory).
* Launcher recipe for a cell: the section "Design (stage 1)" below §5.

## Not done / not tested (honest list)

* Out of scope by design (stage 2+): uts/ipc/user/dev namespaces, system-call filter, uid/gid, profiles.
  (Network namespaces and the "internet only" barrier came later – `zell-netz.md`.)
  (The group tree with memory and process limits came with stage 2 – `kernel-memory-groups.md`; a cell can
  no longer exhaust RAM. CPU limits are still missing.)
  A cell can still reach host services on 127.0.0.1 unless it is in a network namespace of its own
  (`zell-netz.md`).
* `mount`/`umount2` in the **initial** namespace are still the old no-op that returns 0 (kept on purpose so
  existing init programs and the kernel's own host-path users do not change; see design §2.2).
* No re-parenting of orphans to a namespace's pid 1 (the kernel has no re-parenting; orphans are reaped by
  the kernel as before).
* Bind mounts: not recursive; single files onto files since `docs/integration/zell-chown.md`; `MS_MOVE`, shared propagation → `EINVAL`; no device/disk
  file systems inside a namespace (`ENODEV`). A process that keeps `MOUNT` can remount a read-only bind
  read-write – a cell must drop `MOUNT` (the tests do).
* Symbolic links can only be created on tmpfs; hard links still `EPERM`.
* `/proc` is bound to the reader's pid namespace, not to the mounter's (design §2.3).
* `LOAD_DRIVER` and `SET_TIME` guard calls that do not exist yet (gate only, tested for `EPERM` vs `ENOSYS`).
* Not tested: nested pid namespaces deeper than one level and the 8-level limit; the 256-mount limit;
  `setns(CLONE_NEWPID)`; `kill` of a cell's pid 1 from the host while cell threads run on another core
  (the code path is the same as the tested normal exit, but there is no dedicated test); ext4 as a *writable*
  root (`ultar-compat`) with cells – tested was ext4 read-only root + FAT; real hardware (QEMU TCG only, no KVM here).
* Cost: in a confined view every path component is checked for a link (on ext4: one directory lookup per
  component, no cache yet). Unconfined processes are not affected. Pid lookup in a namespace is linear in the
  number of threads of that namespace.
* Existing code keeps its German identifiers; `sys_fork`/`sys_open` (already over the 60-line rule) grew.
* `RULES.md` items that do not fit a `no_std` kernel binary and were not done: `cargo test`/clippy gate, unit
  tests in the crate (the kernel has no host test harness; the checks are the ring-3 programs in QEMU),
  i18n keys (test output is German like the other test programs).

---

# Design (stage 1) – merged from the former design document (kernel-isolation-design) on 2026-12-05

## Ultar kernel – process isolation, stage 1 (PLAN.md §3.7)

Scope of this stage: **mount namespaces + pid namespaces + the foundation of per-process rights**, with escape
tests (`user/zelltest.c`). Everything else of §3.7 (net/uts/ipc/user/dev namespaces, the group tree, profiles)
is out of scope and listed at the end.

### 1. What exists today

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

### 2. Model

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

#### 2.1 Data structures (new module `src/isolation/`)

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

#### 2.2 Mount namespace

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
* Symbolic links: `symlink(2)`/`symlinkat(2)` work on tmpfs mounts (elsewhere `EPERM` as before, nothing
  changes in the legacy tree). `readlink`, `lstat`, `O_NOFOLLOW`, `unlink`, `rename` handle them. For a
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

#### 2.3 PID namespace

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

#### 2.4 Rights

Bit set per thread group, all bits set for programs started by the kernel (so nothing changes for existing
programs), inherited by `fork`/`clone`/`execve`, can only be dropped, never regained (there is no call that
sets a bit).

| Right | Linux capability it answers to | Checked at |
|---|---|---|
| `MOUNT` | `CAP_SYS_ADMIN` (21) | `mount`, `umount2`, `pivot_root`, `chroot`, `unshare`/`clone` with `CLONE_NEW*`, `setns` → `EPERM` |
| `NET_ADMIN` | `CAP_NET_ADMIN` (12) | opening `/proc/ultar/firewall`, `/proc/ultar/verbund` for writing → `EACCES` (and nothing can be renamed into `/proc` or `/dev`: `EPERM`) |
| `LOAD_DRIVER` | `CAP_SYS_MODULE` (16) | `init_module`, `finit_module`, `delete_module` → `EPERM` (with the right: `ENOSYS` as today) |
| `KILL_ANY` | `CAP_KILL` (5) | `kill`/`tkill`/`tgkill`: without it only the own group and descendants → `EPERM` |
| `SET_TIME` | `CAP_SYS_TIME` (25) | `settimeofday`, `clock_settime`, `adjtimex` → `EPERM` (with the right: `ENOSYS` as today) |
| `RAW_DEVICE` | `CAP_SYS_RAWIO` (17) | opening `/dev/fb0`, `/dev/input/*` → `EACCES` |
| `REBOOT` | `CAP_SYS_BOOT` (22) | `reboot` → `EPERM` |

Interface: `prctl(PR_CAPBSET_READ=23, cap)` → 1/0 and `prctl(PR_CAPBSET_DROP=24, cap)` with the Linux
capability numbers above (existing container tools already issue these), plus Ultar-native
`prctl(PR_ULTAR_RIGHTS_GET=0x554c5200)` → bit mask and `prctl(PR_ULTAR_RIGHTS_DROP=0x554c5201, mask)`.
Profiles (§3.7) will later be applied by the kernel at process start through the same drop path.

### 3. Linux-compatible calls added or changed

`clone` (56: `CLONE_NEWNS`, `CLONE_NEWPID`; other `CLONE_NEW*` → `EINVAL` instead of being ignored),
`unshare` (272), `setns` (308), `mount` (165), `umount2` (166), `pivot_root` (155), `chroot` (161),
`symlink` (88), `symlinkat` (266), `prctl` (157), `readlink`/`readlinkat`, `lstat`/`newfstatat(AT_SYMLINK_NOFOLLOW)`,
`open`/`openat` (`O_NOFOLLOW`, fd rule, device right), all path calls (view translation), all pid calls (2.3),
`reboot`, `init_module`/`delete_module`/`finit_module`, `settimeofday`/`clock_settime`/`adjtimex` (right checks).

### 4. Deliberately out of scope for stage 1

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

### 5. How a launcher builds a cell (what `zelltest` does)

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
