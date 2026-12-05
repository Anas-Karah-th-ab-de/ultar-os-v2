# Ultar kernel – no panic without memory, resource groups with limits: integration notes

Fix for finding **K5** ("running out of memory is a kernel panic – a cell without rights halts the whole
machine") = stage 2 of PLAN.md §3.7 (groups with limits). Design, rules and the argument why the machine keeps
running: the section "Design" below. Patch: `CHANGES.patch` (`patch -p1` in the repo root).

Result in one line: the four attacks (`ausbruch --dos mem|tmpfs|pipe|fork`) and five more floods end with the
attacker refused or ended, the machine alive, all memory back and nothing left charged; normal work is not
disturbed; explicit limits are exact; the bare paths cost 5–15 % more instructions, files and pipes got much
faster (numbers: design §9).

## What changed

| File | Change |
|---|---|
| `src/mem.rs`, `src/buddy.rs` (rewritten, English) | page allocator: buddy with merge, two zones (DMA below 4 GiB), single-page cache, per-page owner; kernel reserve; `alloc_page` with policy |
| `src/slab.rs`, `src/heap.rs`, `src/trybuf.rs` (new) | kernel heap on the page allocator: slabs (≤ 2 KiB), chunks (< 64 KiB), page runs; emergency heap; owner header; charge context, `scope`, `kernel`, `fallible`; `mem::try_vec`/`try_with_capacity`/`try_reserve`/`try_copy` |
| `src/groups/` (new: `mod`, `tree`, `pids`, `stats`, `policy`, `files`) | group tree, counters, explicit limits, dynamic rules, choice of the victim, the `cgroup2`-style file tree |
| `src/oom.rs` (new) | what happens on a refused page fault, the watch at scheduling points, end of a process over its limit |
| `src/pipe.rs` (new) | bounded pipe (moved out of `proc.rs`), `F_SETPIPE_SZ`, largest size |
| `src/paging.rs` | every mapping function can fail (`Option`/`Fault`); resident counter; at most 65530 reserved ranges; `unreserve` without a temporary copy |
| `src/proc.rs` | `Group.res`, `Proc.pids`, `Proc.io_done`; programs of the kernel start in `session`/`system`; fault path; context per system call; fallible loader, kernel stack, descriptor table, argument vectors; ELF address checks; `group_members`, `move_group` |
| `src/syscall.rs` | see "System calls" below |
| `src/fs.rs`, `src/ext4.rs` | RAM layer holds shared buffers (`Arc`), `store_file`/`grow`/`ram_usage`, quota through `isolation::tmpfs`; fallible file reads; `stat` of a RAM directory without building the listing; hooks for the group tree; `/sys` |
| `src/isolation/tmpfs.rs` | quota per tree (tmpfs and the host's RAM layer), `size=` |
| `src/isolation/{calls,rights,mount,pid}.rs` | `mount` data argument, type `cgroup2`; right `MANAGE_GROUPS`; initial namespaces charged to the kernel |
| `src/socket.rs` | socket buffers charged to the creator's group and fallible; per-group share of the socket table; bounded send queue and datagram backlog; network tables charged to the kernel |
| `src/procfs.rs`, `src/shell.rs`, `src/signal.rs`, `src/percpu.rs`, `src/main.rs`, `src/selftest.rs` | `/proc/ultar/gruppen`, `/proc/<pid>/cgroup`, `/proc/sys/fs/pipe-max-size`; console command `gruppen`; partial write and signals; per-processor context; modules; `grenztest` in the hardware self test |
| `user/grenztest*.c/.h` (new), `user/Makefile`, `scripts/build-kern.sh` | the tests (130 checks); `grenztest` and the reviewer's `ausbruch` are built and copied to the image |
| `user/zelltest.h`, `tools/kern-test/attacks/ausbruch.c` | `R_ALL` is `0xff` now (the new right; `0x3ff` since R3-K1); nothing else |
| `tools/kern-test/ci.sh` | step 6: `grenztest` with 512 MiB and 2 GiB (`GRENZ_MEM`, `GRENZ_LOG`) |

## System calls: added / changed behaviour

General: a call that fails after the kernel refused it memory returns **`ENOMEM`** (also where the code's own
error would have been `EFAULT`/`ENOENT`/`ENOEXEC`). A **page fault** that cannot get a page ends the process
with status 9 (as `SIGKILL`) or – when the machine as a whole is short – waits until the kernel has ended the
victim (design §4, §6). Nothing below panics.

| Call | Change |
|---|---|
| `read`, `pread64`, `readv` | no kernel buffer of the caller's size for files, `/dev/zero`, `/dev/urandom`; pipe: `ENOMEM` possible |
| `write`, `writev`, `sendto`, `sendmsg`, `sendmmsg` on a pipe / Unix socket | bounded buffer (64 KiB pipe, 256 KiB per socket direction). Blocking: waits for room, delivers everything (`writev`/`sendmsg`: a short count when the buffer fills). `O_NONBLOCK`: `EAGAIN` when full, short count when only part fits. ≤ 4096 bytes: all or nothing. `EPIPE` after part was delivered returns the count. `sendmsg`: one message is at most 1 MiB in total |
| `write`, `pwrite64`, `ftruncate` on a file | `ENOSPC`: quota of the tmpfs / RAM layer; `ENOMEM`: group limit or memory; `EFBIG` (64 MiB per file) as before. A buffer shared with the stored file is copied on the first write |
| `write` to a file of the group tree or `/proc/sys/fs/pipe-max-size` | takes effect at once and reports its error: `EPERM` (no right), `EINVAL`, `EBUSY`, `ESRCH`, `EAGAIN`, `EACCES` (read-only file) |
| `open`, `openat` | `EMFILE` beyond 65536 descriptors; `ENOMEM` if the file cannot be held; `O_CREAT`: `ENOSPC` if the RAM tree is full, `EPERM` below `/proc` and in the group tree; opening a group file or `pipe-max-size` for writing without `MANAGE_GROUPS`: `EACCES` |
| `close` | writes back without copying; a file whose tree has no room is not stored (cannot happen for a single writer: `write` reserves the room) |
| `pipe`, `pipe2`, `socketpair`, `eventfd`, `timerfd_create`, `epoll_create`, `signalfd`, `dup`, `dup2`, `dup3`, `fcntl(F_DUPFD*)`, `accept` | `EMFILE` (65536) / `ENOMEM` from the descriptor table instead of unbounded growth |
| `fcntl` | new: `F_SETPIPE_SZ` (1031; rounded up to a page; `EBUSY` if more is buffered; above the largest size `EPERM` without `MANAGE_GROUPS`), `F_GETPIPE_SZ` (1032) |
| `poll`, `select`, `epoll_wait` | a pipe / Unix socket is writable only with ≥ 4096 bytes of room |
| `epoll_ctl(ADD)` | `ENOMEM` beyond 65536 entries |
| `brk` | growth that is refused leaves the break unchanged (glibc: `ENOMEM`) |
| `mmap` | `ENOMEM`: more than 65530 reserved ranges, or (file mappings, populated at once) a refused page – what the call mapped is taken back. Anonymous mappings stay lazy |
| `munmap` | `ENOMEM` if a range would have to be split beyond 65530 |
| `fork`, `vfork`, `clone` | `EAGAIN`: `pids.max` (explicit or dynamic) of the group or an ancestor; `ENOMEM`: no memory for the copy (nothing stays behind); with `CLONE_NEWNS`/`CLONE_NEWPID` the child gets its own group (`ENOSPC` if no group slot is free) |
| `execve` | `ENOMEM` if the image cannot be loaded (the caller keeps running); `E2BIG` for more than 192 KiB per vector; `ENOEXEC` for segment addresses outside the user area |
| `mount` | 5th argument is read: tmpfs option `size=<bytes>[k|m|g]` or `size=<n>%`, `EINVAL` if malformed; new type `cgroup2` (the group tree, inside a mount namespace) |
| `mkdir`, `rmdir`, `unlink` | in the group tree: create / remove a group (`EPERM`, `EEXIST`, `EINVAL`, `EBUSY`, `ENOSPC`); in a full tmpfs: `ENOSPC` |
| `symlink`, `symlinkat`, `rename*` | `ENOSPC` when the tmpfs is full (`rename` no longer copies the data) |
| `sendfile` | at most 16 MiB per call; short count / `EAGAIN` / waits on a full pipe; the input position moves by what was written |
| `getdents64` | at most 64 KiB per call; `ENOMEM` possible |
| `statfs`, `fstatfs` | a path in a RAM tree reports that tree's quota and use (`f_type` tmpfs) |
| `socket` | `ENFILE`: 4096 sockets in all, 512 for a group below `apps`/`cells` |
| `sendto`/`write` (UDP, TCP), `recv*` | UDP payload over 65507 bytes: `EMSGSIZE`; TCP: `ENOBUFS` when the send copy is refused; `recv`: `ENOMEM`; incoming data the owner's group has no memory for is dropped |
| `prctl` | `PR_ULTAR_RIGHTS_GET` returns `0xff` for all rights; new bit `0x80` = `MANAGE_GROUPS`; `PR_CAPBSET_READ/DROP` know capability 24 (`CAP_SYS_RESOURCE`). Since R3-K1 all rights are `0x3ff` (`SET_ID`, `FILE_ADMIN`: `kernel-identities.md`) |
| `getrandom` | `ENOMEM` possible |
| `sysinfo`, `/proc/meminfo` | total = memory managed by the page allocator (slightly less than before: without the page records and the emergency heap); free now includes what the former fixed heap held unused |

New files: `/sys/fs/cgroup/**` (below), `/proc/ultar/gruppen` (tree + rules + counters; host readers only),
`/proc/<pid>/cgroup` (`0::<path>`; a reader inside a pid namespace sees `0::/`), `/proc/sys/fs/pipe-max-size`.
`/` lists `sys`.

### The group tree (`/sys/fs/cgroup`)

Directories `system`, `session`, `apps`, `cells`; `mkdir`/`rmdir` below them. Files per group:
`cgroup.procs` (read: pids; write a pid or `0` = self to move), `cgroup.controllers`, `cgroup.events`,
`memory.current`, `memory.peak`, `memory.max` (write bytes, `K`/`M`/`G`, or `max`), `memory.min` (read: the
protected minimum of the dynamic rules), `memory.events` (`max`, `oom_kill`), `pids.current`, `pids.peak`,
`pids.max` (write a number or `max`), `pids.events`, `ultar.pids.effective`, `ultar.memory.pressure`.
Not Linux: `memory.max` below the current use → `EBUSY`; no process directly in `/`, `apps`, `cells` → `EBUSY`;
no `cgroup.subtree_control` (both controllers are always on), no `memory.high`/`memory.low`/`swap`, no CPU or IO files.

## How to wire it

* Kernel log lines of this area are codes, not sentences (rule `text` of `ultar-check`): `[mem] oom-kill group|largest-of <path> free=… procs=… used=…`
  and `[mem] oom-end <name> pid=… group=… reason=group-limit|over-share|no-memory|over-limit`.
* A launcher of a cell: `clone(CLONE_NEWNS|CLONE_NEWPID)` as before – the child is in `cells/cell-<pid>`
  automatically. Set limits from outside through that directory, and **drop rights with `~0UL`**, not `0x7f`
  (a launcher that drops the old mask keeps `MANAGE_GROUPS`).
* `ultar-init` (group `system`) should put the surface into `session` and each app into `apps/<id>`
  (`mkdir` + write the pid to `cgroup.procs` before `execve`); until it does, its children stay in `system`,
  which the dynamic rules never refuse or end.
* Kernel code that holds a table shared by all processes and grows it inside a system call: wrap the growth in
  `heap::kernel(…)`; code that builds a buffer whose size a caller chooses: `mem::try_*` and return the error.
* `BUSCK=<file>` for `ci.sh` as before when building outside the workspace.

## Gate (final tree)

Build: `IMG=1 bash scripts/build-kern.sh` → 41 compiler warnings, the same count as the untouched tree (no new
kind of warning; `logs/gate-N.build.log`).

`tools/kern-test/ci.sh` three times with `SMP=2`, once with `SMP=4` (`logs/gate-summary.txt`, full logs
`logs/gate-N*.log`):

```
== gate run 1 (SMP=2)
ok    alle Geräte haben einen Treiber
ok    Ergebnis: ALLES OK
ok    BUS SELFCHECK OK
ok    ZELLTEST: ALLES OK
[kern] bereit nach 158 ms
ok    ZELLTEST-EXT4: ALLES OK
ok    GRENZTEST: ALLES OK (512 MiB, 130 checks)
ok    GRENZTEST: ALLES OK (2048 MiB, 130 checks)
== gate run 2 (SMP=2)   … identical, bereit nach 158 ms
== gate run 3 (SMP=2)   … identical, bereit nach 157 ms
== gate run 4 (SMP=4)   … identical, bereit nach 223 ms
```

Every run: `zelltest` 129 `ok`, `grenztest` 130 `ok` at each size, 0 `FEHLER`, no panic, emergency heap used
0 times, 0 bad frees, 5 kills by the kernel (all intended by the tests). The kernel's own charged memory before
and after `grenztest`: 259 920 → 261 792 bytes (512 MiB), 259 920 → 265 136 bytes (2 GiB).
Additionally once with 6 GiB (`-m 6144`, memory above 4 GiB in use): `kerntest`, `zelltest`,
`grenztest positiv`, `grenztest grenzen` all OK.

Excerpt (run 3, 512 MiB):

```
ok     Grenze: Prozess wird an der Grenze beendet (SIGKILL), nicht der Rechner
ok     Grenze: genau bis zur Grenze – 31 MiB bekommen, das 32. nicht mehr ganz
ok     Grenze: memory.current und memory.peak nie über memory.max
ok     Grenze pids.max = 6: genau 5 Kinder neben dem Prozess selbst, das 6. -> EAGAIN
DOS mem: Zelle ohne Rechte (Rechte=0) beginnt
[mem] oom-end ausbruch pid=354 group=/cells/cell-354 reason=over-share
DOS mem: Wirt lebt noch, Zelle endete mit Status 0x9
ok     Angriff Speicher (3 GiB berühren): endet von selbst – abgewiesen oder beendet
ok     Angriff Speicher (3 GiB berühren): Wirt lebt, ein normales Programm startet und endet mit Erfolg
ok     Angriff Speicher (3 GiB berühren): Speicher ist wieder frei, `cells` beim alten Stand, kein Rest
  tmpfs: write endete nach 60 MB mit No space left on device
  fork: endete nach 56 Prozessen mit Cannot allocate memory
[mem] oom-kill group /cells/cell-444 free=5260KiB procs=1 used=52605KiB
[mem] oom-kill group /cells/cell-443 free=4096KiB procs=1 used=27981KiB
[mem] oom-kill largest-of /session free=4096KiB procs=1 used=19660KiB
ok     Reihenfolge: zuerst die grössere Zelle, dann die kleinere, zuletzt das Sitzungsprogramm
ok     Reihenfolge: der Systemdienst, der den Speicher nahm, wurde nicht beendet
ok     Abrechnung: der Kern selbst hält am Ende nicht mehr als am Anfang (± 64 KiB), apps und cells sind leer
GRENZTEST: ALLES OK
```

## What the tests cover (`grenztest`, sections `positiv | grenzen | angriffe | dynamik`)

* **Normal work is not disturbed**: 40 % of free memory (≤ 512 MiB) allocated, checked, freed, and free again;
  200 processes in sequence, 3 × 40 at once; pipe rules (64 KiB, `EAGAIN`, atomic ≤ 4096, short counts,
  `F_SETPIPE_SZ`), content through a pipe in odd pieces, 24 MiB through a pipe and 8 MiB through a socket pair
  with a reader; tmpfs with `size=4m` (inside, over → `ENOSPC`, room again after delete, empty entries and
  links count) and with the default quota; the host's RAM layer.
* **Explicit limits**: `memory.max` 32 MiB – 31 MiB granted, the process ended at the limit, `memory.peak` ≤ max;
  8 MiB – `brk` and file writes get `ENOMEM`, small calls and `fork` go on; `pids.max` 6 – exactly 5 children,
  then `EAGAIN`; after the processes end `memory.current` = 0 and `pids.current` = 0; the tree's error cases;
  everything refused without `MANAGE_GROUPS`; a cell's own group appears, counts its memory and disappears.
* **Attacks by a cell without rights**: the reviewer's four (`mem`, `tmpfs`, `pipe`, `fork`), many 16-MiB files,
  floods of symbolic links, 2000 full pipes, descriptors up to the table's end, 65530 mappings. After each: a
  normal program runs, free memory is back (within 8 MiB – heap blocks kept for reuse), `cells` is charged
  exactly what it was before, no removed group has memory left.
* **Dynamic rules**: a cell is refused exactly where the protected minimum of `system`/`session` begins and a
  session program still gets that minimum; with the minimums in use the largest cell is refused at the low
  watermark while a small one still gets memory; at the critical line the kernel ends the larger cell, then
  the smaller, then the largest session program, never the `system` process that took the memory.
* At the end: no bad free in the page allocator, the kernel's own memory as at the start.

## Not done / not tested (honest list)

* **CPU weight** is not implemented: the scheduler is a round-robin without weights; no CPU files in the tree.
  IO, network and GPU limits of §3.7: not part of this stage.
* **Not every large allocation is fallible.** Converted are the paths a process drives by a size it chooses
  (design §4). Still forced (served from the reserve / emergency heap, a panic only if those are exhausted or
  too fragmented for the block): copy of the epoll list in `epoll_wait` (≤ 1 MiB), frame-buffer reads
  (≤ 16 MiB, needs `RAW_DEVICE`), `/proc` listings and the scheduler's wake-up table (grow with the number of
  threads), the process table, FAT/ext4 metadata and directory listings of the host's disks, the dynamic
  loader's file. The panic handler itself is unchanged.
* Memory is **not moved** with a process between groups (charged where it was allocated, like Linux).
  `unshare()` of namespaces does not create a group – only `clone` does.
* `memory.max` cannot be set below the current use (`EBUSY`); there is no reclaim, no swap, no
  `memory.high`. At an explicit limit the kernel ends the process that faults, not "the largest of the group".
* A file written by a process that is **not confined** into the host's RAM layer stays charged to the writer's
  group after that group is removed (shown as `reste` in `/proc/ultar/gruppen`); a confined cell cannot do that.
* The quota of the host's RAM layer is `T/4` for all hosts' writers together; no per-directory quota.
* Sockets: the per-group share is fixed at 512; socket buffers follow the group's memory rules but have no own
  file in the tree. `SO_SNDBUF`/`SO_RCVBUF` unchanged (ignored).
* A blocked pipe writer wakes on every pipe/network event and looks again (as readers already did).
* The first 256 MiB of RAM stay unmanaged (window for fixed-address programs) – unchanged.
* The dynamic numbers (shares `T/64`, `T/16`, `T/8`, `G/8`, 512 sockets) are first values, not tuned on real
  workloads; they are constants in `groups/policy.rs` / `mem.rs`.
* Not tested: real hardware (QEMU TCG only, no KVM here); more than 4 processors; memory above 4 GiB beyond one
  boot with 6 GiB; nested cells (group below the starter's group – code path only); `cgroup2` mounted inside a
  cell; threads (`CLONE_VM`) against `pids.max` (only processes); TCP under memory refusal; a group tree with
  all 1024 slots in use; ext4 as writable root together with the quota.
* `selftest::run` on real hardware now runs `grenztest`, which fills memory on purpose (minutes on machines
  with much RAM).
* RULES.md items that do not fit a `no_std` kernel binary, as in stage 1: no `cargo test`/clippy gate (the
  checks are the ring-3 programs in QEMU), no i18n keys (kernel log and test output are German like the rest
  of the kernel), existing German identifiers stay; `syscall.rs`/`proc.rs` were over the size rules and grew.

---

# Design – merged from the former design document (kernel-memory-groups-design) on 2026-12-05

## Ultar kernel – memory that cannot stop the machine, and resource groups (design)

Stage 2 of PLAN.md §3.7 ("Gruppen": how much a process may *consume*) and the fix for finding K5
("running out of memory is a kernel panic – a cell without rights halts the whole machine").
Integration notes, changed system calls and test results: the sections above.

Owner's requirement, binding for every rule below: **limits are dynamic where nothing is configured, so that
everything keeps running well – no fixed small caps that break normal programs – but the machine never stops.**

### 1. What was wrong

* The kernel heap was one fixed block (a quarter of the largest memory region, at most 256 MiB); user pages came
  from the rest. A failed allocation in either pool was `expect("kein Speicher")` or Rust's allocation error –
  a kernel panic.
* Everything a process can make the kernel hold lived in that heap without any bound or owner: file contents
  (every open file is a buffer in the kernel), tmpfs trees, pipe buffers, process tables.
* So one process without any right could stop the machine in four ways (reproduced with
  `tools/kern-test/attacks/ausbruch.c --dos mem|tmpfs|pipe|fork`).

### 2. One pool of memory

`mem.rs`, `buddy.rs` – **page allocator.** All usable memory of the firmware map is managed by a buddy allocator (blocks of
2^0 … 2^16 pages, merged on free), two zones (below/above 4 GiB: drivers get DMA memory from below first,
processes from above first). A per-page record (4 bytes) holds the state and the owner. In front of the buddy
lists sits a cache of up to 512 single pages, refilled 32 at a time, so the common case – one page for a process –
costs a few instructions.

`slab.rs`, `heap.rs` – **kernel heap on top of the page allocator**, no fixed size any more:

| Request | Served from | Given back |
|---|---|---|
| ≤ 2 KiB, alignment ≤ 16 | slabs: 13 size classes, constant time | a slab without objects returns its pages |
| < 64 KiB | chunks (2 MiB, 4 MiB above 4 GiB of memory …; smaller if memory is fragmented), each a `linked_list_allocator` heap | an empty chunk returns its pages (one is kept) |
| ≥ 64 KiB | a run of pages straight from the page allocator | at once |

So file data, pipes, process tables and user pages all draw from the same memory and return to it. Nothing is
"heap memory" or "user memory" in advance – that is what lets the limits be dynamic.

**Reserves** (so that the kernel can always handle a shortage):

* *kernel reserve* = `T/64`, 4 … 64 MiB (`T` = managed memory). Requests *with policy* (§4) are refused before
  free memory falls below it; only the kernel's own small objects go lower.
* *emergency heap* = `T/256`, 1 … 8 MiB, set aside at start and never used otherwise. It serves a request only
  when the page allocator has nothing left; using it marks memory as critical (§6).

### 3. Accounting: every byte has an owner

Every allocation is charged to a **resource group** (§5) – in the allocators themselves, not at selected call
sites, so there is no kind of kernel object that escapes it:

* The *context* of a processor (`heap::context`) is the group of the process it works for: set when a process is
  scheduled, on every system call and fault; the kernel itself (console, scheduler) is the root group.
* A small object carries a 16-byte header with its owner and charged size; a page or page run has the owner in
  its page record. Freeing un-charges *that* owner, whoever frees and whenever.
* A child is charged to all ancestors (atomic counters in a fixed table: charging needs no lock and no memory).

What this covers: anonymous pages and page tables, file buffers of open descriptors, tmpfs data and names, pipe
and Unix-socket buffers, TCP/UDP buffers of a socket (charged to the group that created the socket), kernel
stacks, process and descriptor tables, mount tables, epoll lists, strings.

Scopes: `heap::scope(group, …)` charges to another group – used by `fork`/`clone` (everything the child needs is
the child's, which matters when the child is a new cell) and for programs the kernel starts. `heap::kernel(…)`
charges to the kernel: used where a process touches a table shared by all (process table, pid tables, the RAM
layer's and tmpfs' index trees, socket table, network queues, terminal buffers, the FAT sector cache, console
output, the initial namespaces). Rule of thumb: data belongs to who wrote it, shared index structures to the
kernel.

Consequence that is tested: when the processes of a group are gone, its `memory.current` is exactly 0, and the
kernel's own total after thousands of processes, files, pipes and cells is where it was (± a few kB of grown
tables).

### 4. Refusing instead of panicking

Rust's collections cannot report a failed allocation. Therefore two kinds of requests:

* **With policy** – may be refused: limits of the group (§5), dynamic rules (§6), kernel reserve.
  * every page for a process (`mem::alloc_page`: user pages, page tables) – `paging.rs` returns the refusal;
  * every kernel buffer whose size a caller chooses: inside `heap::fallible(…)` (helpers `mem::try_vec`,
    `try_with_capacity`, `try_reserve`, `try_copy`), from one page up. Converted sites: user buffers of
    `read`/`write`/`send*`/`recv*`, file buffers (open, write, truncate, FAT/ext4 reads, copy-on-write), pipe
    and socket buffers, descriptor tables, directory listings, `getdents`, the mapping list of `mmap`, kernel
    stacks and descriptor tables of `fork`, argument strings of `execve`, `getrandom`.
* **Forced** – everything else (the small bookkeeping objects of a system call, and whatever large site is not
  converted): charged without asking and served as long as memory physically exists – from the kernel reserve
  and finally the emergency heap. The limits catch up at the next safe point (§7).

What a refusal becomes:

| Where | Result |
|---|---|
| inside a system call | `ENOMEM` (also when the code's own error would have been `EFAULT`/`ENOENT`: a call that fails after a refused request reports `ENOMEM`), `EAGAIN` for `pids.max`, `ENOSPC` for a tmpfs quota |
| page fault, the group's own doing (explicit limit, protected minimum, fair share) | the faulting process ends like `SIGKILL` (status 9) |
| page fault, the machine is short | the kernel ends the *victim* (§6) and the faulting process tries again; if there is nobody to end, the faulting process ends |

A request below one page is always forced: the many tiny buffers of a system call must keep working for a group
at its limit, otherwise it could not even exit cleanly.

### 5. Groups

A tree with four fixed branches: `system` (core services), `session` (the user's surface and programs), `apps`
(one group per app), `cells` (containers, foreign systems). Every other group is a child of a branch or of
another group (at most 6 levels, 1024 groups).

* Programs the kernel starts: `ultar-init` and background services → `system`; console programs, the desktop
  shell, the self test → `session`. A child stays in its parent's group.
* **A process started in new namespaces** (`clone` with `CLONE_NEWNS`/`CLONE_NEWPID` – a cell) **gets its own
  group** `cell-<pid>`: below `cells` if the starter is in `system`/`session`, otherwise below the starter's own
  group – so starting a cell is never a way out of a limit. The group disappears with its last process.
* Per group: `memory.current/peak/max`, `pids.current/peak/max` (threads; released when reaped), event counters.
* Interface: a `cgroup2`-style file tree at `/sys/fs/cgroup` (`groups/files.rs`; table of files in
  the sections above), `/proc/<pid>/cgroup`, `/proc/ultar/gruppen`, console command `gruppen`.
* Right **`MANAGE_GROUPS`** (bit 7, Linux name `CAP_SYS_RESOURCE` for `prctl(PR_CAPBSET_*)`): needed for every
  change – create/remove a group, set a limit, move a process, raise the largest pipe size. Droppable like the
  others; programs started by the kernel hold it, a cell is expected to drop every right (`~0`).
* Moving a process counts its threads in the new group at once; memory already charged stays where it is until
  freed (as under Linux). No process can be placed directly in the root, `apps` or `cells`.
* A removed group that still has memory charged (objects that outlived its processes, e.g. a file a
  non-confined process left in the host's RAM layer) keeps its slot until that memory is freed; the ancestors
  keep counting it. `/proc/ultar/gruppen` shows such groups (`reste`).

**Explicit limits** are exact for everything with policy: `memory.current` never exceeds `memory.max` through
pages or buffers. Small forced objects are charged too; a process whose system call leaves its group above
`memory.max` is ended at the end of that call. `memory.max` below the current use is refused (`EBUSY`) – the
kernel cannot take memory back. `pids.max`: the fork that would exceed it gets `EAGAIN`.

**CPU** is not part of this stage: the scheduler is a plain round-robin over all threads and has no notion of
weight; adding one is a scheduler change of its own (plan: "the scheduler knows the branches").

### 6. Dynamic rules (nothing configured)

All derived from `T` at start (`groups/policy.rs`); with plenty of memory the whole check is one comparison.

| Name | Value | 512 MiB VM (T = 243.5 MiB) | 2 GiB VM (T = 1772 MiB) |
|---|---|---|---|
| reserve | `T/64`, 4 … 64 MiB | 4 MiB | 27.7 MiB |
| critical | reserve × 1.5 | 6 MiB | 41.5 MiB |
| low | reserve + `T/16` (16 … 256 MiB) | 20 MiB | 138 MiB |
| protected(`system`) | `T/16`, 16 … 512 MiB | 16 MiB | 111 MiB |
| protected(`session`) | `T/8`, 32 MiB … 1 GiB | 32 MiB | 222 MiB |
| threads, whole machine `G` | `T/64 KiB`, 256 … 65536 | 3896 | 28353 |
| threads per branch / per group | `G/2` / `G/8` (`system`: `G`) | 1948 / 487 | 14176 / 3544 |
| tmpfs / RAM-layer quota | `T/4`, at least 8 MiB (`size=` overrides) | 60.9 MiB | 443 MiB |
| pipe | 64 KiB, `F_SETPIPE_SZ` up to `/proc/sys/fs/pipe-max-size` (1 MiB) | | |

(On this kernel the first 256 MiB of physical memory are the window for fixed-address programs and are not
managed, hence `T` < RAM.)

A request with policy of `n` bytes by a group in branch `B` is refused, in this order:

1. `free − n < reserve`;
2. `B ≠ system` and `free − n < reserve + unused protected minimum` of `system` (and of `session` if `B` is
   `apps`/`cells`). Unused = protected − charged. *The other branches cannot consume the minimum.*
3. `B ≠ system`, `free − n < low`, and the requester's *unit* is the **offender**. *Largest relative to its fair
   share is refused first; the others go on.*

Units: `session` as a whole, and every child group of `apps` and `cells` (with what lies below it). With `M` =
number of such children that hold memory or processes, plus one, and `S = T − reserve − protected(system) −
protected(session)`: fair share of a child = `S/M`, of the session = `protected(session) + S/M`. Offender = the
unit with the largest `charged/share`; equal: the higher slot number.

**Critical** (`free < critical`, or the emergency heap was used): the kernel ends a victim –

1. the offender among the children of `cells` and `apps` that still have a live process: *all* processes of
   that group and the groups below it;
2. only if there is none: the single largest process of `session` (most resident pages; equal: highest pid);
3. never a process of `system`.

One victim at a time: the next is chosen when memory is still critical after the previous victim's memory was
released, at the earliest 250 ms later. Checked at every scheduling decision and after every system call
(`oom::watch`), and directly by a page fault that the reserve refused. Each decision is logged
(`[mem] oom-kill …` / `[mem] oom-end …`) and counted in `memory.events` (`oom_kill`).

Why these rules do not disturb normal work: rule 1–3 need free memory to be below
`max(reserve + both protected minimums, low)` – about 20 % of memory on the VMs above. A process alone on the
machine can use everything down to that line.

### 7. Bounds on single objects

* **Pipe / Unix socket**: bounded buffer (64 KiB / 256 KiB per direction). A full buffer blocks the writer or
  gives `EAGAIN`; writes up to 4096 bytes are all-or-nothing; a blocking `write` delivers everything, continuing
  across waits (`Res::Partial`). `poll` reports writable only with ≥ 4096 bytes of room.
* **tmpfs and the host's RAM layer**: quota per tree (`isolation/tmpfs.rs`) counting data + path + 128 bytes per
  entry, reserved when a descriptor grows a file (so the writer gets `ENOSPC` at `write`). File buffers are
  shared between the stored file and descriptors until written (copy on write) – opening a RAM file no longer
  copies it.
* **Descriptors**: 65536 per process (`EMFILE`). **Mappings**: 65530 reserved ranges per address space
  (`ENOMEM`). **epoll**: 65536 entries. **Arguments of `execve`**: 192 KiB per vector (`E2BIG`).
* **Sockets**: 4096 in all, 512 per group below `apps`/`cells` (`ENFILE`); UDP datagrams waiting on a socket
  ≤ 256 KiB in total; the send queue ≤ 4 MiB; received data that the owner's group gets no memory for is
  dropped (TCP: not acknowledged).
* **ELF loader**: segment addresses and sizes are checked before pages are mapped. (Also closes a hole next to
  K5: a relocatable program with a wrapped segment address could place user pages over the kernel's identity
  map in its own address space.)

### 8. Why the machine does not stop – and what is left

1. Every path that grows with a size the caller chooses (pages, buffers ≥ one page listed in §4) is refused by
   policy *before* memory is short and reports an error.
2. What is not converted is forced: bounded per call, charged, and served from the kernel reserve, which the
   policy keeps free. If a group is pushed over its limit that way, its process is ended at the end of the call.
3. Before free memory reaches the reserve it passes *critical*: the kernel ends the group that holds the most
   (never `system`), which frees memory synchronously (or at the victim's next kernel entry on another core).
4. The emergency heap covers the moment between.

An allocation can still fail for good only if the emergency heap is exhausted as well, or if a *forced* request
needs a contiguous block that fragmented memory cannot supply (the emergency heap serves it if it fits).
Known forced sites that can be large: the copy of the epoll list in `epoll_wait` (≤ 1 MiB), reads of the frame
buffer (≤ 16 MiB, needs `RAW_DEVICE`), listings in `/proc` and the scheduler's wake-up table (proportional to
the number of threads, ≤ 65536), the process table itself, ext4/FAT metadata of the host's disks. None of them
can be driven by a cell beyond the bounds named. They are listed under "Not done".

### 9. Cost

Instruction counts in QEMU (`-icount`, one CPU, 1 ns per instruction), original kernel → this kernel:

| Operation | before | after |
|---|---|---|
| `getpid` × 200 000 | 60 ms | 68 ms |
| `fork` + `wait` × 300 | 129 ms | 146 ms |
| touch 128 MiB of fresh memory | 28 ms | 32 ms |
| unmap 128 MiB | 3 ms | 10 ms |
| create 2000 files in one RAM directory | 17 861 ms | 123 ms |
| `stat` + read / unlink 2000 files | 34 / 18 ms | 38 / 21 ms |
| pipe: 4 KiB write + read × 20 000 | 1676 ms | 92 ms |
| `mmap` + touch + `munmap` × 20 000 | 60 ms | 60 ms |
| `fork` + `execve` × 50 | 234 ms | 240 ms |

The price of accounting and of a page allocator that merges is 5–15 % on the bare paths (unmap: freed pages are
merged now); files and pipes are faster by orders of magnitude because small objects are constant-time (slabs),
`stat` of a directory no longer builds its listing, and pipe data is copied in bulk.
