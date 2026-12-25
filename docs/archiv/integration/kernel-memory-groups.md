# Ultar kernel – no panic without memory, resource groups with limits

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 · processor shares and bounds, `memory.high`, taking back, lists that can be refused (7.7), pages shared after `fork` (3.16; branch `offen/w4-kern`, QEMU/KVM) · before: cause of the refused `clone` (7.7, branch `offen/w3-kern`, QEMU/KVM) · before: 2026-12-21 · `execve` strings up to 128 KiB (branch `offen/hw13-geraet-teil2`, QEMU and device G1) · before: 2026-12-13 · checked against `main` 9acec0c0 + branch `fix/hw9-befunde` (guard pages: only own tables merged, retired list shrinks; ext4 cache and pid number table charged to the kernel; device report HW-9) and `main` ffbfd40a + branch `claude/project-thread-qonhm8` (the process table is trimmed by an idle core when its lock was busy, pid namespace gives room back, second flood waits for memory; device report HW-8) and `main` 91749a9f + branch `claude/project-thread-pcqd38` (process table gives its room back, refused frees name their caller, second round of the process flood; device report HW-7) and `main` 5f25456e + branch `claude/project-thread-9jjrmd` (memory eater, page-fault lookup), against `main` 2e173279 + branch `claude/project-thread-9jjrmd` (continued writes; earlier parts against 03ea567b) · Evidence: QEMU (`grenztest` 512/2048 MiB, `zuteilfehler.sh` in `ci.sh`); device: `grenztest` under `kvm-on-target` ALLES OK (2026-12-11, `main` e65fb01f), the bare-metal remote test stood in `grenztest` (cause below, fix not yet on the device)

## Purpose

Running out of memory must not stop the machine (finding K5: "running out of memory is a kernel panic – a cell
without rights halts the whole machine"), and every process belongs to a resource group with limits (stage 2 of
`docs/PLAN.md` §3.7). The four attacks (`ausbruch --dos mem|tmpfs|pipe|fork`) and five more floods end with the
attacker refused or ended, the machine alive, all memory back and nothing left charged; normal work is not
disturbed; explicit limits are exact. The bare paths cost 5–15 % more instructions, files and pipes got much
faster (numbers: Design, 9).

## Structure

### Files

| File | Change |
|---|---|
| `src/mem.rs`, `src/buddy.rs` (rewritten, English) | page allocator: buddy with merge, two zones (DMA below 4 GiB), single-page cache, per-page owner; kernel reserve; `alloc_page` with policy |
| `src/slab.rs`, `src/heap.rs`, `src/trybuf.rs` | kernel heap on the page allocator: slabs (≤ 2 KiB), chunks (< 64 KiB), page runs; emergency heap; owner header; charge context, `scope`, `kernel`, `fallible`; `mem::try_vec`/`try_with_capacity`/`try_reserve`/`try_copy` |
| `src/groups/` (`mod`, `tree`, `pids`, `stats`, `policy`, `files`) | group tree, counters, explicit limits, dynamic rules, choice of the victim, the `cgroup2`-style file tree |
| `src/heap/inherit.rs`, `groups/tree.rs` (`settle`, `heir`, `hand_over`) | what a removed group left in shared tables goes to its parent group (Design 5, 2026-12-25) |
| `src/groups/share.rs`, `src/prio.rs` | `cpu.weight`, `cpu.max`: whose thread the scheduler takes next, who stands still (Design 10) |
| `src/syscall/pollset.rs` | `poll` and `select` without a bound of their own, their lists refusable |
| `src/groups/high.rs`, `src/groups/reclaim.rs`, `src/memfd/clean.rs` | `memory.high`; taking back clean file pages and the ext4 cache before anybody is slowed down, refused or ended (Design 11) |
| `src/paging/cow.rs`, `src/mem.rs` (`share_page`, `release_page`) | pages shared after `fork`, copied at the first write (Design 12) |
| `src/proc/list.rs`, `src/trybuf.rs` (`Text`) | what `/proc` and the scheduler ask of all processes, without copying what they do not show; text that can be refused |
| `src/oom.rs` | what happens on a refused page fault, the watch at scheduling points, end of a process over its limit |
| `src/pipe.rs` | bounded pipe (moved out of `proc.rs`), `F_SETPIPE_SZ`, largest size |
| `src/paging.rs` | every mapping function can fail (`Option`/`Fault`); resident counter; at most 65530 reserved ranges; `unreserve` without a temporary copy |
| `src/proc.rs` | `Group.res`, `Proc.pids`, `Proc.io_done`; programs of the kernel start in `session`/`system`; fault path; context per system call; fallible loader, kernel stack, descriptor table, argument vectors; ELF address checks; `group_members`, `move_group` |
| `src/syscall.rs` | see "System calls" below |
| `src/fs.rs`, `src/ext4.rs` | RAM layer holds shared buffers (`Arc`), `store_file`/`grow`/`ram_usage`, quota through `isolation::tmpfs`; fallible file reads; `stat` of a RAM directory without building the listing; hooks for the group tree; `/sys` |
| `src/isolation/tmpfs.rs` | quota per tree (tmpfs and the host's RAM layer), `size=` |
| `src/isolation/{calls,rights,mount,pid}.rs` | `mount` data argument, type `cgroup2`; right `MANAGE_GROUPS`; initial namespaces charged to the kernel |
| `src/socket.rs` | socket buffers charged to the creator's group and fallible; per-group share of the socket table; bounded send queue and datagram backlog; network tables charged to the kernel |
| `src/procfs.rs`, `src/shell.rs`, `src/signal.rs`, `src/percpu.rs`, `src/main.rs`, `src/selftest.rs` | `/proc/ultar/gruppen`, `/proc/<pid>/cgroup`, `/proc/sys/fs/pipe-max-size`; console command `gruppen`; partial write and signals; per-processor context; modules; `grenztest` in the hardware self test |
| `user/forktest*.c/.h`, `tools/kern-test/fork-kopie.sh` | the tests of Design 12, on this kernel and on Linux |
| `user/grenztest*.c/.h`, `user/Makefile`, `scripts/build-kern.sh` | the tests (130 checks and those of `anteile` and `listen`); `grenztest` and the reviewer's `ausbruch` are built and copied to the image |
| `user/zelltest.h`, `tools/kern-test/attacks/ausbruch.c` | `R_ALL` is `0xff` now (the new right; `0x3ff` since R3-K1); nothing else |
| `tools/kern-test/ci.sh` | gates `GRENZTEST` with 512 MiB and 2 GiB (`GRENZ_MEM`), its part `anteile` also with one processor, and `ZUTEILFEHLER` |
| `src/zuteilfehler.rs`, `src/shell.rs` (console command `zuteilfehler`), `src/percpu.rs` (`zuteilfehler`, `undo`), `Proc.zuteilfehler` | allocation failure injection for tests (2026-12-06, OFFEN-PLAN P4.5), see "Allocation failure injection" below |
| `user/zuteiltest.c`, `tools/kern-test/zuteilfehler.sh` | the load run under injection and the test around it (`ZUTEILFEHLER: ALLES OK`) |

### System calls: added / changed behaviour

General: a call that fails after the kernel refused it memory returns **`ENOMEM`** (also where the code's own
error would have been `EFAULT`/`ENOENT`/`ENOEXEC`). A **page fault** that cannot get a page ends the process
with status 9 (as `SIGKILL`) or – when the machine as a whole is short – waits until the kernel has ended the
victim (design §4, §6). Nothing below panics.

| Call | Change |
|---|---|
| `read`, `pread64`, `readv` | no kernel buffer of the caller's size for files, `/dev/zero`, `/dev/urandom`; pipe: `ENOMEM` possible |
| everything that takes something out of a queue (`read` of a pipe, socket, eventfd, timerfd, signalfd; `recvmsg` with descriptors; `wait4`, `waitid`) and everything that makes descriptors and then writes their numbers (`pipe`, `socketpair`) | the target pages are put in place first (`AddrSpace::ready_to_write`): refused memory or a bad address leaves the data, the child or the descriptor table as it was (2026-12-24; before, the bytes were gone) |
| any call with a buffer in a part of the main stack the program never touched | the stack grows as at an access of the program (2026-12-24; before `EFAULT`) |
| `write`, `writev`, `sendto`, `sendmsg`, `sendmmsg` on a pipe / Unix socket | bounded buffer (64 KiB pipe, 256 KiB per socket direction). Blocking: waits for room, delivers everything (`writev`/`sendmsg`: a short count when the buffer fills). `O_NONBLOCK`: `EAGAIN` when full, short count when only part fits. ≤ 4096 bytes: all or nothing. `EPIPE` after part was delivered returns the count. `sendmsg`: one message is at most 1 MiB in total |
| `write`, `pwrite64`, `ftruncate` on a file | `ENOSPC`: quota of the tmpfs / RAM layer; `ENOMEM`: group limit or memory; `EFBIG` (64 MiB per file) as before. A buffer shared with the stored file is copied on the first write |
| `write` to a file of the group tree or `/proc/sys/fs/pipe-max-size` | takes effect at once and reports its error: `EPERM` (no right), `EINVAL`, `EBUSY`, `ESRCH`, `EAGAIN`, `EACCES` (read-only file) |
| `open`, `openat` | `EMFILE` beyond 65536 descriptors; `ENOMEM` if the file cannot be held; `O_CREAT`: `ENOSPC` if the RAM tree is full, `EPERM` below `/proc` and in the group tree; opening a group file or `pipe-max-size` for writing without `MANAGE_GROUPS`: `EACCES` |
| `poll`, `ppoll`, `select`, `pselect6` (`src/syscall/pollset.rs`) | every entry counts (2026-12-25; before only the first 256, or numbers below 1024: an event of any other was never told), the list and what is gathered for it can be refused (`ENOMEM`); more entries than `RLIMIT_NOFILE`: `EINVAL`; an entry with a negative number is passed over (before: ready at once with `POLLNVAL`, so a program that switches entries off turned without waiting); `select` answers all three sets, a closed descriptor is `EBADF` |
| `close` | writes back without copying; a file whose tree has no room is not stored (cannot happen for a single writer: `write` reserves the room) |
| `pipe`, `pipe2`, `socketpair`, `eventfd`, `timerfd_create`, `epoll_create`, `signalfd`, `dup`, `dup2`, `dup3`, `fcntl(F_DUPFD*)`, `accept` | `EMFILE` (65536) / `ENOMEM` from the descriptor table instead of unbounded growth |
| `fcntl` | new: `F_SETPIPE_SZ` (1031; rounded up to a page; `EBUSY` if more is buffered; above the largest size `EPERM` without `MANAGE_GROUPS`), `F_GETPIPE_SZ` (1032) |
| `poll`, `select`, `epoll_wait` | a pipe / Unix socket is writable only with ≥ 4096 bytes of room |
| `epoll_ctl(ADD)` | `ENOMEM` beyond 65536 entries |
| `brk` | growth that is refused leaves the break unchanged (glibc: `ENOMEM`) |
| `mmap` | `ENOMEM`: more than 65530 reserved ranges, or (file mappings, populated at once) a refused page – what the call mapped is taken back. Anonymous mappings stay lazy |
| `munmap` | `ENOMEM` if a range would have to be split beyond 65530 |
| `fork`, `vfork`, `clone` | the child shares the pages until one side writes (Design 12). `EAGAIN`: `pids.max` (explicit or dynamic) of the group or an ancestor; `ENOMEM`: no memory for the tables of the child (nothing stays behind); with `CLONE_NEWNS`/`CLONE_NEWPID` the child gets its own group (`ENOSPC` if no group slot is free) |
| `execve` | `ENOMEM` if the image cannot be loaded (the caller keeps running); `E2BIG` for more than 192 KiB per vector or more than 128 KiB in one string (`MAX_ARG_STRLEN`, as Linux; before 2026-12-21 one string over 4096 bytes gave `EFAULT`, HW-13 part 2); `ENOEXEC` for segment addresses outside the user area |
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

#### The group tree (`/sys/fs/cgroup`)

Directories `system`, `session`, `apps`, `cells`; `mkdir`/`rmdir` below them. Files per group:
`cgroup.procs` (read: pids; write a pid or `0` = self to move), `cgroup.controllers`, `cgroup.events`,
`memory.current`, `memory.peak`, `memory.max` (write bytes, `K`/`M`/`G`, or `max`), `memory.min` (read: the
protected minimum of the dynamic rules), `memory.high` (as `memory.max`), `memory.events` (`high`, `max`, `oom_kill`),
`pids.current`, `pids.peak`, `pids.max` (write a number or `max`), `pids.events`, `cpu.weight` (1–10000, first 100),
`cpu.max` (`<µs>|max [<period µs>]`, first `max 100000`), `cpu.stat` (`usage_usec`, `user_usec`, `system_usec`,
`nr_periods`, `nr_throttled`, `throttled_usec`), `io.stat` (`0:0 rbytes=… wbytes=…`: what the disks read and wrote for the
group and the groups below it, all disks together; empty while there was nothing; `diskstat.rs`, since 2026-12-25), `cgroup.freeze`, `cgroup.kill`, `ultar.wake`
(`docs/architecture/adr-wecken-und-ruhe.md`), `ultar.pids.effective`, `ultar.memory.pressure`.
Not Linux: `memory.max` below the current use → `EBUSY`; no process directly in `/`, `apps`, `cells` → `EBUSY`;
`cpu.max` not on the four branches and not on `/` → `EINVAL`; no `cgroup.subtree_control` (the controllers are always
on), no `memory.low`/`swap`; of the IO files only `io.stat` (nothing bounds the disks of a group: no `io.max`, `io.weight`). A service names the keys in its `[cgroup]` table (`ultar-init.md`), an app
gets them from the launcher (`ultar-launcher.md`).

### Design

Stage 2 of PLAN.md §3.7 ("Gruppen": how much a process may *consume*) and the fix for finding K5
("running out of memory is a kernel panic – a cell without rights halts the whole machine").
Integration notes, changed system calls and test results: the sections above.

Owner's requirement, binding for every rule below: **limits are dynamic where nothing is configured, so that
everything keeps running well – no fixed small caps that break normal programs – but the machine never stops.**

#### 1. What was wrong

* The kernel heap was one fixed block (a quarter of the largest memory region, at most 256 MiB); user pages came
  from the rest. A failed allocation in either pool was `expect("kein Speicher")` or Rust's allocation error –
  a kernel panic.
* Everything a process can make the kernel hold lived in that heap without any bound or owner: file contents
  (every open file is a buffer in the kernel), tmpfs trees, pipe buffers, process tables.
* So one process without any right could stop the machine in four ways (reproduced with
  `tools/kern-test/attacks/ausbruch.c --dos mem|tmpfs|pipe|fork`).

#### 2. One pool of memory

`mem.rs`, `buddy.rs` – **page allocator.** All usable memory of the firmware map is managed by a buddy allocator (blocks of
2^0 … 2^16 pages, merged on free), two zones (below/above 4 GiB: drivers get DMA memory from below first,
processes from above first). A per-page record (4 bytes) holds the state and the owner. In front of the buddy
lists sits a cache of up to 512 single pages, refilled about 32 at a time, so the common case – one page for a process –
costs a few instructions. The refill takes the smallest free blocks first and breaks a block of 32 pages or more only when
no smaller one is left (`Buddy::refill`, 23.12.2026).

**Memory in pieces (OFFEN-PLAN K-5, 23.12.2026).** After 15 to 30 s of `dauerlast.sh` `fork`, `execve` and writes to `/tmp`
failed with `ENOMEM` although 700 MB were free. No limit was reached and nothing was charged twice; two causes together:

* `munmap` gave the pages back but not the page tables, and new mappings always go upwards: a program that maps and unmaps
  kept one page per 2 MiB of address space it had ever used, until it ended. `AddrSpace::prune` now gives back empty page
  tables and directories of the upper user area after `munmap` and `mremap` (this core flushes first, the other cores
  before the page is reused, like any page). The table where the next mapping goes stays. `MADV_DONTNEED` keeps the tables.
* the cache was refilled with a fresh block of 32 pages each time. One such long-lived page kept its block in pieces of
  1, 2, 4, 8 and 16 pages, and these were not used while a larger block was left: 5 900 pages in use broke up all of the
  700 MB. A kernel stack needs 33 pages in one run, a file buffer up to its size.

**A small cell's `clone` failed although 21 MiB were free (OFFEN-PLAN 7.7, cause found 2026-12-24).** The same second cause: a
cell that takes memory in pieces of 1 GiB fills it down to the reserve and gives it back with every refused piece; with the
old refill the 21 MiB it left lay in blocks of at most 16 pages (`freie-bloecke 0 3 1 169 217 0 …`), and the child's
kernel stack, 33 pages in one run, was refused – no limit and no protected minimum was involved. `grenztest dynamik` at
512 MiB shows it with the refill of before 2026-12-23 and passes with the one above (QEMU/KVM).

**Addresses are used again (K-7, 23.12.2026).** `mmap` without a wish only ever went upwards, and the mmap area ends 1 to 2 TiB
above its start (ASLR draws the start): after that much mapping and unmapping in total every `mmap` failed with `ENOMEM` for
the rest of the program's life. At the end of the area the search now starts again at its bottom (`AddrSpace::gap`).

`/proc/ultar/gruppen` shows the pieces: `freie-bloecke` (free blocks of 1, 2, 4 … pages), `abgelehnt` (refused requests by size; the
last one with the free pages at that moment). What is left: the kernel does not move pages, so long runs can still
become scarce when long-lived single pages are spread over all memory; a large file buffer then gets `ENOMEM`.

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

#### 3. Accounting: every byte has an owner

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

#### 4. Refusing instead of panicking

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

#### 5. Groups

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
* **A removed group gives its slot back at once** (2026-12-25), also when it left something. What lies in tables that
  everybody shares – files in memory (a tmpfs, the host's RAM layer), their names, targets of links – goes to the
  parent group (`groups::settle`, `heap/inherit.rs`): the owner in the header of each object, or in the page record of
  a large one, is rewritten in place, nothing is copied. The ancestors counted it all the time, so no sum changes. It
  happens at the end of the `rmdir`, and for a cell's group in the next pass of the scheduler. Only what other
  processes still hold (an open file, a page they map) keeps the slot, until they let go: `/proc/ultar/gruppen` shows
  such groups (`reste`, `reste-liste`). Before, a thousand services or cells that each left one small file in `/tmp`
  used up the table, and nothing that needs a group could start.
* What the kernel keeps for everybody never belonged to the reader: the checked blocks of a verified system partition
  (`verity.rs`, at most 32 MiB and 2 MiB of its hash tree), group descriptors of an ext4, what a driver process
  announces (`svcdev/pci.rs`) are the kernel's. On the G1 the removed groups of 14 services held 13 MiB, each the
  blocks of its own program – a constant amount (21 such groups before and 20 after 20 app starts), but it hid real
  remains.
* `apps` and `cells` cannot take the last 128 free slots (`FOR_SERVICES`): whoever may start cells cannot keep a
  service from getting its group.

**Explicit limits** are exact for everything with policy: `memory.current` never exceeds `memory.max` through
pages or buffers. Small forced objects are charged too; a process whose system call leaves its group above
`memory.max` is ended at the end of that call. `memory.max` below the current use is refused (`EBUSY`): what programs
use the kernel cannot take back, only what passed through (§11). `pids.max`: the fork that would exceed it gets `EAGAIN`.

**Processor time** is divided by the same tree: §10.

#### 6. Dynamic rules (nothing configured)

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

#### 7. Bounds on single objects

* **Pipe / Unix socket**: bounded buffer (64 KiB / 256 KiB per direction). A full buffer blocks the writer or
  gives `EAGAIN`; writes up to 4096 bytes are all-or-nothing; a blocking `write` delivers everything, continuing
  across waits (`Res::Partial`). `poll` reports writable only with ≥ 4096 bytes of room.
* **tmpfs and the host's RAM layer**: quota per tree (`isolation/tmpfs.rs`) counting data + path + 128 bytes per
  entry, reserved when a descriptor grows a file (so the writer gets `ENOSPC` at `write`). File buffers are
  shared between the stored file and descriptors until written (copy on write) – opening a RAM file no longer
  copies it.
* **Descriptors**: 65536 per process (`EMFILE`). **Mappings**: 65530 reserved ranges per address space
  (`ENOMEM`); one `mmap` reserves at most 64 GiB (`MMAP_MAX`), so one mapping per MiB ends at 64 GiB. A page
  fault looks at the range of the last fault first, then the list from its end (the newest range); `mmap`
  without an address skips the list when the place lies above every reserved range (2026-12-11: before, each
  fault searched the list from the front – quadratic in the number of mappings). **epoll**: 65536 entries. **Arguments of `execve`**: 192 KiB per vector, 128 KiB per string (`E2BIG`; `kerntest` checks 8 KiB and 129 KiB).
* **Sockets**: 4096 in all, 512 per group below `apps`/`cells` (`ENFILE`); UDP datagrams waiting on a socket
  ≤ 256 KiB in total; the send queue ≤ 4 MiB; received data that the owner's group gets no memory for is
  dropped (TCP: not acknowledged).
* **ELF loader**: segment addresses and sizes are checked before pages are mapped. (Also closes a hole next to
  K5: a relocatable program with a wrapped segment address could place user pages over the kernel's identity
  map in its own address space.)

#### 8. Why the machine does not stop – and what is left

1. Every path that grows with a size the caller chooses (pages, buffers ≥ one page listed in §4) is refused by
   policy *before* memory is short and reports an error.
2. What is not converted is forced: bounded per call, charged, and served from the kernel reserve, which the
   policy keeps free. If a group is pushed over its limit that way, its process is ended at the end of the call.
3. Before free memory reaches the reserve it passes *critical*: the kernel ends the group that holds the most
   (never `system`), which frees memory synchronously (or at the victim's next kernel entry on another core).
4. The emergency heap covers the moment between.

An allocation can still fail for good only if the emergency heap is exhausted as well, or if a *forced* request
needs a contiguous block that fragmented memory cannot supply (the emergency heap serves it if it fits).
Since 2026-12-24 the lists that grow with the number of entries or processes can be refused as well: the epoll list of a
child, reads of the frame buffer, the listings and texts of `/proc`, the process table itself (`fork` answers `ENOMEM`).
The scheduler and the end of a process walk the table instead of collecting it. Left are metadata blocks of the host's
disks up to 64 KiB (forced on purpose, see "Limits").

#### 9. Cost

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

#### 10. Processor time: `cpu.weight` and `cpu.max` (OFFEN-PLAN 7.7, 2026-12-24)

`groups/share.rs`, `prio.rs`. Real-time threads come first and background threads (nice 10 and more) last, as before;
within the two other classes the scheduler divides the time by the group tree.

* **Weight.** Every group has a clock per class that moves with the time of its threads and of the groups below it,
  the slower the heavier it is (`time × 100 / weight`). Where threads of several groups are ready, the scheduler goes
  down from the root and takes at each level the child whose clock is furthest behind; the threads directly in a group
  stand beside its child groups like one child of weight 100. Within one group, and between groups that stand alike,
  the thread goes first that had a processor longest ago. So the four branches get equal parts of a busy machine, and
  so do two apps – however many threads each of them starts.
* **The clocks compare only who wants a processor at the same time.** At each look the scheduler notes which groups have
  a thread running or ready (`present`); then those that were not there at the look before are placed where the lowest
  of the others stands (`arrive`), or, with nobody else there, where the furthest one stopped. So a group that slept
  has nothing saved up, and one that had the machine for itself owes nothing for it. While one thread runs alone there is no
  look at all; after 50 ms without one everybody is placed anew. And nobody stands further from the others than one
  second of its own processor time: a single thread that cannot use its group's share collects no more than that.
  (Two earlier versions lacked a part of this and gave a group that had computed alone next to nothing for a second
  after another one began; `grenztest anteile` showed it, `share_tests.rs` shows it on the host.)
* **Nobody waits for ever.** Every 16th pick of a core takes the thread that had no processor for the longest time,
  whatever its class and group. Before, that pick could fall on the same thread each time when two threads took turns,
  and a background thread never ran.
* **Bound.** `cpu.max` gives a group so many µs of processor time – of all cores together – in every period. Who used
  it up stands still until the next period; what a thread took beyond it (it runs to its next timer tick) is taken off
  the next periods, so the bound holds on average however many cores there are. The groups below it stand still with
  their clocks and go on by weight. (Until 2026-12-25 each of them was taken for back in every period and lost what it
  was behind: a group of one process beside one of five got a sixth of their common time on four cores in place of a
  quarter; `share_tests.rs` shows it on the host, `grenztest anteile` measures it.) A thread of a group that stands still
  can be ended at once. Not on `/` and the four branches: a bound on `system` could stand in the way of whoever would
  take it off again.
* **Cost.** The scheduler looked at every thread already (which address spaces run elsewhere); the clocks are kept in
  the same pass, all of it in fixed tables under the lock of the process table.

#### 11. `memory.high`, and taking back before refusing (OFFEN-PLAN 7.7, 2026-12-24)

* **`memory.high`** (`groups/high.rs`) slows a group down instead of ending somebody: a thread whose system call or page
  fault needed memory while its group is above the bound waits before it goes on – 64 s × (over ÷ bound)² for each
  256 KiB the group grew, at most 2 s at a time (6 ms at one per cent, 640 ms at ten). Its call is done and has its
  result; a signal does not cut the wait short and is delivered after it, `SIGKILL` ends the thread at once. Any value is
  taken, also below what the group uses. `memory.events` counts it as `high`.
* **Taking back** (`groups/reclaim.rs`, `memfd/clean.rs`): the pages of a large file that is open for reading only and
  that no program has mapped – the disk still holds them – go before a thread is slowed down at `memory.high`, before a
  system call that starts close below a `memory.max` or below the low mark of the machine (§6), before a page fault is
  refused, and before a victim is chosen; before the last one the ext4 metadata cache goes too. Pages are found by the
  group they are charged to. Nothing is taken back while a core works on loan for a driver (`proc/lend.rs`): it holds
  locks of the file system. `/proc/ultar/gruppen`: `zurueckgeholt <bytes> bytes in <times> malen`.
* What a program has mapped, wrote, or keeps in a RAM file is in use and stays. There is no swap.

#### 12. Pages shared after `fork` (OFFEN-PLAN 3.16, 2026-12-24)

`paging/cow.rs`, counted per page in `mem.rs`. The child of `fork` gets tables of its own over the **same** pages. A page
the parent may write loses the right in both and carries bit 53 (`COW`); the first write – a page fault, or the kernel
writing for a system call – gives the writer a page of its own: a copy, or the page itself once nobody else maps it.
Before, `fork` copied every page: a process of 500 MiB took 327 ms (now 1.1 ms, 9.2 ms with KPTI; QEMU/KVM), and Wine with
1.9 GiB got `ENOMEM`.

* **A right that is taken away is gone on every core before somebody relies on it.** `fork` waits for the other cores
  (`rights_gone`) before the child exists, else a thread of the parent on another core would go on writing what the child
  already reads; the old page of a copy is given back only after their flush.
* **Every way to write goes through the same door.** Page faults, `copy_to_user`, signal frames, `clear_tid`, futex words
  and `read` into mapped pages use `writable_page`; `mprotect` gives the right back as `COW` while the page is shared;
  `munmap`, `mremap`, `MADV_DONTNEED` and the end of a process release their share (`release_page`), the last one frees.
* **A futex is named by its address space and address** for private pages, by the place in memory for shared ones. By the
  place alone, two processes that share a page after `fork` woke each other's waiters – and lost the wake-up of their own.
* **Never shared this way:** memory objects, `MAP_SHARED` files, device memory and the frame buffer (no ownership bit): the
  child maps them as the parent does. A page mapped 256 times is copied at once.
* **Who pays.** A shared page stays charged to the group that made it, as on Linux; a copy is charged to the writer. A copy
  that is refused ends the writer (page fault) or its call (`ENOMEM`), never the kernel.

`/proc/ultar/gruppen`: `fork-seiten kopiert <pages> allein <writes that found the page alone again> sofort <pages fork copied at once>`.

## Behaviour and limits

**Shared pages of libraries (16.12.2026).** A private read-only file mapping (`MAP_PRIVATE` without `PROT_WRITE`,
64 KiB or more – a library's code and read-only data) maps the pages of the file's object (`filemap::object_same`)
instead of a copy per process; the object serves only while its bytes equal the file (a replaced file gets a copy
as before; since 2026-12-24 the object belongs to the file, not to its path, and lets go of its private readers when the
file changes: `kernel-ext4.md`). The pages carry `PRIVATE_FILE` (bit 52), are never writable and executable only with `PROT_EXEC`;
`mprotect` with a write right copies them to own pages first (`copy_private_file`). Their memory is charged once,
to the group that filled the object. Before, each WebKit process held its own 118 MiB of `libWPEWebKit` (G1). Belegt:
QEMU `CI-KERN: ALLES OK` (175) and `APPS: ALLES OK` on `offen/2.5d-labor-autologin` e831675; not yet measured on a device.

### Rules for users of this area (launcher, init, kernel code)

* Kernel log lines of this area are codes, not sentences (rule `text` of `ultar-check`): `[mem] oom-kill group|largest-of <path> free=… procs=… used=…`
  and `[mem] oom-end <name> pid=… group=… reason=group-limit|over-share|no-memory|over-limit`.
* A launcher of a cell: `clone(CLONE_NEWNS|CLONE_NEWPID)` as before – the child is in `cells/cell-<pid>`
  automatically. Set limits from outside through that directory, and **drop rights with `~0UL`**, not `0x7f`
  (a launcher that drops the old mask keeps `MANAGE_GROUPS`).
* `ultar-init` (group `system`) should put the surface into `session` and each app into `apps/<id>`
  (`mkdir` + write the pid to `cgroup.procs` before `execve`); where it does not, its children stay in `system`,
  which the dynamic rules never refuse or end.
* Kernel code that holds a table shared by all processes and grows it inside a system call: wrap the growth in
  `heap::kernel(…)`; code that builds a buffer whose size a caller chooses: `mem::try_*` and return the error.
* A refused buffer is an error, never an empty or shortened result: a FAT or ext4 file whose bytes could not be
  read is `EIO` (`ENOMEM` in a call that was refused memory), a directory a change must read is `READ_FAILED`.
* The undo of a change that failed half way, and the rest of a change that can no longer be stopped (the release
  of an inode after its entry is gone), run in `heap::undo(…)`: nothing in it is refused (2026-12-06).

### Limits

* **Processor time**: a thread keeps its core for its slice of 20 ms; a group that is behind is chosen next, it does not
  interrupt. `nice` within a class changes nothing but the class. Per process the kernel also books the time a thread
  waited for a processor (`/proc/<pid>/schedstat` field 2) and gives a taken child's `rusage` in `wait4`
  (2026-12-05, `kernel-process-wakeups.md`).
  IO, network and GPU limits of §3.7: not part of this stage.
* **Not every large allocation is fallible.** Converted are the paths a process drives by a size it chooses
  (design §4) and, since 2026-12-24, the lists that grow with the number of processes or epoll entries (§8). Still
  forced (served from the reserve / emergency heap, a panic only if those are exhausted or
  too fragmented for the block): FAT/ext4 metadata reads up to 64 KiB (one block, a superblock, a group
  descriptor or inode table block – forced on purpose since 2026-12-06, see below).
  Larger FAT/ext4 reads (file data – a program and its dynamic loader too –, whole directories) can be refused. The panic handler itself is unchanged.
* Memory is **not moved** with a process between groups (charged where it was allocated, like Linux).
  `unshare()` of namespaces does not create a group – only `clone` does.
* `memory.max` cannot be set below the current use (`EBUSY`); there is no swap. At an explicit limit the kernel ends the process that faults, not "the largest of the group".
* A file in memory is charged to its writer's group, after that group is removed to the parent group: a program that
  leaves files in `/tmp` uses up its branch, not its own share, once it ended. The quota of the tree bounds it.
* The quota of the host's RAM layer is `T/4` for all hosts' writers together; no per-directory quota.
* Sockets: the per-group share is fixed at 512; socket buffers follow the group's memory rules but have no own
  file in the tree. `SO_SNDBUF`/`SO_RCVBUF` unchanged (ignored).
* A blocked pipe writer wakes on every pipe/network event and looks again (as readers already did).
* The first 256 MiB of RAM stay unmanaged (window for fixed-address programs) – unchanged.
* The dynamic numbers (shares `T/64`, `T/16`, `T/8`, `G/8`, 512 sockets) are first values, not tuned on real
  workloads; they are constants in `groups/policy.rs` / `mem.rs`.
* Not tested in the gate: more than 4 processors; memory above 4 GiB beyond one
  boot with 6 GiB; nested cells (group below the starter's group – code path only); `cgroup2` mounted inside a
  cell; threads (`CLONE_VM`) against `pids.max` (only processes); TCP under memory refusal; ext4 as writable root
  together with the quota. TCP under memory refusal is covered by
  `zuteilfehler.sh` since 2026-12-06 (a segment the receiver had no memory for comes again after the sender's
  retransmission timeout – one segment per timeout, no fast retransmit).
* `selftest::run` on real hardware runs `grenztest`, which fills memory on purpose (minutes on machines
  with much RAM; with more than 64 GiB free it stood until the remote test's deadline before 2026-12-11).

### Giving memory back (`madvise`)

`madvise(MADV_DONTNEED)` and `MADV_FREE` free the own pages of a range that came from an anonymous
reservation (`paging/ranges.rs` `drop_anonymous`); the next access faults in a zeroed page, as on
Linux. Shared pages and private copies of a file stay. Before 16.12.2026 the call returned 0 and did
nothing: JavaScriptCore's allocator gives memory back this way and expects zeros afterwards – YouTube's
page process hung at 100 % in its garbage collection on G1, and the memory never went back to the
system. `kerntest` checks zeros, neighbours and a file copy. Each system call also finds its process
through a per-core hint (`proc::my_index`) instead of a linear search of the process table (G1:
`getpid` 3.6 → 0.23 µs, `clock_gettime` 3.8 → 0.4 µs; there is no vDSO, every clock read is a call).

## Verification

### What the tests cover (`grenztest`, sections `positiv | stuecke | grenzen | anteile | listen | reste | angriffe | dynamik`)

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
* **Shares and bounds** (`anteile`, 2026-12-24): equal weight gives equal time however many processes a group has, 100
  against 300 a quarter and three quarters with no core idle, who computed alone before keeps its part, weight 1 beside
  10000 still runs; `cpu.max` 20 % of a core with more processes than cores, `cpu.stat`, a bound on the group above, a
  stopped group ends at once; `memory.high` 16 MiB slows a program down that takes 40, nobody is refused or ended, a
  slowed call has its result although signals come; nonsense is `EINVAL`; a new group inherits nothing from its slot.
* **Remains** (`reste`, 2026-12-25): a program in a group of its own leaves files of every size (block, chunk and page
  run of the heap), a renamed folder and a link in a tmpfs that outlives it; the group is removed, its slot free at once,
  the parent group counts the files, their content is right, and after deleting them it holds nothing; 1200 groups one
  after the other, each leaving a file; `cells` takes groups until `ENOSPC`, and a service still gets one.
* **Lists** (`listen`): in a group filled up to 64 KiB, beside 24 programs with 100 KB of command line, a process with
  20000 epoll entries makes twelve calls that gather something (`fork`, `epoll_wait`, `poll`, `F_DUPFD`, `/proc` …): each works
  or answers `ENOMEM`, the program goes on, the group stays below its limit, and with room again all of them work. (The 64
  KiB are for the small objects a call leaves behind: those are never refused, and a program whose group they carry over
  its limit is ended, §4.)
* The division of processor time also on the host, under a model of the scheduler with one, two and four processors:
  `cargo test -p ultar-fuzz-kern share` in `tools/fuzz` (`share_tests.rs` around the unchanged `groups/share.rs`).
* `fdtest`, part 9 (`fdtest-warten.c`, the same on Linux): `poll` and `select` with 900 entries, entries switched off, closed
  descriptors, numbers above 1023.
* `grossdatei knapp` (in `ext4-gross.sh`): the pages of a 300 MiB file that was read go before its reader is ended at
  `memory.max`, slowed down at `memory.high`, or refused because the whole machine is short.
* `forktest` (`fork-kopie.sh`, with and without KPTI): both directions, nested children, threads, every system call that
  writes, `mprotect`/`mremap`/`madvise`, shared and file mappings, futex, 300 children, memory short in the copy, and that
  nothing stays charged. `stapeltest`: a call names a part of the stack nobody touched.
* `spawntest`: a chain of 1200 processes that each end with their parent (`PR_SET_PDEATHSIG`). The ends are nested at most 16
  deep (`ENDING_MAX` in `proc.rs`), the rest ends when the scheduler comes to it. Without that bound 600 processes run over
  the 128 KiB of the kernel stack and stop the machine, 400 do not (QEMU/KVM, 25.12.2026): the test takes twice as many.
* At the end: no bad free in the page allocator, the kernel's own memory as at the start.

Machines with much memory (2026-12-11, remote test on the Beelink stood in `grenztest` until its 15-minute
deadline, while `kvm-on-target` with 4 GiB passed): the memory eater of the critical part took one mapping per
MiB and ran into the 65530 reserved ranges at 64 GiB before memory was short – it gave up, nobody was ended, and
the host waited 900 s for the victims. Reproduced in QEMU with a kernel whose `MAX_RANGES` is 1000 (2048 MiB):
the old test stood until its 900-s limit and then reported 5 errors in „Reihenfolge“, the new one passed. Now the eater reserves 32 GiB at a time and touches it MiB by MiB;
the cells of the protection and fair-share parts take pieces of at most a sixteenth of the free memory (halved
after a refusal down to 1 MiB, never growing; the fair-share part runs a second time with a first piece of 1 GiB, see below); the host waits at most 5 minutes and stops 3 s after the eater ended; a
holder that ends instead of reporting is named (it used to leave the host in `read` for good). The hardware self
test writes its log every 10 s while a test program runs (`selftest::tick` from `proc::run_all`), so the last
line of a program that hangs is on the stick.

The reviewer's attacks on a device (2026-12-11, device report HW-5f70e717 E3, „GRENZTEST: 2 Fehler“): `ausbruch`
builds the root of its cell from the folder of the test programs, and that was the fixed path `/bin` – a device has
them under `/boot/efi/bin` and no `/bin` at all. Every `--dos` cell ended with status 9 before its attack began
(„Zelle endete mit Status 0x900“ four times in the device's log): `mem`, `tmpfs` and `fork` passed without having
run, only `pipe` (whose check needs the running writer) failed. Now `ausbruch` takes `/boot/efi/bin` when `/bin` has
no test programs, says `DOS <kind>: FEHLER die Zelle konnte ihre Wurzel nicht aufbauen …` when the root cannot be
built, and `grenztest` has a check of its own per attack (`die Zelle des Angriffs wurde aufgebaut`). The second
error was an artefact of the diagnostics of HW-5: a cell inherited the error count of the test up to then and ended
with it as its status („darin schlug eine Prüfung fehl (Status 1 …)“ without a FEHLER line) – the count starts at 0
in the cell now. QEMU/TCG 2026-12-11: `GRENZTEST: ALLES OK` (512 MiB) with the four new `ok` lines; counter-proof with
a folder that does not exist: 9 errors, each attack named.

Device report HW-7 (`main` 937be42f, 2026-12-12): with the attacks running for the first time on the device (96 GiB,
16 cores), the process flood (`fork`) reached tens of thousands of processes. Afterwards the accounting was exact
(`cells` back, nothing left charged), but free memory was 16 MiB lower and the kernel itself held 256 KiB more
(„Abrechnung: der Kern selbst …“ ± 64 KiB failed). The 256 KiB were the process table: `PROCS` is a
`Vec<Box<Proc>>` and kept the room of 32768 entries (8 bytes each) for good. Now `proc::trim_table` gives the room
back once three quarters of it are unused (above 1024 entries; called after `wait4`/`waitid` took a child, after
orphans were reaped and after `kill_all`): the smaller table is allocated without the table's lock held (no
allocation under `PROCS`), filled under the lock, the old one is dropped after it; refused memory or a busy lock
leave it for the next call. The 16 MiB are blocks of the kernel heap that keep a few live objects each after the
flood – a high-water mark: when the flood loses more than 8 MiB, `grenztest` runs it a second time and only a loss
in that round counts as a leak (line `(zweiter Lauf: frei vorher N KiB, jetzt M KiB – …)`).

Device report HW-8 (`main` 1d3a528d, 2026-12-12): the flood now ends at 8191 processes, and the kernel still held
130 KiB more – the room of 16384 entries: `trim_table` had never shrunk the table. Its calls come with the last reaps
of the flood, when the schedulers of the other 15 cores hold `PROCS` (each walks thousands of entries under it), so
`try_lock` failed, and nothing called it again. Now a call that finds the lock busy or gets no memory leaves a note
(`TRIM_PENDING`), and a core going idle (`proc::idle`, no lock held) does the trim. `/proc/ultar/gruppen`
`prozesstabelle (…)` names the room as its last number; `grenztest` prints that line and `heap …` when the
accounting check fails. The pid namespace of a cell (`isolation/pid.rs`) keeps its number table (16 bytes per
process, charged to the kernel) as long as the namespace lives: it gives the room back as well. Device report HW-9
(`main` 9acec0c0): before `grenztest` began, a removed cell already held 4112 bytes (`reste-liste g5 cell-24 eltern 4
speicher 4112`), so every later "`cells` beim alten Stand, kein Rest" check failed (16 errors). The self test now
prints, after each of its programs, the removed groups that still hold memory (`[test] nach <programm>: entfernte
Gruppen mit Rest …`): on the Beelink it was `zelltest`. Its cells read files of the ext4 root (in QEMU the root is
FAT, hence never there), and the ext4 metadata cache (`ext4.rs`, `meta_blocks`) kept each 4-KiB block it inserted
under the charge of the reader – one block of 4096 bytes plus the 16-byte heap header stayed charged to the cell after
it ended. The cache now inserts under `heap::kernel`; `grenztest` counts the cache (`/proc/ultar/ext4`, `eintraege`,
`bytes`) out of "Kern selbst". The remaining error of that run, the kernel holding 132848 bytes more at the end, was
the list of retired guard-page tables (`paging/guard.rs`, 16 bytes per table): the flood of 8191 processes grew it to
8192 entries = 128 KiB, and it never gave the room back; now it shrinks once mostly empty. Evidence: Beelink,
remote-test kernel, 2026-12-13: `GRENZTEST: ALLES OK` ("Kern selbst: vorher 14621912, jetzt 14624072 Bytes"),
before 16 and then 1 error. The pid number table is now also filled under `heap::kernel` (only the shrinking was). The second round of
the flood lost 16 MiB right after it, and they were back at the next measurement: `grenztest` now waits up to 30 s
for free memory to come back before it calls the loss a leak (a leak never comes back).

The same report had one refused free in the page allocator under KVM with 16 cores (server3, `target-stage1.sh`,
„FEHLER Kern: keine fehlerhafte Freigabe im Seitenverwalter“; green on the commit before, green in CI). The counter
says nothing about where. Now `mem::free_page`, `free_run`, `free_chunk` and `free_slab` carry `#[track_caller]`
and remember the first four refused frees without the heap (kind, source file and line of the caller, address,
pages); `/proc/ultar/gruppen` shows them in the line `fehlfreigaben-orte`, and `grenztest` prints that line and the
count before the test when the check fails (OFFEN-PLAN 3.28).

Device report HW-9 (`main` 9acec0c0, KVM-G1): the line named the place – `fehlfreigaben-orte
seiten:src/paging/guard.rs:83:…+1`, the free of a table of 4-KiB pages after the last guard page of its 2-MiB page
went (`paging/guard.rs`, `free_flushed`). `set_guard` merged any such table whose 512 entries had the same rights
again, also tables split elsewhere: `wx.rs` splits the 2-MiB pages of the kernel image and of `set_page` (the AP
trampoline, firmware regions) with `table_page`, which takes the first tables from a pool inside the kernel image –
never handed out by the page allocator, so its free was refused. A stack whose guard page fell into such a 2-MiB page
made it happen, hence now and then. Since branch `fix/hw9-befunde` a table made for a guard page carries bit 11 in its
directory entry (`GUARD_TABLE`, ignored by the processor there), and only such a table is merged and freed.

`grenztest` is a step of `tools/kern-test/ci.sh` (QEMU) and part of the hardware self test; the attack programs
are in `tools/kern-test/attacks/`. The gate of the stage ran in QEMU (TCG) with up to 4 processors.

### Allocation failure injection (`zuteilfehler`, OFFEN-PLAN P4.5, 2026-12-06)

* **What it does.** The kernel console command `zuteilfehler <n> <seed> <program> [args]` starts the program with
  the mark `Proc.zuteilfehler` (inherited by every child, never set or read by a system call). While a marked
  thread is in a system call (`proc::on_syscall` sets `percpu.zuteilfehler`, the scheduler clears it), about one
  in `n` of the requests that policy may refuse anyway – `mem::alloc_page` and heap requests of a page or more
  inside `heap::fallible` – fails as if the kernel reserve were reached (`Denied::Reserve`), chosen by an
  xorshift sequence from `seed`. Forced requests and page faults are never touched (the kernel promises them).
  After the program the console prints `[zuteilfehler] 1/<n> Saat <seed>: <k> von <m> Anfragen verweigert; frei
  vorher … nachher … Seiten; …; Fehlfreigaben …`.
* **Who can switch it on.** Only the console of the test kernel (cargo feature `konsole`, since 23.12.2026); the shipped
  kernel has neither the console nor the command, no ring-3 code can reach it, and it only makes the marked
  processes' own calls fail.
* **The test** (`tools/kern-test/zuteilfehler.sh`, gate `ZUTEILFEHLER` of `ci.sh`, QEMU TCG 2026-12-06, about 20 s):
  `zuteiltest` (mmap with `MAP_POPULATE`, `mremap`, fork, posix_spawn, execve with 64 KiB of arguments, pipe, Unix
  stream and datagram pairs, UDP and TCP on the loopback, a 256 KiB file, memfd + shared mapping, a thread, epoll
  + eventfd, `/proc` files, `getdents64`, `readv`/`writev`) twice without injection, then with 1/9, 1/4 and 1/2
  refused (325–336 refusals), `sysfuzz` with 1/200, and once more without: every failure was `ENOMEM`
  (`EAGAIN`/`ENOBUFS` where Linux names a shortage so), every success held the right data, no bad free, free
  pages after the last run 4 above the baseline (tolerance 32). Part 2: on an ext4 disk whose directory has 150
  entries (two blocks, so its reading can be refused) 60 rounds of file write, `mkdir`, `rename`, `rmdir`,
  `unlink` with 1/6 refused (553 refusals); afterwards `e2fsck -fn` clean, 150 of 150 entries, nothing left.
  Also run with "3 5", "4 6", "5 7", "8 9", "2 10" for part 2: clean each time.
  On the CI runner (KVM, run 47696793166) the `sysfuzz` step stopped a core with `#GP` at `iretq`: a random
  `rt_sigreturn` returned to an address that is not canonical (fixed in `signal.rs`, see
  `kernel-isolation.md`, fuzzing). The run showed "5 of 7 runs reported", because the batch on the stopped core
  never ended and the console waited for it; the stop line `AUSNAHME im Kern` was not among the texts the test
  looked for. Since then `zuteilfehler.sh` fails on it and on a user fault whose instruction pointer lies outside
  the user half; after the fix three runs `ZUTEILFEHLER: ALLES OK` (QEMU TCG, 2026-12-06, 14–18 s each).
* **Faults it found and that are fixed** (each reproduced before the fix):
  * `fs.rs` `Fat::chain`: a refused buffer, or a FAT sector that could not be read (`Fat::next` returned "end of
    chain"), made a file read as empty or cut short – `execve` reported "kein x86_64-ELF-Programm"/"ELF
    beschädigt" and programs got short files. Now `None` → `EIO` node.
  * `ext4.rs` `read_with`: a refused buffer read as an empty file or directory. The writers decided on that
    listing: `dir_add` replaced the whole directory with its new block, `unlink` removed a non-empty directory,
    `write_file`/`spool_begin`/`symlink`/`mkdir`/`rename_dir`/`link` could add a name twice. Now `None`, and
    the writers use `Ext4::entries` (`READ_FAILED` when the directory cannot be read).
  * `ext4.rs`: a change refused half way (a metadata block read after the inode was taken) left an inode taken
    that no directory names (e2fsck: unattached inode, inode bitmap differences – seen with the old code in
    part 2). Single metadata reads up to 64 KiB are forced now (`ext4::buffer`), `mkdir` gives back what it
    took on every failure after `new_inode`, the release after `dir_remove` and every undo run in `heap::undo`.
  * `syscall.rs` `rename_empty_dir`/`rename_full_dir`: the undo after a failed second step could itself be
    refused, leaving a second directory behind – now in `heap::undo`.
  * `syscall.rs` `continued` (2026-12-11, branch `claude/project-thread-9jjrmd`): a blocking `write`/`sendto` that
    delivered part of its data and waits (`Res::Partial`) keeps the count in `Proc.io_done` until it is
    continued. Some ends of the continued call did not take the count – the copy from the caller refused
    (`get` → `EFAULT`/`ENOMEM`), a terminal that took the rest whole, the descriptor closed meanwhile – so the
    call reported an error or too little, and the left-over count was added to the thread's next write: a
    nonblocking `writev` of `zuteiltest` reported 17600 and 38600 bytes while the pipe got 14600 bytes less,
    and `readv` found "Daten falsch" (CI run 48782268511 on `main` 2bdd3239, reproduced in QEMU with the same
    seeds 11 and 7). Now the dispatcher ends every continued `write`/`sendto` itself: what it delivered plus
    the last part, or what it delivered when the last part failed, and the count is 0 afterwards. QEMU TCG
    2026-12-11: before 2 of 6 ZUTEILTEST verdicts wrong, after `ZUTEILFEHLER: ALLES OK`.

**Written files and the group's room.** A file's bytes are held in kernel memory charged to the writer's group
until the file goes to its disk piece by piece (ext4, `ofile.rs`). A write at the end whose buffer cannot grow
because the group reached its `memory.max` (`ENOMEM`) switches the file to piece-by-piece writing instead of
failing; the pieces are then at most a quarter of the group's room (`groups::room`). Found on G1 17.12.2026:
the Store (cell of 120 MiB) failed downloading the Linux component of 254 MB with „file not readable/writable“;
afterwards the download finished (G1, laboratory image).
A file of 32 MiB or more written at its end while the group has less than 32 MiB left goes to its disk right away (small files stay in memory)
(`ROOM_KEEP`, `syscall.rs::write_file`), not only once the group is full: otherwise the file took the last of the
group and the writer's next read failed with `ENOMEM`. Found on G1 18.12.2026: the Store downloaded the Windows
component (659 MB) in 8-MiB pieces at 2.3–3.3 MB/s and failed joining them with „file not readable/writable“.
Since 2026-12-24 a file of 4 MiB or more that grows goes to its disk as soon as its buffer's next doubling would leave
the group less than 16 MiB (`crowds`, `syscall.rs`), and a run of new blocks is written from where it is (`put_run`,
`ext4.rs`): its copy, up to 32 MiB, was charged without being asked for. Found while the launcher (64 MiB) unpacked a
package of 160 MiB (`tools/kern-test/launcher-e2e.sh`): its group stood at 82 MiB, without the copy still 0.5 MiB below
the limit – a page touched by another thread at that moment could have ended the launcher and with it every app.
The buffer that encrypts a write to `ultar-data` (`crypt.rs`, `buffer`) is charged to the kernel, one at a time and as
large as one transfer. Until 2026-12-23 it was the writer's: `ultar-updated` (`memory.max` 96 MiB) held a 64 MiB piece
of the bundle, was refused 1 to 2 MiB more and got `EIO` (`[ext4] … no memory`): on an encrypted device no update could
be staged. Found by the life cycle test (QEMU 2026-12-23, `tools/kern-test/lebenszyklus.sh`); `ab-test.sh` has plain
data and no group limit and did not see it.

## Open

* OFFEN-PLAN 6.5a – `jobs` in parallel on the device fail with `Platform(Groups)`, cause unknown.
* OFFEN-PLAN 7.7: measured in QEMU/KVM only; IO, network and GPU limits do not exist.
* OFFEN-PLAN 3.28 – a refused free in the page allocator under KVM with 16 cores (HW-7 D1), cause unknown;
  the next run names the caller.
* OFFEN-PLAN P4.5 – allocation failure injection: what is not covered yet (see there).
