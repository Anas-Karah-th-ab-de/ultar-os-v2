# Single files in a cell's view, `chown` inside a cell, links of an app

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (links of an app) / 2026-12-14 (the rest) · checked against `main` 4eee87dd, own mounts against branch `fix/sa6-offene-befunde` on `main` 6ff9dd4a · Evidence: QEMU (`zell-bind-e2e.sh`, `rechtetest` and `rechte-ext4.sh` in `ci.sh`)

## Purpose

The Linux package tools need two things from a cell (stage P0 of `docs/FREMD-APPS.md`): a view built from single
device nodes and sockets (`/dev/null`, `/dev/urandom`, a bus socket), and `chown` by the cell's root while it
installs packages (`dpkg` hands `/var/cache/apt/archives/partial` to `_apt`, files to `root:shadow` …). The kernel
offers both without giving the cell `FILE_ADMIN` and without a way out of the cell. Companion of
`docs/integration/zell-netz.md`.

## Behaviour and limits

### Bind mounts of single files

| Call | Behaviour |
|---|---|
| `mount(src, dst, NULL, MS_BIND …)` | `src` and `dst` may be files of any kind: regular file, device node, the node of a bound Unix socket. The kinds must match as on Linux: a file onto a file, a directory onto a directory, else `ENOTDIR`. A missing `src` is `ENOENT` |
| other file systems (`tmpfs`, `proc`, `devtmpfs`, `cgroup2`) | still need a directory as mount point (`ENOTDIR` for a file) |
| `MS_REMOUNT` | accepts a file mount point; `MS_RDONLY` and `MS_NOEXEC` are kept per mount like for directories |
| `umount2` | accepts a file mount point; afterwards the file underneath shows again |
| `unlink`, `rmdir`, `rename` (old or new name) of a mount point | `EBUSY`, as on Linux. Before, the call went through to what the mount shows – a cell could have removed or replaced the bound host entry (a directory bind had the same gap) |

`nosuid` and `nodev` need no flag of their own: the kernel never honours set-id bits at `execve`, and
device nodes exist only in the kernel's `/dev` – a bound node is opened at its host path with that
node's gate (mode, `RAW_DEVICE`, or the service right of `/dev/ultar/*`). A cell cannot make a device
node (there is no `mknod`).

**Launcher.** The probe's bind of `/dev/null` onto a file succeeds on the Ultar kernel
(`PROBE_FILE_BIND`), so cells get the device mode `binds` there as on Linux: a small tmpfs at `/dev`
with `null`, `zero`, `random`, `urandom` (`ultar_sys::cell::DEV_NODES`; nodes the kernel lacks, like
`full`, are skipped). A cell that keeps the kernel right `sound` (the system profile) also gets
`/dev/ultar/pcm` (`ultar_sys::cell::SOUND_NODE`). Before, a cell on the Ultar kernel saw the whole
`/dev` tree (gated by modes) – including the console and `tty`.

### The right `cell_chown` (bit 14)

A kernel right, far narrower than `file_admin`:

* it acts only in a **confined view** (a mount namespace of its own, or a root other than `/`);
* the entry must lie on one of the view's **writable mounts whose source is not the whole host tree**
  (a writable bind of the Linux area, a tmpfs of the cell). It is checked from the host side
  (`MountNs::owned_by_cell`): the entry must be visible at some path of the view where the visible
  mount (not one hidden below a later mount) is writable – so it holds for `fchown` through a
  descriptor that came from outside as well;
* never in the kernel's trees (`/proc`, `/dev`, `/sys`) and never on a read-only mount (`EROFS`);
* any owner and group may be set; the **set-id bits are always cleared**;
* without the right, outside a cell, or for entries elsewhere: `EPERM` as before;
* `PR_CAPBSET_DROP` of `CAP_CHOWN` drops it together with `file_admin`.

Names: `cell_chown` in `ultar-init` (`RIGHT_NAMES`, `ALL_RIGHTS`; `0x7fff` when the right was added – the set has grown since, a root session shows `UltarRights: 1ffff`), the launcher
(`KERNEL_RIGHT_NAMES`) and `ultar_service::Right::CellChown`. No profile and no shipped service keeps
it; the launcher drops every right a profile does not name (default deny). The install cell of foreign
Linux packages is meant to keep it – with its writable mounts being exactly the Linux area.

Why this is safe: a cell can already write its own writable mounts, so owning entries there gives
nothing it could not do with their contents. What `chown` is dangerous for on Linux is closed off:
taking over files of others outside the area (not reachable), handing out set-id programs (bits
cleared, never honoured), and the kernel's control files (excluded).

**The cell's own mounts (SA-3b N-10, 14.12.2026).** "Own" is a property of the mount, fixed when it is made
(`isolation/mount.rs` `Mount::owned`, `isolation/calls.rs` `mount_source`): a tmpfs made in the namespace; a bind of an
entry that belongs to the caller or lies in a directory that belongs to it; a bind out of a mount that is already the
cell's own. Before, every writable mount that did not show the whole host tree counted – a service holding `mount` and
`cell_chown` could bind another user's tree into a namespace of its own and take its files. A cell's root is never an
owner by being id 0 (`docs/integration/kernel-identities.md`).

### No set-id bits in a cell, and changes through a descriptor

Two rules for every confined caller without `file_admin` (they close gaps the install cell would have
opened, since it runs as uid 0):

* **set-id bits never appear**: `chmod`/`fchmod` and newly created entries (`open(O_CREAT)`, `mkdir`)
  lose `04000`/`02000` silently (Linux clears `S_ISGID` the same way); the sticky bit stays. `dpkg`
  goes on, its set-id programs come out without the bits – which the Ultar kernel ignores anyway; the
  rule keeps such files from leaving the cell for a system that would honour them;
* **`fchmod`/`fchown` need a writable mount of the view** (`EROFS` otherwise), as the path calls
  always did: before, a uid-0 cell could change the mode of a root-owned system file through a
  descriptor opened read-only from a read-only bind.

### Links of an app (`isolation/links.rs`)

Programs of other systems count on symbolic links in their home: Wine reaches drive `C:` and its own libraries through
them, a browser locks its profile with one. On a disk only the install cell could make them; an app got `EPERM`, and no
Windows program started in its cell on the Ultar kernel (`wineboot` ended with 1 and no prefix; the checks before
2026-12-25 kept Wine's prefix in a tmpfs, where links always worked).

**Decision of the session of 2026-12-25, the owner may change it:** an app makes links in its own data, and the reason
for the old rule – no service of the system may meet a link an app planted – is kept by who *follows* one:

| Question | Rule |
|---|---|
| Who makes a link on a disk | the install cell on its own writable mounts (`cell_chown`; root's), and an app (user id 20000 and up) in a cell, below a mount whose top folder belongs to it: its own data. Not in a folder of the person it was given, not outside a cell, not in the host's `/tmp` (OFFEN-PLAN 3.13): `EPERM` as before |
| Whose it is | the app's; the owner stands in the link's inode, `lstat` shows it |
| Who follows it | only a process with the same user id. Everybody else – a service, another app, the install cell, root – gets `EACCES` for any path through it, as with Linux' `fs.protected_symlinks`, but in every folder. `lstat`, `readlink`, `unlink`, `rename` and `lchown` work for whoever may do them |
| Links of the system, of a package, on a person's drive | belong to no app and are followed as before |

Found on the way and closed: `lchown` on a link on a disk went through to the entry behind it, which got the new owner
**and the mode 0777** (`dpkg` calls it for every link of a package), and `chmod` through a link outside a cell gave the
entry to root. A link now keeps its owner in its own inode, a change through it leaves the owner of the entry alone, and
`chmod` of the link itself is `EOPNOTSUPP` as on Linux.

### Limits

* No user namespaces: cell root is uid 0 of the machine, kept small by the missing rights and the
  read-only view. The ids `cell_chown` sets are the machine's ids (the Linux area's `_apt` is uid 42 of
  the machine).
* `setgid` directories do not pass their group to new entries (no inheritance in the kernel), and a
  set-id bit is simply lost in a cell – `dpkg --verify` reports such files.
* Remounting a bind without `MS_RDONLY` makes it writable again even if its source was read-only (only
  the first bind keeps the source's flags). Only a holder of `MOUNT` can do that; cells of apps drop it.

## Verification

`tools/kern-test/zell-bind-e2e.sh` with `kernel/ultar-kern/user/zellbind.c` (verdict
`ZELL-BIND: ALLES OK`, in `tools/kern-test/ci.sh` after `ZELL-NETZ`):

* binds of `/dev/null` (writes vanish, reads are empty, `stat` shows 1:3), `/dev/zero`, `/dev/urandom`,
  `/dev/tty` onto files; a host file read-only (`EROFS`, also after the remount) and writable (the host
  sees what the cell wrote); the node of a host Unix socket – the cell connects, the host service gets
  its message;
* kind mismatch and `tmpfs` onto a file `ENOTDIR`, missing source `ENOENT`; `unlink`/`rename` of and
  over mount points and `rmdir` of a tmpfs mount point `EBUSY`; afterwards every bound host entry is
  still there; `umount2` of a file mount point shows the empty file again;
* cell root without `file_admin`: `chmod 4755` gives `0755`, `open(O_CREAT, 06755)` no set-id bits,
  the sticky bit stays; `chown`/`fchown` to `_apt` (42) and back in the Linux area, a directory to
  `_apt:root`, in the cell's tmpfs; `chown` clears set-id bits; a host file outside the area through the
  copied (writable) host tree `EPERM`; read-only host tree, read-only bind, `fchown`/`fchmod` through a
  read-only bind and through a descriptor opened before the cell `EROFS`; `/dev/null` `EPERM`; without
  the right (dropped with `CAP_CHOWN`) `EPERM`; a host process with the right but outside a cell
  `EPERM`; afterwards the host sees the owners the cell set in the area and nothing else changed.

`tools/kern-test/rechte-ext4.sh` with `kernel/ultar-kern/user/rechtetest-zeiger.c` (verdict `RECHTETEST-EXT4: ALLES OK`):
an app in its cell makes, renames, removes and follows links in its data (short and long targets), gets `EPERM` in a folder
of the person and in one of its own there; another app and root get `EACCES` for reading, writing, `stat` and `chown` through
them, the file of the system behind one stays as it was; `lchown` and `chmod` reach what they were meant for; the owners stand
on the disk after a hard stop (`debugfs`, `e2fsck`).

Unit tests: the right lists of `ultar-service`, `ultar-init` and the launcher agree with the kernel
bits; `rechtetest`, `zelltest` and `grenztest` expect the full set.

## Open

- see OFFEN-PLAN 3.18.
