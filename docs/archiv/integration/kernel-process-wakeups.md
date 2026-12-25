# Ultar kernel – process start (vfork/posix_spawn), wake-ups, waiting per object

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-24 · input nodes without the 8-ms look, alarms of a held group (branch `offen/w3-kern`) · before: 2026-12-21 · poll on a bridged Bluetooth controller without the 8-ms look (branch `offen/hw13-geraet-teil2`, device G1) · before: 2026-12-14 · MWAIT in deep C-states (branch `offen/4.5c-npu-takt`, Beelink remote test) · before: 2026-12-13 · free local ports never the device-group ports: `main` 5ba7aa657 (WECKZIEL-NETZ 200/200 runs under KVM on G1) · before: 2026-12-11 · checked against `main` 5f25456e + branch `claude/project-thread-9jjrmd` (console verdict of `weckertest`; the rest against `integration/produktionsreife-1` d2e2224c) · Evidence: device (waiting per object: idle ≈ 97 % over 16 cores, `weckziel`, 2026-12-05); QEMU (`weckertest`, `grenztest` in `ci.sh`; targeted wake IPI, TCP/UDP per socket, console, epoll and `ultar-devd` without its one-second tick: QEMU 2026-12-05, device not measured)

## Purpose

How the Ultar kernel starts processes with `vfork`/`posix_spawn`, when it wakes threads that block on Unix
sockets, signalfd and other objects, and how a killed process ends. It also records the checks that came with
these parts (device tree on bigger machines, whole console lines, device events for `ultar-devd`). The decision
"waiting per object instead of one counter for the whole system" is in
`docs/architecture/adr-warten-je-objekt.md`; this document names what holds today.

## Structure

Kernel (`kernel/ultar-kern/src`): `proc.rs` (`vfork_exec`, wake rules, `end_group`), `waitkey.rs` (the key a
thread waits on), `pipe.rs` (Unix sockets, `shut` flag per direction), `irqwait.rs` and `apic.rs`
(`wake_waiters`, wake IPI). Tests: `kernel/ultar-kern/user/weckertest.c`, `weckziel.c`, `grenztest`.

### Device events for ultar-devd

`ultar_sys::uevent::{UeventSocket, Uevent}`: safe netlink socket (`rustix::net`, feature `net` added; no new crate)
that joins the kernel's event group, waits with a timeout and parses messages (`libudev` re-broadcasts skipped).
ultar-devd waits for its bus endpoint and this socket together in one `poll`, with
no time limit but the next health check (every 10 minutes, `ultar-devd-daemon.md`)
(`Daemon::serve`): the endpoint's requests sit in a channel of the bus client, so the endpoint has a bell
(`ServiceEndpoint::bell`, an eventfd `ultar_sys::Bell`) that the client's reader thread rings after each request it
puts into the inbox and when the slot goes (connection closed, service released). The daemon quiets the bell, takes
every waiting request, then polls; a request after the quiet rings again, so none is missed. When the socket has
events it reads all of them and rescans once. Only when the kernel refuses the socket (or the bell cannot be made)
does it fall back to reading the counter file `/sys/kernel/uevent_seqnum` once a second between requests.

## Behaviour and limits

### vfork/posix_spawn, Unix-socket shutdown, signalfd

| Defect | Cause | Fix |
|---|---|---|
| A `posix_spawn` parent (glibc: `clone(CLONE_VM\|CLONE_VFORK)`, Rust `Command`) waited until the child **ended** | the parent of a vfork waited for the child's end only; `CLONE_VM` was ignored (the child got a copy of the memory), so glibc's report of a failed `execve` (written into the shared memory) was lost too | a `CLONE_VM\|CLONE_VFORK` child shares the parent's address space (`Group.space` is an `Arc`) until `execve` or its end; `execve` releases the waiting parent (`proc::vfork_exec`), the end still does. Without `CLONE_VM` the child gets a copy as before |
| A thread blocked in `read`/`write`/`accept` on an AF_UNIX socket did not wake on `shutdown` from another thread | `shutdown` on Unix sockets returned 0 and did nothing | per direction a `shut` flag on the pipe: `SHUT_RD` → our reads end of file once the buffer is empty, the peer's writes `EPIPE`; `SHUT_WR` → our writes `EPIPE`, the peer reads the rest then 0; `SHUT_RDWR` both; every blocked thread is woken. On a listening socket: it stops listening, a blocked `accept` ends with `EINVAL`, queued connections are closed. `poll`/`epoll`: `POLLIN` at end of file, `POLLRDHUP` when the peer stopped sending, `POLLHUP` when both directions are closed |
| (checked) the peer's `close` | already woke readers (0) and writers (`EPIPE`) | test added |
| signalfd in a threaded process | a signal for the process that every thread blocks is parked at one thread; `read`/`poll` of a signalfd looked only at the calling thread | `read`, `poll`, `select`, `epoll` on a signalfd see the signals pending for any thread of the process (own thread first) |

Effect: ultar-init starts services with `posix_spawn` again (its `gid` workaround and the one in `inittest` are
removed), and busd, logd, settingsd and devd end with code 0 on `SIGTERM` (before: 72, their stop deadline).
`init-e2e.sh` requires `exit <service> … code=0` for all four.

### A killed process that is about to block

**Cause (not vfork):** `end_group` only *marks* a process `killed` when it runs on another core at that moment
(it ends "at the next entry"). The scheduler ends marked processes only when they are `Ready`, and the wake rules
look only at what a process waits for. A process that was marked while on its way into `pause()` (or any wait that
nothing else ends) therefore stayed blocked forever with all its memory: after the process avalanche one child of
the ended cell (≈ 3.5 MB) was left charged to `cells` – the namespace was already gone, nobody killed it again.
`weckertest` reproduces it: SIGKILL right after a child said it is going into `pause()`, 300 rounds – 1 child hung
on the old kernel, 0 now. The race is older than FIX1; heavier load makes it likelier.

**Fix:** the wake rules let every blocked thread with `killed` set go on at once; the scheduler then ends it.
Also: entries of the vfork wait list are dropped when the waiting parent ends (they stayed when a parent was
killed while waiting).

**Tests:** `weckertest` "SIGKILL: ein Kind, das gerade in pause() geht, endet immer (300 Runden)"; `grenztest`
"vfork in einer Zelle": in a cell with `memory.max` 32 MiB, a vfork child killed by SIGKILL before execve, a failed
execve (127), and a vfork child that touches the parent's reserved memory until the limit ends it; the parent
lives on, and afterwards `cells` is back at exactly its old value with no removed group holding anything.

### Waiting per object

Threads in `read`, `accept`, `poll`, `select` and `epoll_wait` wait for the object they wait on (`waitkey.rs`), not
for one counter of the whole system. Measured: QEMU/KVM idle 37.2 % → 99.81 %; on the Beelink (2026-12-05, images
`b9056da5` and `634cfaa4`) idle ≈ 97 % over 16 cores in a 10 s measurement, `weckziel 48 300` and `200 400` passed
(1.2 and 1.4 wake-ups per message).

Since 2026-12-05 also per object:

* **TCP/UDP** – one key per socket (`socket::key(id)`, `Key::of_id` hashes the socket's table number; numbers are
  not reused). `socket.rs` moves it under `SOCKS`, after the change, for: data in the stream buffer, a stored
  datagram, a connection in the listener's backlog (moved at the listener), the connection up (`SynSent`/`SynRcvd`
  → established), an acknowledgement of own data (room to send), the peer's FIN, an accepted RST, a retransmission
  timeout. A segment that changes nothing a waiter sees (a duplicate ACK, a SYN that only makes a half-open entry)
  wakes nobody. `connect`, `accept`, `recv`/`recvfrom`/`read`, `sendto` and `recvmsg` read the key **before** they
  look at the socket (before: after the look, which the shared counter covered). `Key::UNSORTED` is gone.
* **Console** – the console's descriptor notes `Key::CONSOLE` in the poll wait; unread terminal input ends only a
  poll-like wait that watches the console (`waitkey::Seen::covers`; also a wait that fell back to `Key::ANY`).
  `Wait::Input` (a blocking `read` of the console) is unchanged.
* A number without an open descriptor in an epoll/poll list waits on the key of the **own process's** descriptor
  table (`Proc::fd_table_key`, the address of its `Group`), moved by `add_fd` and now also by `dup2`/`dup3`; before,
  one key for all processes (`Key::FD_TABLE`) – every `open` anywhere woke such waits.

Measured in QEMU (TCG, SMP=2, 2026-12-05, before = `integration/produktionsreife-1` d2e2224c): `weckziel netz 48 300`
(48 threads on TCP connections and UDP sockets of their own, one message at a time) 14108 → 316 kernel wake-ups for
300 messages (47.0 → 1.1 per message); `weckziel leerlauf 20 48 100` (48 threads wait in vain on TCP connections, one
more connection gets 100 messages a second) 4356 → 128 wake-ups/s; the machine at rest (`leerlauf 20 0 0`) 1/s
before and after. Still left: the recheck after 1 s (OFFEN-PLAN 3.10).
Since 2026-12-24 `read`, `poll`, `select` and `epoll_wait` on an input node wait for `Key::INPUT_NODES` alone (before: a
look every 8 ms). Core 0 asks PS/2 and USB at every tick, busy or idle (`proc::on_timer`, `socket::poll`), and every queued
event moves the key; a blocking `read` notes the key before it looks. Gate: `tools/kern-test/eingabe-warten.py` (`weckziel eingabe`).
Since 2026-12-21 (HW-13 part 2, branch `offen/hw13-geraet-teil2`) a `poll`/`epoll` on a Bluetooth controller behind a
driver process (`HciFd::bridged`) gets no 8-ms deadline: the bridge moves `waitkey::Key::BLUETOOTH` with every packet
(`svcdev/pci/hci.rs` `wake_readers`). Device G1, 2026-12-21: `ultar-btd` idle 122 → 29 wake-ups/s (`/proc/ultar/rechenzeit`,
120 s and 60 s windows; `poll-geweckt` in `/proc/ultar/gruppen` before: btd first with ~117/s). A controller the kernel
drives itself (no bridge) keeps the 8-ms look (its xHCI is polled).

### Wake IPI (vector 0x42) – who is woken

Until 2026-12-05 `apic::wake_waiters()` sent vector 0x42 to **all** other cores as soon as any other core slept, and
every disk interrupt called it (`irqwait::Line::fired()`); on the Beelink the vector fired 12–16 thousand times a
second when idle. Now there are two targeted paths, and no broadcast is left:

* **Disk interrupt** (`irqwait::Line::fired`): wakes only the cores that halt in `halt_unless` waiting for **this**
  line (`WAIT_LINE[core]` = address of the `Line`), never itself. No lost wake-up: the waiter stores its entry
  (sequentially consistent, a full barrier on x86) before it looks at the completion with `done()`; the device
  writes the completion before its MSI, and the handler reads the entries after a `SeqCst` fence. If the look missed
  the completion, the entry was visible before it and the handler sees it; a wake-up sent between the look and
  `sti; hlt` stays pending and ends the halt at once. A stale entry costs one wake-up for nothing.
* **How a core sleeps** (`nap::halt`, `nap::choose_sleep`, 14.12.2026): with MONITOR/MWAIT that an interrupt ends
  although interrupts are off (CPUID leaf 5 ECX bits 0 and 1) and an APIC timer that runs on (ARAT), an idle core
  sleeps with MWAIT in the deepest C-state leaf 5 names (Arrow Lake H: hint 0x60), watching a cache line of its own
  (`WATCH`; a line other cores write would end every MWAIT at once); otherwise, and while a thread waits for a device
  without interrupt (fast timer), `sti; hlt` as before. MWAIT runs with interrupts off and ECX bit 0, so an interrupt
  that arrived since the last look ends it at once – the same guarantee as `sti; hlt`. Why: in C1 sixteen idle cores
  drew about 40 W and the power limit took the NPU's clock (`intel-npu.md`). `/proc/ultar/zeitplan` counts the deep
  sleeps (`tiefschlaf`); the core line of the start report names the way (`Ruhe MWAIT 0x60` or `Ruhe hlt`).
* **Device event for blocked threads** (`apic::wake_waiters` from `proc::device_wake` – GPU, NPU –, `input.rs`,
  `groups/freeze.rs`, `gen_ixgbe.rs`): wakes **at most one** core sleeping in the scheduler (`proc::nap::device`,
  the same claim of a bit in `NAPPING` as the other wake-ups of `nap`), none when this core is itself in the
  scheduler's `hlt` (an interrupt handler there returns to the scheduler and looks itself). The woken core runs the
  wake pass; further ready threads of other address spaces get a core from `nap::picked`. No lost wake-up: the event
  is counted (`DEV_GEN`, locked add) before `NAPPING` is read; a sleeper sets its `NAPPING` bit before it compares
  `DEV_GEN` with what its last look saw (`DEV_SEEN`) – both `SeqCst`, so one of them sees the other. Cores waiting
  for a disk are not woken for these events.
* Counters in `/proc/ultar/zeitplan`: `weck_ipi` (all wake-ups sent to single cores), `leitung_geweckt` (disk
  lines), `geraet_geweckt` / `geraet_ohne` (device events that woke a core / woke none). `apic::IDLE` only feeds the
  idle time of `/proc/stat` now.

### Every core busy (OFFEN-PLAN K-8, 2026-12-23)

Who sleeps until a point in time, or waits for something that happened meanwhile, becomes ready in a wake pass
(`proc::wake`). Only the scheduler ran one. With a busy thread on every core and nobody ready, the time slice ended without
a change of threads, no core came through the scheduler, and every sleeper of the machine slept on until one of the busy
threads blocked. The time slice (`proc::on_timer`, every 20 ms per core) now runs the wake pass and the due interval timers
before it asks whether somebody is ready. Test: `weckertest`, "Kerne rechnen" (as many busy processes as cores; `nanosleep`,
`poll` with a limit, `setitimer` of a busy process).

### Console lines and the hot-plug harness

- Kernel lines were written in pieces, each under the console lock: `kprintln!` wrote the formatted parts and the
  line end separately, so lines of several cores interleaved (seen on the Beelink as mixed `[mem]` lines), and an
  interrupt on the same core could print into a line (the lock is re-entrant per core). Now a formatted message
  and its line end are one write under the lock, and interrupts are off while the lock is held. `weckertest`
  checks it: 4 processes on 4 cores make 160 `[exec]` lines at once; all must be whole in the kernel log (the old
  code gave 38 torn lines of 160). Lines are found by the file name, not the whole path (the kernel prints the
  path as the caller's view names it); with none found the test prints the log size, the number of `[exec]` lines
  and the first one, or why `/proc/ultar/protokoll` could not be read (Beelink 10.12.2026: "0 lines" with the lines
  in the log – cause not yet known, the next device run names it). The check itself is unchanged (≥ 40, none torn).
  Since 2026-12-11 the verdict line itself carries the numbers – lines found and torn, `[exec]` lines and bytes
  of the log read, children that got `ENOEXEC`, the time of the 160 attempts, takeovers of the output lock –
  because the device run of `main` e65fb01f failed again and its diagnostic lines were not in the kept log. A core
  that waited about 200 million spins for the output lock takes it over (an escape for a lock whose holder
  died); then two cores write at once and lines can tear. That used to leave no trace; the next kernel line now
  says `[konsole] output lock taken over after a long wait (N times since boot)`, and the test counts those
  lines (QEMU/TCG 2026-12-11: 160 found, 0 torn, 266 ms, 0 takeovers).
- A listening Unix socket renamed into place (how `ultar-tor` makes its sockets) became an empty regular file
  and its listener stayed under the old name. `rename` now moves a socket node with its listener
  (`syscall.rs` `rename_socket`); `weckertest` checks it (QEMU 10.12.2026: 1 failure without, none with).
- A byte for the serial line was dropped after ~100 000 status reads when the emulator held the transmitter; the
  wait is 20× longer now.
- `geraete-hotplug.py` stopped QEMU 5 s after the start of the verdict line, whether the line had arrived or not.
  It now waits for the complete line and the next prompt (30 s each) and writes `[harness] QEMU ended by itself
  with code …` when the emulator ended on its own.

### Limits

- A vfork child shares the parent's memory map bookkeeping only through the address space; `brk`/`mmap` calls of
  the child before `execve` (not done by posix_spawn) are not reflected in the parent's counters.
- `ultar-devd` still wakes once a second when the kernel refuses its event socket (counter file fallback).
- The parent hears of the end of a process (`SIGCHLD`, `wait4`, `waitid`) when its written files, its locks and the
  descriptors it had on their way are closed (`Proc::ended`, `proc::bury`; since 2026-12-25): a lock file is free, a file
  complete when `waitpid` returns. Before, a scheduler closed them some time after: with 16 cores the next program found
  the lock of the dead one now and then (`spawntest`, 2000 rounds).
- The time a thread waits for a processor is booked from the moment it becomes ready (woken, preempted, created;
  `Proc::make_ready` sets `ready_at`) until the scheduler takes it (`Acct::delay`, `/proc/<pid>/schedstat` field 2);
  `wait4` gives the taken child's `rusage` (times, `ru_maxrss` – the most resident memory seen when a thread left a
  processor and at the end –, context switches). A change of `p.state` to ready that does not go through
  `make_ready` is not counted (all present ones do).

### Files the kernel makes, and its log

Files below `/proc`, `/sys` and the tree of the groups are made when somebody asks (`ofile/made.rs`). Since 2026-12-25 every
`open` has bytes of its own moment, and a read from the start (`lseek` to 0, `pread` at 0) makes them anew, as on Linux –
`top`, `vmstat` and `free` keep `/proc/stat` and `/proc/meminfo` open and read them from the start every second.
`/proc/self` is whoever opened the file, also when a child reads the descriptor. Before, all opens of such a file shared
the bytes of whoever had it open first, as stored files do, and they never changed: two programs that read
`/proc/self/status` at the same time both got the first one's – also a cell that of another.

The kernel's log can be waited for: `poll` (`select`, `epoll`) with `POLLPRI` on `/proc/ultar/protokoll` ends when a line
was written since the file was opened or last read from the start (`Key::LOG`, moved by `klog::record` at every line end;
counted as `protokoll` in `/proc/ultar/gruppen`). `ultar-logd` waits that way (`ultar-service-logd.md`).

Test: `fdtest`, part 11 (`user/fdtest-gemacht.c`; everything but the log also runs on Linux and gives the same answers).

## Verification

### Tests

`user/weckertest.c` (21 checks, `WECKERTEST: ALLES OK`; in `ci.sh`, the hardware self test and the stage-1 verdict):
posix_spawn returns while the child sleeps, failed execve → `ENOENT`, vfork shares memory, vfork+execve releases the
parent; shutdown RD/RDWR/WR and peer close wake readers (0) and writers (`EPIPE`); poll/epoll readiness; accept ends
at shutdown (`EINVAL`); signalfd read by a second thread, poll in the main thread. `ultar-sys`: message parsing and
socket open. `ultar-init` process test: waits for the launcher's move into its group (posix_spawn returns earlier).

`weckziel netz` (WECKZIEL-NETZ): until 2026-12-13 one run in about 40 failed – one UDP reader heard nothing at all.
Its socket had drawn 47800 or 47801 as its free local port; while the device group (`verbund`) is off, the kernel
drops every segment and datagram from or to those ports. `socket::give_port` skipped them;
afterwards 200 of 200 runs `ALLES OK` (G1, KVM, SMP 8). Since 2026-12-24 the older device group is gone from the kernel;
`give_port` skips the ports a firewall rule opens (`firewall::vergeben`: 47810, the mesh, lies in the range). The hang of thread 0 at the computing writer that the GitHub
runners show (commit 694dd74c2) is a different finding.

### Device tree check on bigger machines

The failing check "Register: /sys/kernel/ultar/drivers nennt jeden Treiber" assumed QEMU's machine (a virtio-blk
device bound to `virtio-blk`); on the Beelink no virtio device exists, so its line ends in `-`. No truncation: every
generated file of the device tree is built whole for each `open` and read at any offset (checked). The check now
compares every driver directory with its line (exactly the linked devices, or `-`) on any machine; a new check
reads every table of `/sys/kernel/ultar` and `uevent_seqnum` in 7-byte pieces and compares with one large read;
the test's own readers no longer stop at a fixed buffer. `ci.sh` has an extra boot with 57 extra PCI functions
(seven multifunction slots, one behind a PCIe root port) and four USB devices and requires the device table to be
larger than a page (4.6 KiB). That boot runs QEMU's vCPUs on one host thread: with one thread per vCPU, QEMU 8.2
itself crashed (SIGSEGV, exit 139) in about one of three boots at SMP=4 during the guest's PCI scan.

Targeted wake IPI (2026-12-05, branch `offen/3.11-weck-ipi`, QEMU TCG): boot from NVMe with SMP=2 – `kerntest`
(`Ergebnis: ALLES OK`), `weckertest`, `spawntest`, `schlaftest` all `ALLES OK`, `fadentest` ran; `zeitplan` after
19 s: `weck_ipi 550` (540 for events, 1 device event). A 300 MiB `grossdatei write` onto an ext4 on NVMe: `GROSSDATEI:
GESCHRIEBEN`, 6161 NVMe interrupts, 0 completions without one (no wake-up lost), `weck_ipi 2` in 14 s. The cross-core
line wake (`leitung_geweckt`) stayed 0 in QEMU – the waiters ran on the core the interrupt is bound to; it is only
exercised on a machine where they do not. `mehrkern.sh` (SMP=4) fails its speed-up check under TCG both on this
branch (x1.66) and on `main` ddef2a80 (x0.58); `SCHLAFTEST: ALLES OK` on both. The rate on the Beelink is not
measured yet (3.11).

TCP/UDP per socket, console, epoll, `ultar-devd`, CPU waiting time (2026-12-05, QEMU TCG, SMP=2 unless noted):
the `ci.sh` kernel boot with `kerntest`, `zelltest`, `rechtetest`, `geraetetest`, `weckertest`, `spawntest`,
`fenstertest`, `avxtest`, `schutztest`, `fdtest`, `filtertest`, `weckziel 48 300` and the new `weckziel netz 48 300`
(verdict `WECKZIEL-NETZ: ALLES OK`; on the old kernel it fails with 47.0 wake-ups per message) all `ALLES OK`;
`weckziel.sh` (`48 300`, `200 400`, `netz 48 300`: 1.0, 1.2, 1.0 per message), `netz-e2e.sh` (virtio, e1000e,
vmxnet3), `zell-netz-e2e.sh` ok; `schlaftest` (SMP=2 and 4) with its new part: 8 computing children, all with
waiting time in `schedstat`, `wait4` utime 94–116 ms and `ru_maxrss` 5344 KiB. Linux: `cargo test -p ultar-devd`
(new: the serving thread wakes at most once in 4 s of quiet – 4 times with the one-second tick – and a netlink
device event leads to a new reading at once), `cargo test -p ultar-bus` (the bell rings for a request and for the end), `cargo test -p ultar-sys`.
`mehrkern.sh` needs KVM: under TCG its scaling and `getrusage` checks fail on the old kernel as well (x2.16,
4.69 s against 3.05 s expected) – not counted as a result of these changes; its `schlaftest` part passed.

`weckertest`, `weckziel` and `grenztest` run in `tools/kern-test/ci.sh` (QEMU). On the Beelink `weckziel` passed
twice on 2026-12-05 (`docs/STAND.md`); a run of `weckertest` on the device is not recorded.

## Open

* OFFEN-PLAN 3.10 – waiting per object, rest: input-node deadline and recheck; measuring the 2026-12-05 changes on the device.
* OFFEN-PLAN 3.11 – measure the wake IPI rate on the device.
