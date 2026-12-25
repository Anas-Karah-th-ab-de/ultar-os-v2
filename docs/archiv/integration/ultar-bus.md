# ultar-bus – the system bus (library, contracts, broker)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (`launcher.pick_place`, `asking_ttl`, branch `offen/prod-datei`, Linux tests) · 2026-12-11 · checked against `main` 1b79a82d (`launcher.file_receive` with its folder; the rest against 4eee87dd; broker budget 4096 descriptors: `main` 8d7b36cb + branch `claude/project-thread-masay7`, QEMU `dienste-e2e.sh` 2026-12-11) · Evidence: device (descriptor passing `fd_pass` 5 of 5 on the Beelink, 2026-12-05; the broker runs in the booted image); Linux (crate tests)

## Purpose

The one way programs of the system talk to each other: typed, versioned calls and topics over Unix sockets, routed
by the broker `ultar-busd`, with a default-deny policy per identity. It replaces state files in `/run` and polling.
A call or its answer may carry open file descriptors, which is how files reach apps without file areas.

## Structure

Crate `system/core/ultar-bus` (version 0.9.0; library with wire format, client, broker and all contracts) and the
daemon crate `system/core/ultar-busd` (arguments, shipped policy, app identities, descriptor budget).

| Part | File(s) |
|---|---|
| Wire format (preamble, u32-LE frames, `Envelope`, `Kind`) | `src/wire.rs` |
| Errors (`BusError`, wire-level `ErrorCode`) | `src/error.rs` |
| Names and patterns (`devices.*`, `*`) | `src/topic.rs` |
| Identities + `PeerIdentity` trait and 3 implementations | `src/identity.rs` |
| `Policy` / `Rule` (default deny) + TOML-subset reader | `src/policy.rs`, `src/policy_text.rs` |
| Typed layer `Message` / `Topic` / `Call`, `Text` (i18n key + args) | `src/message.rs` |
| Contracts | `src/messages/` (63 files, one per service or topic group) |
| Launcher contract | `src/messages/launcher.rs`, `launcher_files.rs` – documented in [ultar-launcher.md](ultar-launcher.md) |
| Broker | `src/broker/` (`mod.rs`, `conn.rs`, `route.rs`, `state.rs`, `gate.rs`, `observe.rs`, `wake.rs`) |
| Client | `src/client/` (`mod.rs`, `link.rs`, `subscription.rs`, `service.rs`, `kept.rs`) |
| Frames with descriptors | `src/fds.rs` |
| Daemon `ultar-busd` | `system/core/ultar-busd/src/` (`main.rs`, `args.rs`, `apps.rs`, `budget.rs`, `enforce.rs`, `tokens.rs`); message table ar/en/de in `ultar-bus/src/msg.rs` |
| Shipped policy | `rootfs/etc/ultar/bus-policy.toml`; the rules of apps with a manifest are made by `tools/bus-regeln.py` ([ultar-launcher.md](ultar-launcher.md), "Bus identity per app") |

Dependencies: `serde` (derive), `postcard` (`alloc` only; pulls `cobs` → `thiserror`, all pure Rust). Dev only: `toml`.
No tokio, no libc, no `unsafe` (`#![forbid(unsafe_code)]`). Static build verified:

### Public API (summary)

```rust
// Broker
Broker::builder(policy).config(BrokerConfig{..}).listen(path, Arc<dyn PeerIdentity>)
      .listen_with_mode(path, auth, 0o600).start() -> Result<Broker, BusError>
broker.stats() -> BrokerStats   broker.set_policy(Policy)   broker.paths()   broker.shutdown() / Drop

// Client (Clone; one connection, one reader thread)
Client::connect(path, ClientOptions::named("devd")) -> Result<Client, BusError>
client.call(&settings::Get{..}, timeout) -> Result<GetReply, BusError>            // typed, versioned
client.request::<T, R>(service, method, &T, timeout) -> Result<R, BusError>       // untyped (version 0)
client.publish(&PowerState{..})            // confirmed; retained if T::RETAINED
client.publish_unconfirmed(&msg)           // fire and forget
client.publish_raw(topic, version, retain, bytes, confirm)
client.subscribe::<PowerState>() -> TypedSubscription<T>   // recv / recv_timeout / try_recv / into_raw
client.subscribe_pattern("devices.*") -> Subscription      // yields RawEvent{topic,version,retained,payload}
client.register("settings") -> ServiceEndpoint             // recv / recv_timeout / try_recv / run(handler)
IncomingRequest: method() caller() version() payload() decode::<C>() decode_raw::<T>()
                 reply(&R) reply_raw(&T) fail(ErrorCode) respond::<C>(|call| -> Result<C::Reply, ErrorCode>)
client.identity() is_connected() wait_connected(timeout) close()

// Contracts
trait Message { const VERSION: u16 }
trait Topic: Message { const TOPIC: &str; const RETAINED: bool = false }
trait Call: Message { const SERVICE: &str; const METHOD: &str; type Reply: Message }
```

#### How a service uses it (example: notification service)

```rust
let bus = Client::connect(socket, ClientOptions::named("notifyd"))?;
let inbox = bus.register(notify::Post::SERVICE)?;
inbox.run(|request| {
    let _ = request.respond::<notify::Post>(|post| {
        let id = store(&post);
        let _ = bus.publish(&notify::Posted { id, timestamp_ms: now(), post });
        Ok(notify::PostReply { id })
    });
});
```
Shell: `let posted = bus.subscribe::<notify::Posted>()?; loop { let n = posted.recv()?; … }` – blocks, no polling.
App: `bus.call(&notify::Post{..}, Duration::from_secs(2))?`.

### Policy file (TOML)

```toml
[[rule]]
identity  = "system.settingsd"        # exact, "app.*" or "*"
register  = ["settings"]
publish   = ["settings.changed"]
subscribe = ["devices.*"]
call      = ["notify.post"]           # service.method, "service.*", "*"
pass_fd   = ["files.import"]          # calls that may carry open descriptors (see below)
```
`Policy::from_toml_str` / `Policy::load` use a built-in reader for exactly this subset (no `toml` runtime dependency).
`Policy`/`Rule` also derive serde, so `toml::from_str::<Policy>` works too; a test proves both agree.

### Authentication

Peer credentials are behind traits (`src/identity.rs`):
- `FixedIdentity` – one identity per listening socket; the kernel enforces access through the socket file's
  owner/mode or by mounting only that socket into an app cell. Usable today, used by `ultar-busd --listen PATH=IDENTITY`.
- `TokenIdentity` – secret in the handshake (token file readable only by the program's user).
- `CredentialIdentity<S: CredentialSource>` – uid → identity. The real source (`SO_PEERCRED`) is
  `KernelCredentials` in `system/core/ultar-service/src/peercred.rs`; `StaticCredentials` is for tests.
- `AppIdentity` (`ultar-busd/src/apps.rs`) – the identity of an app in its cell.

### Contract conventions

1. `shell.mode` is **retained** (late-starting apps need it), like capabilities and power.
2. Notification body is `Body::{Empty, Localized(Text), Verbatim(String)}` – `Verbatim` only for content written
   by people (SMS/chat text). Titles and all interface text are `Text { key, args }`.
3. Contract struct names: `notify::{Post, PostReply, Posted, Urgency, Category}`, `settings::{Get, GetReply, Set,
   SetReply, Changed, SettingValue}`, `devices::{Capabilities, Capability, Availability, DriverState, DriverPhase}`,
   `power::{PowerState, PowerSource, PowerProfile, ThermalLevel}`, `shell::{ShellMode, Mode}`. All `VERSION = 1`.
   Later contracts carry their own version, e.g. `net.state` (`NetState`) has `VERSION = 3`.
4. `ultar-busd` needs `--policy FILE` or explicit `--allow-all`; without either it refuses to start.

## Behaviour and limits

- **Wire:** `"UBUS" | version u16 LE | 0u16` once per direction, then `u32 LE length | postcard(Envelope)`.
  `Envelope { kind, id, target, method, version, flags, origin, payload }`, kinds
  `Hello, Welcome, Register, Unregister, Request, Response, Event, Subscribe, Unsubscribe, Error`.
  Max frame 1 MiB by default (`BrokerConfig::max_frame`), enforced on both sides. `PROTOCOL_VERSION = 1`.
- **Order:** all routing runs under one lock → every subscriber sees the events of a topic in the same order.
- **Retained:** last value per topic is replayed to a *new subscription only* (flag `RawEvent::retained`), also after a reconnect.
- **Retained with its sender** (2026-12-24, `Topic::WITH_SENDER`, wire flag `0b100`): a value that says how things are only as
  long as its sender lives (`shell.windows`, `audio.streams`). When the sender's connection ends the broker drops the value
  and tells every subscriber: the subscription yields `BusError::SenderGone(topic)`, and a new subscriber gets nothing. A
  service that keeps topics by hand uses `publish_kept`.
- **Backpressure:** each connection has a bounded queue (`queue_capacity`, default 1024 frames). An overflowing
  subscriber is dropped with `Error(SlowConsumer)` as last frame; the broker and other clients never block.
  A full *service* queue is not dropped – the caller gets `ServiceBusy`. Client side: full local buffer
  (`ClientOptions::buffer`, default 256) → next `recv` returns `BusError::Lagged(n)` once, then continues.
- **Requests:** broker re-numbers forwarded requests and only accepts the answer from the connection that owns
  the service; `origin` = authenticated caller identity (`IncomingRequest::caller()`).
  Typed failures: `PermissionDenied, UnknownService, UnknownMethod, ServiceBusy, ServiceGone, NoReply,
  VersionMismatch, BadPayload, Service(u32)`; local: `Timeout, NotConnected, Closed`.
- **Permissions:** default deny. Permission is checked before existence (denied callers learn nothing).
  A subscription pattern must be fully covered by a `subscribe` rule. Call rules are written `service.method`.
- **Reconnect:** exponential back-off (50 ms … 2 s), services and subscriptions are re-announced with their old ids;
  a re-announcement the broker refuses ends that subscription (`Remote(PermissionDenied)`, then `Closed`) / endpoint.
  Version mismatch or failed authentication stop the client for good.
- **Idle:** blocking I/O only, no timers. Measured in `tests/idle.rs`: 0 context switches in 1.5 s over all bus threads.
- **Threads:** broker = 1 acceptor per socket + 2 per connection (128/256 KiB stacks); client = 1 reader.

### Open descriptors with a call or its answer

A request and its answer may each carry up to 4 open descriptors (`wire::MAX_FDS`). The owner of a file opens
it and hands the open file over; the receiver needs no access to the path. This is what apps without file
areas need from the file picker (`docs/OFFEN-PLAN.md` 9.2) and what the device group needs for files (6.1) –
both use it through the launcher ("Who uses it" below).

- **API:** `Client::request_with_fds` / `call_with_fds` (send `&[BorrowedFd]`, get the reply and a
  `Vec<OwnedFd>` back); in a service `IncomingRequest::fds` / `take_fds` and `reply_with_fds` /
  `reply_raw_with_fds`. Sent descriptors stay open in the sender. Received ones are close-on-exec and owned:
  what nobody takes is closed (the descriptors of an answer to a plain `call`/`request`, of a request that is
  dropped).
- **Wire:** the descriptors travel beside the first byte of the frame (`SCM_RIGHTS`); the envelope announces
  their number in three bits of `flags` (`FLAG_FD_COUNT`). The protocol version stays 1, and a frame without
  descriptors is byte for byte what it was. A peer that reads with plain `read` still gets every frame; the
  kernel drops the descriptors (tested).
- **Right:** rule key `pass_fd = ["service.method", …]`, default deny, separate from `call`. The *sender of
  the descriptors* needs it: the caller for the request, the service for the answer. Without it the caller
  gets `PermissionDenied`, the other side sees nothing, and the broker closes the descriptors.
  `Policy::allow_all()` (development only) includes it.
- **Broker:** passes descriptors on only with a permitted request or answer and closes its own copies after
  sending. Closed without being passed on: no right, unknown service, receiver's queue full or gone, an answer
  nobody waits for, a call that waited for a service that did not come. More than 4, an announcement that does
  not match what arrived, or a descriptor on anything but a request or answer (events) ends that connection
  (`LimitExceeded`, `Malformed`, `ProtocolViolation`).
- **Bounds:** 4 per message; at most 16 wait in the queue of one connection (beyond: `ServiceBusy` for a
  request, and an answer drops its caller as a slow consumer, as a full queue does); at most 32 are held by
  calls that wait for a service being woken.
- **Where:** `src/fds.rs` (frames with descriptors), `ultar-sys::fdpass` (`sendmsg`/`recvmsg` through
  `rustix`, no `unsafe`), `broker/route.rs`, `broker/state.rs`.

#### Who uses it

One service passes descriptors, and only with answers: the launcher, the one service that reaches the
person's file areas (`ultar-launcher/src/handover.rs`, contract `messages/launcher_files.rs`).

| Answer | Who may call | What the descriptor is |
|---|---|---|
| `launcher.file_send` | `system.mesh` (also needs the pseudo method `launcher.files`) | the one regular file of an area the person chose to send, `O_RDONLY` – only against a ticket (`launcher.file_ticket`: `app.files`; `launcher.pick_ticket`: `system.agentd`; neither carries a descriptor), good once |
| `launcher.file_receive` (ended by `file_keep`, no descriptor) | `system.mesh` (same) | a new hidden part file in the downloads, `O_WRONLY`; named only when whole, never replacing, in the folder of the person's areas the person chose (`folder`, version 2; `mesh.set_inbox`) or in the downloads |
| `launcher.pick` | `app.editor`, `app.doc`, `app.sheet`, `app.pdf`, `app.media`, `app.browser` | the file the person chose in the Files window: `O_RDONLY`; to edit (`Purpose::Edit`) that same existing file `O_RDWR` (`O_RDONLY` where nothing can be written); or for "save as" a file just made (`O_CREAT \| O_EXCL`), `O_WRONLY` |
| `launcher.save_begin` | `app.editor`, `app.doc`, `app.sheet`, `app.pdf` | a new hidden copy beside a file the person chose for the caller, `O_WRONLY`; `launcher.save_end` moves it onto the file |

Shipped rule: `system.launcher` has `pass_fd = ["launcher.file_send", "launcher.file_receive",
"launcher.pick", "launcher.save_begin"]` (test `ultar-busd` `policy_tests.rs`,
`open_files_come_from_the_launcher_alone_and_only_with_four_answers`). Six apps pass a
descriptor **in**, to the launcher only and only as the proof of which file they mean (or, for `file_offer`, as a
sealed draft in memory of what they have not saved):
`pass_fd = ["launcher.file_offer", "launcher.file_discard", "launcher.save_begin"]` for `app.editor`,
`app.doc`, `app.sheet`, `app.pdf`, and since 2026-12-25 `["launcher.file_offer"]` for `app.media` and
`app.office-suite`, which only show files and save by path (test
`an_app_proves_its_file_by_descriptor_and_only_the_shell_and_the_helper_let_it_go`;
[file-picker.md](file-picker.md), last section). Nobody else has any `pass_fd`.
Never a folder, never through a link (`O_NOFOLLOW` for every name below the area), never an existing file
for writing unless the person chose that file to edit. Details: [ultar-mesh.md](ultar-mesh.md) ("Files through the launcher"),
[file-picker.md](file-picker.md) ("The chosen file as an open descriptor").

A service is not told when the broker drops its answer for want of `pass_fd`: with a wrong policy a part
file or an empty "save as" file can stay behind (part files are removed at the launcher's next start and
after 24 hours).

### Limits

- Events cannot carry descriptors (each subscriber would need its own).
- The broker's own limits (`budget.rs`): 4096 open files, 1024 threads (`bus.toml`: `pids.max` 640). The sum of
  all sockets' connection bounds plus the reserve 32 must fit before the broker starts; until 2026-12-11 the limit
  was 1024 – the shipped 42 sockets used 929, and the services test's six more gave `descriptors 1055 > 1024`, so the
  broker stopped in a loop and `system.admin` was missing (device report HW-3 C8). A host test now demands room for
  eight more sockets of four connections.
- The descriptor budget of `ultar-busd` (`budget.rs`, reserve 32) does not count descriptors on their way
  (at most 16 per connection that is being sent some). At the limit the kernel cuts the surplus and the
  sender's connection ends – closed, not leaked.
- A kernel may refuse to send a descriptor (the Ultar kernel: listening sockets and some connected ones). The
  client then reports the I/O error and keeps its connection; untested, Linux refuses nothing of the kind.
- A receiver cannot turn down descriptors it did not ask for other than by dropping them (which closes them).
- Eviction of a real `Client` by a real broker (→ `Lagged` + reconnect) is only tested against a scripted fake broker;
  the broker side of eviction is tested with raw sockets.
- Calls a person answers (`launcher.pick`, `pick_ticket`, `pick_place`, `install`, `install_foreign`, `uninstall`,
  `rollback`) are remembered for `asking_ttl` (15 min) instead of `pending_ttl` (60 s): from 256 unanswered calls on the
  purge dropped them after a minute, and the chosen file was lost (`tests/request.rs`
  `a_call_a_person_answers_outlives_the_purge_of_forgotten_ones`).
- `ServiceBusy`, subscription/retained limits and lazy purge of unanswered requests (`pending_ttl`) are unit-tested
  on the router only, not over sockets. `Lang::from_env` and `ultar-busd`'s `main` are only smoke-tested by hand.
- A burst larger than `queue_capacity` drops even a healthy subscriber that is momentarily not scheduled
  (this is the specified bounded-queue behaviour; high-rate publishers must pace themselves or the capacity be raised).
  There is no per-subscriber flow control.
- `Broker::set_policy` affects new operations only; existing subscriptions/registrations are not revoked.
- The TOML subset reader is slightly more lenient than TOML in one spot (`[ [rule] ]` with spaces between brackets).
- Not part of this crate: shared-memory hand-over for large buffers, signal handling in `ultar-busd` (on SIGTERM the
  socket file stays and is replaced as stale on the next start), clearing a retained topic.

## Verification

- `system/core/ultar-bus/tests/`: `request.rs` (12), `pubsub.rs` (11), `permissions.rs` (10), `robustness.rs` (15),
  `reconnect.rs` (10), `load.rs` (3, one of them the benchmark), `idle.rs` (1), `gate.rs` (3), `fd_pass.rs` (5),
  `fd_leak.rs` (1), `bus_review_policy_diff.rs` (1); 179 unit tests in `src/`. Not run again on 2026-12-05.
- Descriptor tests (Linux x86_64, all green 2026-12-04): `tests/fd_pass.rs` (5: the service reads the caller's file, the
  caller reads the service's file, refusal without the right in both directions and for an absent service,
  the limit in the client and in the broker, a plainly reading peer), `tests/fd_leak.rs` (number of open
  descriptors of the process before and after 50 rounds of all those cases; a leak planted on purpose made
  it fail), unit tests in `fds.rs`, `policy.rs`, `wire.rs` and `ultar-sys/src/fdpass.rs`.
- Device (Beelink, 2026-12-05): `fd_pass` 5 of 5 (`docs/STAND.md`).
- Benchmark recorded when the crate was written (`cargo test --release --test load -- --ignored --nocapture`,
  shared 2-core machine):
request/response mean 36–53 µs, p50 33–40 µs, p99 69–146 µs (19–28 k calls/s);
publish/subscribe 165–180 k messages/s (64-byte payload, one subscriber).
- Shipped policy: `ultar-busd` `policy_tests.rs`, `service_files_tests.rs`.

## Open

- see OFFEN-PLAN 6.1a–c – saving through the launcher on the device (two findings), launcher and mesh together as
  real services.
- see OFFEN-PLAN 9.2a–g – `launcher.pick` with the real Files window, trusted frame, apps not yet converted.

## History

- 2026-12-04 (`0a6e768`): descriptors with a call or its answer; since then every read after the handshake is a
  `recvmsg`.
- 2026-12-05: `launcher.pick` for `app.doc`, `app.sheet`, `app.pdf`; `launcher.save_begin`; apps prove a file by
  descriptor (`launcher.file_offer`).
- 2026-12-11: broker budget 1024 → 4096 descriptors, `pids.max` 480 → 640 (HW-3 C8).
- 2026-12-10: `app.pdf` may save (`launcher.save_begin`, `save_end`, `file_discard`) – its changes go into a new file the
  person chose; `app.terminal` calls `launcher.resolve`/`launcher.start`; the camera `launcher.start`; `ultar-calld`
  reads the setting `notifications.do_not_disturb` and plays `audio.ring`.
