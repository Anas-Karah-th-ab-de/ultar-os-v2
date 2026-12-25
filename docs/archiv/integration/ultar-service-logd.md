# ultar-service and ultar-logd – the service runtime and the log service

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-11 · checked against `main` e1545925 (confirmed records and anchors: branch `claude/project-thread-xyrk2o`, remediation plan 5.4, Linux tests 2026-12-10; failed sync and `unkeyed_segment`: `main` 8d7b36cb + branch `claude/project-thread-masay7`, Linux tests 2026-12-11) · Evidence: device (every service of the booted image runs on this runtime; `ulog` was read on the Beelink on 2026-12-05); QEMU (`init-e2e.sh`); Linux (crate tests)

## Purpose

`ultar-service` is the runtime every daemon starts with: stop signals, readiness for the service manager,
hardening (descriptors, umask, limits, kernel rights), the bus session that brings retained topics back after a
broker restart, secrets, and the logging API. `ultar-logd` is the log service: typed records per source, bounded
ring and segments on disk, a hash chain against silent changes, reading over the bus. `ultar-sys` holds the safe
wrappers for the system calls `std` lacks; `ultar-busd` is the broker daemon on the same runtime
(`docs/integration/ultar-bus.md`).

## Structure

| Crate | Path | Content |
|---|---|---|
| `ultar-service` (lib; test helper bin `ultar-service-probe` under `tests/helpers/`) | `system/core/ultar-service` | runtime of every daemon |
| `ultar-sys` (lib) | `system/hal/ultar-sys` | safe wrappers for the system calls `std` lacks |
| `ultar-logd` (lib + bins `ultar-logd`, `ulog`) | `system/services/ultar-logd` | log service |
| `ultar-busd` (bin `ultar-busd`) | `system/core/ultar-busd` | the broker daemon |
| service files + policy | `rootfs/etc/ultar/services/*.toml`, `rootfs/etc/ultar/bus-policy.toml` | `logd`: user 802, `memory.max = 48M`; one log socket per service (`--listen`, `--group`, `--mode`), `--listen-output` for the lines init forwards, `--kernel-log` |

**Why `ultar-busd` is its own crate:** the daemon needs `ultar-service`, and `ultar-service` needs `ultar-bus`
(peer identity, bus session). A binary inside the `ultar-bus` package would make the package depend on itself.

### `ultar-service` – public API

```rust
// main() of a daemon
let runtime = Runtime::start(ServiceSpec { name, hardening, stop_deadline, log })?;   // main thread, first thing
exit::code(runtime.run(|runtime| {          // work on a 2nd thread; main thread reads the signals
    runtime.ready();                        // state Ready, READY to the supervisor, log record
    runtime.lifecycle().wait_stop();        // or wait_change(reloads) -> Wake::{Stop(cause), Reload(n)}
    exit::OK
}))
```

| Module | API |
|---|---|
| `signal` | `MainSource::open()`, `watch(source, &lifecycle, &config)`, `SignalSource` (trait, scripted in tests) |
| `lifecycle` | `Lifecycle::{state, set_ready, request_stop(StopCause), mark_stopped, on_stop, on_reload, reload, wait_for, wait_for_timeout, wait_stop, wait_change}`, `State::{Starting, Ready, Stopping, Stopped}` |
| `ready` | service: `ReadyNotifier::{from_env, notify}`; supervisor: `ready_pipe()`, `ReadyReader::{next_event, until_ready}`, `wait_ready(reader, timeout)`, `READY_FD_ENV` |
| `harden` / `rights` | `Hardening { close_descriptors, keep_descriptors, umask, working_directory, allow_root, no_new_privileges, limits, rights }` (default: all on), `Limits`, `RightSet`, `apply() -> HardeningReport` |
| `peercred` | `KernelCredentials` (`impl ultar_bus::CredentialSource`), `UidMap::{parse, load, into_peer_identity, identify}`, `peer_credentials(&UnixStream)`, `probe()` |
| `session` | `BusSession::{connect, register, publish_retained, remember, remember_raw, client, republished, close}` |
| `secret` | `Secret` (no `Display`, no `Clone`, `Debug` = `Secret(<redacted>)`, wiped on drop), `read_secret_file`, `read_secret_fd`, `constant_time_eq` |
| `socket` | `bind_listener(path, mode)` (replaces only a dead **socket**), `ensure_parent` |
| `log` | `Logger::{start, emit, log, flush, stats}`, `Record::new(level, key).count/.signed/.flag/.word/.id/.id_or_invalid`, `ShortId`, `wire::{encode_frame, decode_body, FrameReader}`, `TokenBucket` |
| `exit` | `OK 0, FAILURE 1, USAGE 2, PANIC 70, HARDENING 71, DEADLINE 72, FORCED 73` |

### `ultar-bus` and daemon additions that belong to the runtime

| Daemon | Changes |
|---|---|
| `ultar-busd` | runtime; `--listen PATH=ID`, `--listen-cred PATH` + `--uid-map`, `--listen-token PATH` + `--token-file`; `--mode/--owner/--group` per listener; `--log-socket`; `--allow-root`; `--policy` with `--allow-all` = usage error; SIGTERM → clients told, sockets removed, exit 0; SIGHUP → policy re-read (faulty file keeps the old one); logs `bus.refused`, `bus.limit_hit`, `bus.slow_consumer_dropped`, `bus.auth_failed`, `bus.protocol_error`; never removes a non-socket |
| `ultar-settingsd` | runtime; SIGTERM/SIGINT flush pending writes, exit 0; `--token-file` / `--token-fd`; `--log-socket`; `--allow-root`; `--policy` + `--allow-all` = error (was: allow-all won silently); `settings.store_report` re-published after broker restart; `usettings --token` → `--token-file` |
| `ultar-devd` | runtime; SIGTERM/SIGINT clean stop, exit 0; **`--policy FILE` or `--allow-all` now required** (not with `--once`); `devices.admin` needed for `switch`, `rollback`, `clear_quarantine`, `shutdown` (refused before decoding, logged as `devd.admin_refused`); `--token-file`/`--token-fd`, `--log-socket`, `--allow-root`; `devices.capabilities` re-published after broker restart |

`ultar-bus` library additions: `BrokerBuilder::{observer, listen_with_access}`, `BrokerObserver`, `BrokerEvent`,
`SocketAccess`, `BusError::NotASocket`, `Client::{generation, wait_reconnected}`, `messages::log`,
`device_service::ADMIN_METHOD`; `Debug` of `ClientOptions` and `TokenIdentity` no longer prints tokens.

Operator lines that stay on standard error: usage/start errors of all daemons, the `--allow-all` warning, the
"listening"/"stopped" lines of busd and the two status lines of devd (a test pins them). Everything that
happens while running goes through the logging API only.

## Behaviour and limits

### Signals – mechanism and why

No C library, no signal handler: `SIGTERM`/`SIGINT`/`SIGHUP` are blocked with `rt_sigprocmask` before any thread
exists and read as data from a `signalfd` (via `ppoll` together with a wake pipe). First stop signal → stop hooks
+ deadline watchdog (default 2.5 s, below the 3 s of `ultar-init`; exit 72); second stop signal → exit 73 at once;
`SIGHUP` → reload hooks.

**`unsafe`:** none in `ultar-service`, `ultar-busd`, `ultar-logd` (all `#![forbid(unsafe_code)]`). The system
calls live in the HAL crate **`system/hal/ultar-sys`** (registered in `tools/check-layers.toml` as an allowed
core → HAL dependency). It uses `rustix` 1.1 (already in the lock, `linux_raw` backend, no C library) wherever that
has a safe function: `getrlimit/setrlimit`, `umask`, `get*id`, `poll`, `set_no_new_privs`. Its one file with
`unsafe`, `src/raw.rs` (every block with `// SAFETY:`), holds what `rustix` cannot do: `rt_sigprocmask` +
`signalfd4` (`rustix` has **no `signalfd`**, `sigprocmask` only in its unsupported `runtime` feature),
`getsockopt(SO_PEERCRED)` (`rustix::net::sockopt::socket_peercred` **panics** on the 4-byte answer of the Ultar
kernel and would build a non-zero pid type from zero – the fail-closed check needs the raw call), the two Ultar
`prctl` right options, and the three functions on inherited descriptor *numbers* (`is_open`, `adopt_fd`,
`close_inherited`; number → descriptor is `unsafe` in `std` and `rustix` alike).

**Kernel finding that shaped the design:** `kernel/ultar-kern/src/signal.rs::send_locked` marks a signal that all
threads block pending on the **first thread of the group only**, and `read`/`poll` on a `signalfd` look at the
calling thread's pending set (`syscall.rs`, `Src::SigFd`). A dedicated signal thread would never see a signal on the
Ultar kernel. The runtime therefore reads on the **main thread** and runs the service's work on a second thread
(a test checks that the main thread sits in `ppoll`). Works unchanged on Linux.

### Readiness contract

The supervisor (`ultar-init`, `docs/integration/ultar-init.md`) creates a pipe, hands the write end to the child as
descriptor `N ≥ 3` and sets `ULTAR_READY_FD=N`. The service writes ASCII lines `READY <pid>`,
`STOPPING`, `STOPPED <code>` (≤ 64 bytes, unknown lines ignored up to 16, then error). End of file before `READY`
= the service died during start. Supervisor side: `wait_ready(reader, timeout) -> (pid, ReadyReader)`.
Without the variable a service simply does not notify. `ultar-settingsd` and `ultar-logd` additionally print one
"ready" line on standard output (as settingsd did before).

### Hardening at start (default ON, each step can only be turned off in the service's own code)

take the declared inherited descriptors (`ServiceSpec::inherited`, type-checked pipe/file, one owner) and close
all others – before the signal descriptor exists (R3-S2) → umask 077 → cwd `/` → refuse root unless declared
(`--allow-root`) → `PR_SET_NO_NEW_PRIVS` → `RLIMIT_CORE 0`, `RLIMIT_NOFILE`, `RLIMIT_NPROC` (no `RLIMIT_AS` any
more, R3-B0: memory is bounded by the group's `memory.max`)
(set and **read back**) → drop every Ultar kernel right the service does not declare (`prctl 0x554c5201`, read back
with `0x554c5200`; the mask is `!keep`, so rights a later kernel adds are dropped too) → panic hook (logs
`service.panic` with the source line, never the message; exit 70).

| Daemon | AS | NOFILE | NPROC | rights |
|---|---|---|---|---|
| busd | – | 1024 | 1024 | none |
| logd | – | 256 | 256 | none |
| settingsd, devd | – | 256 | 128 | none |

Paths given to a daemon must be absolute (cwd is `/`).

### `ultar-logd`

* **Ingestion:** Unix socket, frames `u16 len | body` (`ultar_service::log::wire`, strict decoder, fuzzed). The
  source name is never in a record: it is the identity of the connection (kernel credentials → `--uid-map`, the same
  file format as the bus: `1001 = "system.settingsd"`), or fixed per socket. One reader thread per connection,
  ≤ 128 connections, ≤ 4 per source.
* **Confirmed records (since 2026-12-10, remediation plan 5.4, SECURITY-AUDIT S-06):** a frame of wire version 2 asks
  for a confirmation (`ultar_service::log::confirm`). Only a listener started with `--confirm` answers – on the same
  connection, after the record is chained, synced with `fsync` and in the head file, whatever the fsync rule says: stored
  with position and chain link, or "not stored" (rate limit, full queue, disk error, timeout ≤ 10 s per block read). An
  old or non-confirming listener counts version 2 as malformed and stays silent; the writer gives up after its wait
  (fail closed). Only the helper's socket gets `--confirm` (`rootfs/etc/ultar/services/logd.toml`): every confirmation
  costs a sync, no other service may force one. Anchors outside the device: `ulog head DIR` prints `anchor=SEQ:LINK`;
  `ulog verify DIR --anchor SEQ:LINK` (repeatable) reports `anchor_mismatch` (history rewritten, even by someone with
  the chain key) and `anchor_missing` (cut below the anchor), and only names anchors removed by retention. Tests:
  `tests/confirm.rs` (core, forged and cut history, refused records, the real program with `ulog head` and
  `verify --anchor`).
* **Types instead of convention:** a record is `key` + ≤ 8 fields; keys/field names/words are `&'static str`,
  values are `u64 | i64 | bool | &'static str | ShortId`. `ShortId` = ≤ 32 chars `a-z0-9._:-`, starts with a letter,
  no run of > 6 digits; since R3-W1 keys and words on the wire obey the same digit-run rule. Four `compile_fail` doc tests show that a `String` cannot get in; the decoder enforces the
  same rules on the receiving side. Maximum body 1024 bytes.
* **Rate limit per source:** token bucket (default 200 + 50/s), applied at the socket (a flood never fills the
  shared queue) and again in the core; refused records are counted and announced by one `log.dropped` record
  (`server=N`) when records pass again. The client has its own bucket and marker (`rate`, `buffer`).
* **Bounds:** ring ≤ `ring_records` and ≤ `ring_bytes`; one segment ≤ `segment_bytes`; all segments ≤ `total_bytes`
  (room for a whole segment is made *before* a new one starts); age limit. Head file: 80 bytes.
* **Hash chain:** `link(n) = H(link(n-1) || len || payload)`, segment `seed = H(prev_link || header)`, SHA-256 or
  HMAC-SHA-256 with `--chain-key-file`. **Device key (OFFEN-PLAN 7.8):** the shipped `logd.toml` passes
  `--chain-key-file /data/ultar/log-key/chain.key --chain-key-create`; at the first start the service makes
  the key (`src/chainkey.rs`: 32 bytes from `getrandom`, mode `0600`, user 802, written under a temporary
  name, synced, renamed – never half a key) in a directory of its own (`dirs`, `0700`), apart from the log,
  so an exported or copied log never takes it along; it logs `log.chain_key_created` once. No image ships a
  key; an existing file is never touched, only read and checked (owner, type, no group/other bits). Segments
  written before the key (unkeyed) show up at that start and in `ulog verify` – since 2026-12-11 as their own
  problem `unkeyed_segment` (the first record links without a key), not as `segment_damaged`; still a problem,
  because an unkeyed segment proves nothing. Checking by hand as root (the file belongs to user 802, `--key-file` wants root's own file):
  `ulog verify /data/ultar/log --key-fd 3 3</data/ultar/log-key/chain.key`. `ulog verify DIR [--key-file F]` detects a changed, removed, inserted,
  duplicated or swapped record, a removed middle/last segment, a cut tail (through the authenticated head file),
  a changed header.
* **Disk full / broken:** a failed write is cut back, the store becomes *degraded* (records stay in the ring, are
  counted, `log.persist_failed`), retries every 64 records in a **new segment** whose header declares the gap;
  `verify` reports declared gaps separately from damage. Clients are never blocked: the logging API only appends to
  a bounded queue. **A kernel that fails only the sync** (Ultar keeps a written file in the descriptor until it is
  stored; a full disk shows at `fsync`): when the active segment is closed with records no sync stored, the store
  reads it back and the next segment continues the last record **on the disk** – the lost records become a declared
  gap. Before 2026-12-11 the new header named the in-memory link, and `ulog verify` reported `broken_chain` (device
  report HW-3 G8, on a disk filled by the ext4 leak of HW-3 I2). Test: `tests/disk_full.rs`
  (`MemStorage::set_buffered`, fails without the fix with exactly that `BrokenChain`).
* **Files outside the chain (since 2026-12-11, device report HW-5f70e717 G8):** a file with a segment name need not
  belong to this chain – a segment written before the device had its key, or an empty file a power cut left between
  creating a segment and storing its header (`Scan::is_stranger`: no header, or nothing in it is authentic under the
  key and its header does not continue the segment before it). The chain ends in its **own** newest segment, not in
  the file with the highest number: a start goes on there. Before, `open` took the highest-numbered file for the end
  of the chain; with twelve old segments of higher numbers in the directory every start of the service began a new
  segment whose header named a link of theirs – one `broken_chain` per start (13 on the device), and retention removed
  the chain's own oldest segment at every start to keep 13 MiB that cannot be checked. Now such files are named at
  every start (`log.segment_damaged`) and by `ulog verify` (`unkeyed_segment`, `segment_damaged`) without taking part
  in the chain: `verify` judges the next segment against the last one of the chain before them, so a file that
  replaced a real segment shows as `broken_chain` at the segment after it (it hid that until now). They count towards
  the total size and are removed **before** any segment of the chain when room is needed; an empty one is removed at
  the start; one that carries the name the chain's next segment needs gives way. Breaks that old code wrote into
  headers stay until retention removes those segments. Test: `tests/strangers.rs` (4 tests; all fail without the
  change, the first with exactly the device's `BrokenChain` at the first restart).
* **Reading:** bus service `log` (`ultar_bus::messages::log`): `query {service, min_level, since_ms, until_ms,
  after_seq, limit ≤ 256, wait_ms ≤ 30 s}` (long poll = follow, ≤ 16 waiting readers), `stats`. An identity sees
  records with its own identity as source; the call rule `log.read_all` shows all sources and the kernel's text.
  `ulog query|follow|stats|verify|export`.
* **Kernel log:** separate source `kernel` (`SourceKind::Kernel`), read from `--kernel-log` at start, on `SIGHUP`,
  before an administrator's query, and whenever the kernel says that it wrote a line: `poll` with `POLLPRI` on
  `/proc/ultar/protokoll` (`ultar_service::filewatch::on_change`; the kernel's side in `kernel-process-wakeups.md`).
  Lines are gathered for one second, so a line is in the log after about a second and a kernel that writes without a
  pause wakes the service once a second at most; a machine at rest is not woken. Until 25.12.2026 nothing but a query
  made it read after the start: on the device lines of the second second stood in the log 16 minutes later. What the
  kernel wrote before the service ran is stored whole (up to 1024 lines at once; before, the rate limit of a service
  cut it after 200). Its lines are free text: only for `log.read_all`, and withheld from exports unless
  `--include-kernel-text` (the export's redaction report counts them). Tests: `dienste-e2e.sh` (`journal.rs`: a line
  of the kernel is in the files of the log within seconds, nobody asks), `tests/query_and_fuzz.rs`, `filewatch.rs`.
* **Service without logd:** `Logger` keeps the newest 256 records (bounded by count; ≤ 1026 bytes each), drops the
  oldest, reconnects with back-off 0.1 s … 5 s only while records wait.

### Broker and log service under load (review round 3)

| Finding | Fix |
|---|---|
| R3-B0 | Broker: one **gate thread per listener** accepts and runs every handshake non-blocking (`poll`, `ultar-sys`); threads only after handshake + admission; at most `max_handshakes` (16) per listener in the handshake, more wait in the kernel's listen queue; a thread that cannot start refuses that connection (`LimitExceeded`). No `RLIMIT_AS` in any daemon. |
| R3-B1 | One descriptor per connection (`Arc<UnixStream>` shared by reader, writer, control). Per-listener bound `--max-connections N` (default 64; shipped: 8/8/8, admin 32). `BrokerBuilder::needs()` + `busd` start check (descriptors and threads incl. reserve ≤ 1024) – refused with `LimitsTooSmall`; `service_files_tests.rs` checks the sum against `pids.max` (now 256). |
| R3-K1 (runtime) | `busd` reads every fixed-identity socket back after bind (socket node, mode, owner, group); a mismatch (Ultar kernel today: no node) logs `bus.identity.unenforced` (warn, `listener=N`) – detected, not assumed. Inherited-descriptor option for every secret: `busd --token-fd`, `ultar-logd --chain-key-fd/--bus-token-fd`, `ulog --key-fd/--token-fd`, `usettings --token-fd` (settingsd/devd had `--token-fd`). Kernel side open (kernel agent). |
| R3-L1 | Size eviction carries records of other sources forward (not the largest consumer; within total/8 per source; warn+ first; ≤ half a segment per eviction; field `carried` = original position, original time kept). |
| R3-L3 | Head written before the first segment; segments without head = `head_missing` at `ulog verify` and `log.head_missing` at start; invalid head = `log.head_invalid`. |
| R3-S1 | `SessionOptions::stop`: connect/register end at once on stop; settingsd, devd, logd exit 0. |
| R3-S2 | `adopt_fd`/`close_inherited` no longer public; `ultar_sys::take_inherited` (one-shot) in `Runtime::start`; `Runtime::read_secret(SecretSource, max)`; undeclared/non-pipe/non-file descriptor = start error `service.start.descriptor_refused` (exit 71). |
| R3 guard `a_flooding_source_does_not_starve_another_source` (failed under load, FIX3) | Fair admission to the engine queue (`ultar-logd/src/share.rs`): each source may have at most `IngestLimits::share` (32) records waiting; at its share a source's reader waits on its own connection. Shares of all sources fit the queue (128 × 32 = 4096, compile-time check). Deterministic test `tests/fair_queue.rs` stalls the engine. |
| Same guard on CI (FIX4) | Exact path: the **drop counts** of the flooder (over its rate: 644 579 refused) were reported with one queue entry per read and no share, filling the queue; the victim's record then found it full. Now every ingestion delivery holds a ticket: records and counts in the source's share, rejected peers in one share of their own (beyond it only counted). Queue = 129 × 32 + 256 reserve. Stats per source: `dropped_rate`, `dropped_queue` (`StatsReply` version 2; `ulog stats` prints them). `tests/fair_queue.rs` covers records, counts and rejections with a stalled engine. |

### Limits

- Resource limits on the Ultar kernel: `sys_prlimit` ignores the new value (`kernel/ultar-kern/src/syscall.rs`);
  the limits are reported `Unsupported` in the `HardeningReport` and logged (`service.hardening.unsupported`).
  Memory and tasks are bounded by the group (`memory.max`, `pids.max`) there.
- A blocked signal is pending on the first thread of a group only on the Ultar kernel; handled by design (the main
  thread reads). Whether the kernel has changed this since: unchecked.
* **Chain key:** made on the device at the first start (above). Someone with root on the device (or the disk
  outside it) reads the key as well and can still recompute every link; the key keeps out whoever can only
  change the log files, and anyone who has only a copy of the log. Removing the *oldest* segments looks like
  retention (the report shows the first position).
* **Bus tokens** end up as `String` inside `ultar_bus::ClientOptions` (not wiped); `Secret` wiping is best effort
  (`black_box`), not `mlock`ed.
* `RLIMIT_NPROC` does nothing for root; the cgroup `pids.max` in the service files is the effective bound there.
* `ultar-logd`: the policy (`bus-policy.toml`, who has `log.read_all`) is read at start, on `SIGHUP`, and without a
  signal whenever its file changed – looked at every 2 s (device, inode, size, change time; like the broker looks
  at the launcher's map of apps); a file that does not load or is gone keeps the policy in force
  (`log.policy_reload_failed`). Bus queries return intact records only; a torn tail
  larger than one record is treated as damage (kept, new segment); the rate bucket at the socket restarts when the
  last connection of a source closes (the core's bucket does not).
- `ultar-devd` declares no kernel right (`devd.toml`); whether binding through sysfs needs one on a device:
  unchecked (in QEMU `devd-qemu.sh` binds without).
* Review minors **not** addressed (outside the task): per-identity bus limits for retained topics and service
  names, settingsd second-instance lock and confirmation details, devd index serial number / key revocation.
* Operator messages of `ultar-busd` come from the bus crate's table; `ulog verify` prints problem details as
  identifiers (`problem=broken_chain …`), not as translated sentences.
- Not built for aarch64 (the system call numbers for aarch64 are from the generic table; untested).

## Verification

- `system/core/ultar-service/tests/` (`runtime_process.rs`, `bus_identity_session.rs`, `log_wire_fuzz.rs`),
  `system/services/ultar-logd/tests/` (`bounds.rs`, `tamper.rs`, `disk_full.rs`, `query_and_fuzz.rs`, `daemon.rs`,
  `strangers.rs` (files outside the chain, 2026-12-11), `daemon_reload.rs` (also: key made at the first start and kept, another key does not verify; a changed policy
  file read again without a signal – Linux, 2026-12-05), `daemon_tools.rs`, `fair_queue.rs`, `output.rs`, `service_file.rs`, `review3_logd.rs`), the
  runtime tests of the daemons (`*/tests/runtime*.rs`, `ultar-busd/tests/daemon.rs`). Not run again on 2026-12-05.
- What they cover:
Requested tests and where they are: signals end-to-end with real binaries (`*/tests/runtime*.rs`,
`ultar-busd/tests/daemon.rs`, `ultar-logd/tests/daemon_tools.rs`: SIGTERM → exit 0, socket removed, data flushed;
SIGKILL → restart → recovery) · limits read back (`/proc/<pid>/limits` of busd, logd, settingsd, devd; probe) ·
peer identity mapped / unmapped refused (`ultar-busd/tests/daemon.rs`, `ultar-service/tests/bus_identity_session.rs`)
· rate limit (`bounds.rs`, `log/tests.rs`) · 1e6-record flood inside every bound (`bounds.rs`, 32–52 s in a debug
build) · every single-record change and removal detected, keyed and unkeyed (`tamper.rs`) · disk full (`disk_full.rs`)
· personal data cannot be put into a record (`compile_fail` doc tests in `log/record.rs`) · wire fuzz, fixed seeds
(`log_wire_fuzz.rs`, 250 000 inputs; segment reader 25 000 inputs) · broker restart → retained topics back
(busd killed with SIGKILL; settingsd and devd binaries with an in-process broker).
- Measured when written (release, `opt-level = "s"`, LTO, stripped): `ultar-busd` 487 kB, `ultar-logd` 628 kB,
  `ulog` 466 kB.
- The fuzz of the segment reader found one real gap during development: the segment header's creation time was not
  covered by the chain. Fixed (segment seed), test added.
- QEMU: `tools/kern-test/init-e2e.sh` starts the shipped logd under `ultar-init` on the Ultar kernel and checks that
  it stored init-forwarded output.

## Open

- see `docs/review/OFFENE-BEFUNDE.md` for the small rests of the service reviews (S-…, L-…); OFFEN-PLAN has no own
  line for the log service.
- see OFFEN-PLAN 3.6 – services that run all the time.

## History

- Wave 3: runtime and log service; closed review block B (no daemon handled stop signals, no log service, the
  broker could not identify its peer, retained topics were lost after a broker restart, daemons had no limits).
  `ultar-busd` moved out of the `ultar-bus` package (a binary inside it would have made the package depend on
  itself through `ultar-service`).
- FIX1: system calls into `system/hal/ultar-sys`. FIX2–FIX4: review round 3 (gate thread per listener, fair
  admission in logd, head file).
- The kernel has user ids and `SO_PEERCRED` since; `ultar-init` consumes the readiness pipe and switches users, so
  the service files no longer carry `--allow-root` and sockets are per group.
- 2026-12-05 (OFFEN-PLAN 7.8): the device's own chain key at the first start (`--chain-key-create`), the policy read
  again when its file changed.
- 2026-12-11 (device report HW-3 G8): a sync that failed on a full disk becomes a declared gap, not a broken chain.
- 2026-12-11 (device report HW-5f70e717 G8): files outside the chain are named and left out; a start continues the
  chain's own newest segment; retention removes them first.
