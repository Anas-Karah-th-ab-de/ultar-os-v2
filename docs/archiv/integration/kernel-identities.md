# Ultar kernel – identities, file modes, Unix socket nodes, fsync

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (`SO_PASSCRED`, branch `offen/prod-kernfs`, QEMU) · 2026-12-23 (set-group-id folders, branch `offen/prod-apps`, QEMU) · 2026-12-21 (`/proc` owners and `st_dev`: branch `offen/fn3-kern`, built and host-tested) / 2026-12-14 · checked against `main` 4eee87dd, id window against branch `claude/project-thread-5tco68` (SA-2), own mounts and bounded `file_admin` against branch `fix/sa6-offene-befunde` on `main` 6ff9dd4a (SA-6) · Evidence: QEMU (`rechtetest`, `rechte-ext4.sh` in `ci.sh`; id window 13.12.2026 QEMU/TCG, `launcher-e2e.sh` with the shipped launcher definition); device: services under their own users (e.g. `ultar-devd-seat` uid 848, 2026-12-05), id window not on a device

## Purpose

The identity side of the kernel: user and group ids per process, mode and owner of every file system entry with
the permission checks, socket nodes of Unix sockets with permission on `connect` and the peer's identity, and
`fsync`/`fdatasync`. Without them neither identity mechanism of the bus works (review finding R3-K1: no
permission on `connect`, `chmod`/`chown` without effect, `bind` created no file, every regular file `0o100755`).

## Structure

### Files

| File | Change |
|---|---|
| `src/cred.rs` | `Cred`: real/effective/saved uid and gid, up to 48 supplementary groups (`MAX_GROUPS` in `cred.rs`); the id system calls |
| `src/perm.rs` | mode/owner of every entry, the permission checks, `chmod`/`chown`/`access` families, `/tmp` and `/run` at boot |
| `src/uds.rs` | socket node on `bind`, permission on `connect`, peer identity, `getsockopt` for Unix sockets (`SO_PEERCRED`) |
| `src/isolation/rights.rs` | rights `SET_ID` (bit 8) and `FILE_ADMIN` (bit 9); `Rights::ALL` was `0x3ff` with them and has grown since |
| `src/isolation/{mod,path,tmpfs,calls}.rs` | `Isolation.cred`; `View::host_of`; tmpfs `mode=`/`uid=`/`gid=`; attributes dropped with their entries; `symlink` checks the directory |
| `src/ext4.rs`, `src/fs.rs` | inode uid/gid read; `Ext4::set_attr` writes mode/uid/gid into the inode; `fs::disk_attr`/`set_disk_attr` |
| `src/syscall.rs` | dispatch of the new calls; search permission in `locate`; checks in `open`, `mkdir`, `unlink`, `rename`, `chdir`, `execve`; `stat`/`fstat` report mode, uid, gid; `fsync`/`fdatasync`; Unix `bind`/`connect`/`socketpair`/`getsockopt` |
| `src/pipe.rs`, `src/proc.rs` | identity of the writing end of a Unix connection; a closed listener leaves the listener list |
| `src/oom.rs` | race fix (see "Also fixed") |
| `src/main.rs`, `src/selftest.rs` | modules; `perm::standard_dirs()` after mounting; `rechtetest` in the hardware self test |
| `user/rechtetest.c`, `user/Makefile`, `scripts/build-kern.sh` | the self test (102 checks, marker `RECHTETEST: ALLES OK`), `--ext4 <dir>` mode |
| `user/zelltest.h`, `user/grenztest.h`, `tools/kern-test/attacks/ausbruch.c` | `R_ALL` follows the full set of rights |
| `tools/kern-test/rechte-ext4.sh` | ext4 disk (GPT name `ultar-data` → `/data`): write, fsync, chmod, chown, hard stop, then `debugfs`/`e2fsck` on the host |
| `tools/kern-test/ci.sh`, `tools/kern-test/target-stage1.sh` | run `rechtetest` / `rechte-ext4.sh`; verdict `RECHTETEST: ALLES OK` |

## Behaviour and limits

### User and group ids

* Every thread group has `Cred` (in `Isolation`, so `fork`/`clone` copy it and `execve` keeps it). Programs the
  kernel starts are root: all ids 0, no groups – unchanged default.
* Set-user/group-id bits of files are **not** honoured on `execve` (stored and reported, nothing more).
* Calls (Linux numbers and semantics):
  `getuid` 102, `getgid` 104, `geteuid` 107, `getegid` 108, `getresuid` 118, `getresgid` 120, `getgroups` 115;
  `setuid` 105, `setgid` 106, `setreuid` 113, `setregid` 114, `setresuid` 117, `setresgid` 119, `setgroups` 116.
  Before this patch they all answered 0 and changed nothing.
* Rights check: with the right **`SET_ID`** (Linux `CAP_SETUID`/`CAP_SETGID`, capabilities 6/7 in
  `PR_CAPBSET_READ/DROP`) any id may be set (`setuid` with it sets all three, as root on Linux). Without it a
  process may only move between its current real/effective/saved ids (`EPERM` otherwise), exactly as an
  unprivileged Linux process. `setgroups` needs `SET_ID`; more than 48 groups: `EINVAL`.
* Ids and rights are independent: changing the uid does **not** drop rights (Linux would clear the capabilities
  on a change away from uid 0). A service that wants to be held by file modes must drop `FILE_ADMIN`; to change
  its ids it must do so **before** dropping `SET_ID`. `ultar-service` drops by default-deny mask (`!keep`), so
  both new rights are gone after its drop; `RightSet::ALL_BITS` there is still `0x7f` (only used in its own test).
* **Id window** (`cred.rs` `IdWindow`, SECURITY-AUDIT V-06, 13.12.2026): `prctl(PR_ULTAR_ID_WINDOW = 0x554c_5208,
  lo | hi << 32)` narrows what the rights reach over other users: `SET_ID` (every `set*id`, `setgroups`, the
  credentials claimed with `SCM_CREDENTIALS`), `KILL_ANY` (signals) and the owner changes of `FILE_ADMIN`
  (`chown`) then reach only ids in `lo..=hi` and the ids the process held when the window was first set (it may go
  back to them; `KILL_ANY` only the window). A target outside is judged as by an unprivileged process (`EPERM`).
  Inherited by children, kept across `execve`, only ever narrowed (a second call intersects).
  `PR_ULTAR_ID_WINDOW_GET` (0x554c_5209) answers `lo | hi << 32` or `ENODATA`. ultar-init sets it from the
  service key `id_window = "lo-hi"` (launcher: `20000-50015`, the apps' and jobs' ids): a taken-over launcher can
  no longer become root, signal a service or hand a file to root. `FILE_ADMIN`'s reading and writing of every
  file is not narrowed by it.
* `setfsuid` 122 / `setfsgid` 123: return the effective id and change nothing (the file-system ids are the
  effective ids).
* `SO_PEERCRED` pid is translated into the reader's pid namespace (0 if the peer is not visible there).

* **Root of a cell and the cell's own mounts** (SA-3b N-10, 14.12.2026): id 0 reached through `root_in_cell` is root
  only on the cell's **own** mounts. A mount is the cell's own (`isolation/mount.rs` `Mount::owned`) when it is a tmpfs
  made in the namespace, a bind of an entry that belongs to the process that binds it (or lies in a directory of its
  own), or a bind out of such a mount; a copy of the host tree (`CLONE_NEWNS` alone) or a bound tree of another user is
  not. Everywhere else the process counts as 65534 (`cred::outward`): permission checks, owner of what it creates,
  `chmod`/`chown`, the peer credentials of a socket, claimed socket credentials, `prlimit`, the process limit. While it
  holds id 0 this way the mark cannot be dropped with `PR_ULTAR_ID_WINDOW`. The right `cell_chown` follows the same
  rule (`docs/integration/zell-chown.md`).
* **What else such a window bounds** (since 2026-12-24, V-06): with `IdWindow::files` the right `manage_groups` reaches only
  the memory groups below `apps` and `cells` (not these two themselves, no service's group), limits, priority and group of
  processes only of the window's users, and not `/proc/sys/fs/pipe-max-size` (`cred::reaches`, `cred::bounded`,
  `groups/files.rs`, `prio.rs`, `rlimit.rs`); the right `mount` changes nothing in the initial mount namespace (`EPERM`; it
  could show the kernel's `/proc` on a directory for everyone and eject a drive), only in one of the process's own. That is
  the launcher; test: `rechtetest`, „Starterfenster“.
* **A window that bounds `file_admin`** (`IdWindow::files`, SECURITY-AUDIT V-15, 14.12.2026): set by the kernel for the
  developer access and by `prctl(PR_ULTAR_ID_WINDOW_FILES = 0x554c_520e)` (needs a window, `ENODATA` without; never
  taken back). `file_admin` then passes only for entries owned by a user of the window, for device nodes, below
  `/run/ultar`, on mounts the process made itself (`Mount::owned` – the tmpfs a launcher builds a cell's view in), and read-only for the developer access's files of the image and what its remote control reads
  (`perm.rs` `admin_reaches`); directories on the way are searched the same way, a new entry is judged by its directory.
### File modes and owners

**Where they live**

| File system | Mode/owner storage | Survives restart |
|---|---|---|
| writable ext4 (`ultar-compat`, `ultar-data`) | the inode (`Ext4::set_attr`, synchronous block write) | yes |
| read-only ext4 | the inode (read only; `chmod`/`chown` → `EROFS`) | – |
| tmpfs (private trees) and RAM layer (incl. the overlay over the read-only FAT) | kernel table `perm::ATTRS` (host path → mode/uid/gid), dropped with the entry or the tree | no (like the data) |
| `/proc`, `/sys`, the directories of `/dev` (kernel trees) | none: their gates are rights; `chmod`/`chown` → `EPERM`. Shown owner: root, except `/proc/<pid>` and everything below it – the effective uid/gid of that process (`procfs::owner`, since 2026-12-21, OFFEN-PLAN 3.27; `ps` takes its user column from there) | – |
| device nodes below `/dev` (`fb0`, `input/event*`, `null`, …) | kernel table `perm::ATTRS`; defaults root `0600` (`fb0`, input nodes) / `0666` (others); `chmod`/`chown` only with `FILE_ADMIN` (`kernel-compositor-gaps.md`, Device nodes) | no (`ultar-devd-seat` sets them at every start) |
| FAT files without an entry in the table | reported as before: root, `0755` | – |

* New entries: type | (`mode & ~umask`), owner = effective uid/gid of the creator (links `0777`). Below a
  folder with the set-group-id bit the entry gets that folder's group, and a new folder carries the bit on (as on
  Linux, since 2026-12-23: the person's file areas); a cell inherits the bit although it can set none itself. Entries made
  by `bind` are sockets (`S_IFSOCK`).
* `/tmp` (`1777`) and `/run` (`0755`) are created in memory at boot if the disk has none. Their entries always live in
  memory, so their mode is the kernel's even where the disk has the directory (since 10.12.2026: a `mkdir`-made `0755`
  `/tmp` on the disk had closed `/tmp` to every user but root – scp of an SSH session as 851 was refused).
* tmpfs mount: root of the tree `mode=` (octal), `uid=`, `gid=`; default root `0755` (Linux: `1777`, stricter
  on purpose: whoever mounts a tmpfs for others says so).
* `stat`/`lstat`/`fstat`/`newfstatat`: mode, uid, gid as stored (before: every regular file
  `0o100755`, owner 0).

**Enforcement** (owner/group/other bits, effective ids, supplementary groups)

| Call | Check |
|---|---|
| every path call (`locate`) | search (`x`) on every directory along the path in the caller's view |
| `open`/`openat`/`creat` | `r`/`w` by access mode, `w` for `O_TRUNC`; new entry: `w`+`x` on the directory; a socket node: `ENXIO` |
| `mkdir`, `symlink`, `bind` | `w`+`x` on the directory |
| `unlink`, `rmdir`, `rename` | `w`+`x` on the directory; sticky directory: only the owner of the entry or of the directory (`EPERM`) |
| `chdir` | `x` on the directory |
| `execve` (program and `#!` interpreter) | `x`; with `FILE_ADMIN` still at least one `x` bit |
| `chmod` 90, `fchmod` 91, `fchmodat` 268, `fchmodat2` 452 | owner or `FILE_ADMIN` (else `EPERM`); read-only mount `EROFS` (were no-ops returning 0) |
| `chown` 92, `fchown` 93, `lchown` 94, `fchownat` 260 | `FILE_ADMIN`; without it the owner may only change the group to one of its own; without it set-id bits are cleared (were no-ops) |
| `access` 21, `faccessat` 269, `faccessat2` 439 | real ids unless `AT_EACCESS`; `w` on a read-only mount: `EROFS` |

* Bypass ("root") is the right **`FILE_ADMIN`** (Linux `CAP_CHOWN`, `CAP_DAC_OVERRIDE`,
  `CAP_DAC_READ_SEARCH`, `CAP_FOWNER`: capabilities 0–3), not uid 0 as such – uid 0 without `FILE_ADMIN` is
  checked like any owner. Programs the kernel starts have every right, so behaviour without a launcher is as before –
  except PID 1 (`ultar-init`), which since 2026-12-10 starts with `Rights::INIT` (every right but `load_driver`), and
  the developer access (`Rights::DEVELOPER`, sessions as uid 851 without rights; `integration/ssh.md`).
* Cells and memory groups: unchanged. Checks come after the view walk (a cell still sees only its view);
  `/proc`, `/sys` and the directories of `/dev` keep their right-based gates (device nodes have modes, see the
  table); the attribute table belongs to the kernel (shared, not
  charged to a group), entries are removed with files and whole tmpfs trees.

### AF_UNIX

* `bind` to a path creates a socket node (empty RAM-layer entry with `S_IFSOCK`, owner = caller, mode
  `0777 & ~umask`) – also below a directory on disk (the node does not outlive a restart). Errors:
  `EADDRINUSE` if anything exists at the path, `ENOENT` without the directory, `EACCES` without `w`+`x` on it,
  `EROFS`, `EPERM` below `/proc`/`/dev` from a cell, `ENOSPC` if the tree is full.
* The node stays after `close` (Linux); `unlink` removes it; a new `bind` needs the path free.
* `connect`: `ENOENT` without node, `ECONNREFUSED` if the entry is not a socket or nobody listens on it
  (a listener that closed or was replaced), `EACCES` without `w` on the node (plus search on the path).
* Abstract names (`\0…`): no node, as before; `EADDRINUSE` if one is bound.
* Peer identity: `SO_PEERCRED` (`getsockopt(SOL_SOCKET, 17)`, `struct ucred` 12 bytes: pid, uid, gid; buffer
  smaller than 12: `EINVAL`) for connected stream sockets and `socketpair`; it is the identity at `connect`
  (client) / `bind`+`listen` (server) / `socketpair` time, as on Linux. Before it answered `ENOPROTOOPT`.
* `getsockopt` on Unix sockets also answers `SO_TYPE`, `SO_ERROR`, `SO_DOMAIN`, `SO_PASSCRED`,
  `SO_ACCEPTCONN`, `SO_SNDBUF`, `SO_RCVBUF`; other options `ENOPROTOOPT`.
* `SO_PASSCRED` (since 2026-12-23): every `recvmsg` of that socket gets `SCM_CREDENTIALS` – the process id (in the
  receiver's pid namespace, 0 if not visible there) and real ids the kernel noted at the write, or what the sender
  attached and may claim. Bytes of two processes never arrive together; no room for the message is `MSG_CTRUNC`; a
  listener's setting holds for the connections it takes. On netlink sockets the sender is process 0, user 0. Unlike
  Linux, bytes sent before the option was set name their sender too. Check: `fdtest` part 7 (same program on Linux).

### fsync / fdatasync (74, 75)

A file's data lives in the descriptor's buffer until it is stored (`close`, or now `fsync`).

| File system | What `fsync`/`fdatasync` does |
|---|---|
| writable ext4 | stores the buffer now; every disk write of this kernel is synchronous, so the blocks are on the device when the call returns |
| tmpfs, RAM layer (FAT overlay) | stores the buffer: visible to others; durable only as far as memory is |
| directory, read-only file | 0, nothing to do |
| pipe, socket, other descriptors | `EINVAL` (Linux) |

Before: 0 without doing anything (data reached the disk only at `close`).
**Not done:** no cache flush command is sent to the device. virtio-blk without `VIRTIO_BLK_F_FLUSH` negotiated
is write-through; NVMe (`FLUSH`) and AHCI (`FLUSH CACHE`) disks with a volatile write cache may still hold
the blocks after `fsync` returns. `sync` (162) returns 0 and does nothing beyond this.

**Device numbers (`st_dev`, OFFEN-PLAN 3.27, 2026-12-21).** `stat` named device 1 for every entry, so `df`,
`mountpoint`, `find -xdev` and the launcher's walks over an app's data (`size.rs`, `datadir.rs`, `free.rs`, which stay
on the device they start on) saw no mount. Now `fs::device_of` gives each place its own number
(`kernel/ultar-kern/src/devnum.rs`, pure, tested on the host through `tools/fuzz/kern`): the RAM layer keeps 1, `/proc`
2, `/sys` 3, `/dev` 4, a private tmpfs `2^32 + id`, a disk mount `2^33 + FNV-1a(place)` – the same number while the
place is mounted, whatever else is mounted or taken away. A mount place itself has the number of its mount; a path the
RAM layer covers has the RAM layer's (as `stat` looks there first). Pipes, sockets and other descriptors without a
path keep 1.

**Lock order of `/proc` owners.** `perm::of` takes `PROCS` for a path below `/proc/<pid>`; no caller holds it
(every one of them is a system call path that took it and let go – `perm::check` itself starts with `with`), and
`procfs::open` already takes it for the same path before.

### Related fixes

* `oom.rs`: two CPUs could both pass the "victim still dying" hold and kill two victims in a row (seen as a hang
  of `grenztest` with SMP=4 / 2 GiB after FIX1: the second kill hit the test parent). Now one CPU decides at a
  time (`DECIDING`) and the hold is set while the process lock is held.
* `fstat` looked up attributes after this patch while holding the process lock: moved out (a look into `/proc`
  takes it).

### Limits

* Device cache flush (above), set-id bits on `execve`, POSIX ACLs/xattrs, `O_TMPFILE`.
* Attributes of RAM/tmpfs entries are not charged to a memory group (kernel table, bounded by the entries).
* Services: the runtime half of review finding R3-K1 (warning `bus.identity.unenforced`, `--token-fd`) was not part of
  this change (state on current `main` not checked);
  with this kernel the token file of `read_secret_file` works when created with `0600` on tmpfs/ext4.

## Verification

* `user/rechtetest.c` (117 checks, among them 15 of the id window: set/read, never wider, `setuid(0)`,
  `setresgid(0)`, group 0, signal to root, `chown` to root refused; ids inside and the own id allowed;
  `RECHTETEST: ALLES OK`): ids (get/set families, rights check, inheritance by
  fork/exec, `setgroups`), modes and owners on tmpfs (create/umask, chmod/chown rules, open/exec/unlink/rename/
  sticky/search checks as another uid, rename keeps attributes), socket nodes (`EADDRINUSE`, unlink, `EACCES`
  on connect, `ECONNREFUSED` without listener, `ENXIO` on open, `SO_PEERCRED` values and errors), fsync per
  descriptor kind. Negative checks run as uid 1000/2000 without `FILE_ADMIN`.
* `tools/kern-test/rechte-ext4.sh`: ext4 on a second disk, `rechtetest --ext4 /data`, VM killed while the file
  is open, host checks size/content/mode `0640`/owner `1000:100`, directory `0750` `2000:200`, `e2fsck -fn` clean.
* Both are in `ci.sh`; `rechtetest` is in the hardware self test and the `target-stage1.sh` verdict.
* `rechtetest --ext4` checks since 2026-12-21: `/proc/<pid>` and `/proc/self/status` belong to the process's effective
  ids (1000:100), the parent's (root) to root; `st_dev` of the ext4, `/tmp`, `/proc` and `/dev/null` differ, a file
  on the ext4 has the number of its mount (QEMU not run yet). Host: `devnum` tests (4) in
  `cargo test --manifest-path tools/fuzz/Cargo.toml -p ultar-fuzz-kern`, Linux 21.12.2026.

## Open

* OFFEN-PLAN 3.27 – the QEMU run (`rechte-ext4.sh`, `apps-e2e.sh`) and `ps`/`df` on the device.
