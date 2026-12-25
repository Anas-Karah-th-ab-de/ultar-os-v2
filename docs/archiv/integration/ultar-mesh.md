# ultar-mesh – the device mesh

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (one channel per device, the channel's signature is asked for again; branch `offen/w4-verbund`, Linux) · 2026-12-24 (the switch stays, v1 removed, fault test against today's mesh 11.16; branch `offen/w4-verbund`, Linux) · 2026-12-24 (waiting for a model that loads on another device 11.24 a, branch `offen/w4-ayo`, Linux tests) · 2026-12-24 (the list of apps, two devices with the real launcher 6.1c/6.5b, image without the mesh 6.6; branch `offen/w3-verbund`, Linux tests) · 2026-12-23 (6.1d, 6.4: the browser reports its page; branch `offen/prod-hlf2`, Linux tests) · 2026-12-22 (a paired device as a place, branch `offen/ui10-bereiche`, Linux: `tests/browse.rs` in the cloud container) · 2026-12-21 · checked against `main` 93c369e with branch `offen/fn6-verbund-netz` (6.1b, 6.3b in part, 6.3c, 6.9, 6.10, 6.11: Linux 2026-12-21; the helper's `send_file` against the launcher's hand-over code, branch `offen/fn5-helfer`, Linux 2026-12-21); before: 2026-12-11 against `main` 5f70e717 (the pairing code as a QR address; the folder for received files against 1b79a82d; the rest against 66d11fd0, branch `app-pruefung/helfer`) · Evidence: Linux (2026-12-10: `ultar-mesh` 143 tests, `ultar-verbund` 4, the mesh surfaces of shell, Settings, phone and Files green); device (2026-12-05, image `634cfaa4`: `files_gate` 6 of 7, `jobs` 10 of 10 one after another; the service seen running in the image on the Beelink 2026-12-02); pairing of two real devices: none

## Purpose

The device mesh: the person's own devices find each other, are paired once with a six-digit code and hand
work over – an activity ("continue on the other device"), files, the clipboard, computing jobs.
Mining is not part of it.
It replaced `ultar-verbund` (v1), which was removed on 2026-12-24 with its kernel part, its user (852), its ports
(47800/47801) and its pages in the legacy surface (`docs/legacy/VERBUND.md`).

## Structure

### The two rules the owner set

1. **Nothing arrives unasked.** The receiving device always asks its person (`mesh.handoff_incoming`,
   answered with `mesh.handoff_answer`). Before the answer nothing is written and nothing is opened.
2. **The sender chooses when several devices can take it.** `mesh.handoff_send` without a target answers
   `Choose(targets)`; the shell shows the list and sends again with the chosen device. With exactly one
   possible device it goes there directly (and is still asked there).

### Devices are described by what they can do

`Capability`: screen, input, audio-out, audio-in, files, apps, clipboard, compute. `DeviceKind` (phone,
tablet, desktop, server, board, tv, speaker, other) is for the icon only – no decision reads it.
On the wire kinds and capabilities are words; unknown words and unknown frames are ignored, not refused.
A TV (screen + sound) or a speaker (sound) therefore joins with the same protocol and is offered only what
it can take. What is missing for them is a *stage* ("continue playing there"), not a new protocol.

### Parts

| Part | File | Tests |
|---|---|---|
| Bus contract `mesh.*` | `system/core/ultar-bus/src/messages/mesh.rs` | – |
| Device id (from the key), kinds, capabilities | `src/device.rs` | 4 |
| Wire frames (JSON, one frame per Noise message, max 60 000 bytes) | `src/wire.rs` | 3 |
| Encrypted channel: Noise XX 25519 / ChaCha20-Poly1305 / BLAKE2s, both sides prove their key | `src/secure.rs` | 3 |
| Trust store, rights per device, pairing (SPAKE2 over the code, bound to both static keys, 5 attempts, 5 min) | `src/trust.rs`, `src/pairing.rs` | 4 + 6 |
| Where an activity can go and how it arrives (`State` · `File` · `RemoteView`) | `src/handoff.rs` | 5 |
| Offers sent and received, timeouts, flood limit (4 open offers per device) | `src/offers.rs`, `src/received.rs` | 9 |
| File transfer: 32 KiB pieces, acknowledged, part file, size + SHA-256 before the name is given, names cannot leave the inbox | `src/transfer.rs` | 3 |
| Clipboard: text up to 16 KiB, confidential entries never leave, no echo | `src/node.rs` | in handoff tests |
| Computing jobs: exactly one result per job, silence 8 s → requeue, 4 strikes → out, stragglers twice, own device as reserve, lending side answers a repeated id from memory | `src/compute.rs`, `src/runtime.rs` | 6 + 1 |
| Lending the language model: a device announces the class of its model, a paired device with the right `Model` lets it think (`mesh.think`, `mesh.models`); prompt and answer in the encrypted channel | `src/model.rs`, `src/lending.rs` | 3 + 1 |
| Mesh key bound to the device key: statement checked against the channel's static key, device key kept per paired device, refused without it afterwards (`docs/DEVICE-IDENTITY.md` §4.1) | `src/binding.rs`, `src/trust.rs` | 3 + 2, `tests/binding.rs` 11 |
| Network: announcements (UDP 47810 broadcast), channels (TCP 47810), `--peer` for networks without broadcast (dialed again every 2 s while no channel to the device there is open); which of two channels stays, whose turn it is to dial, moving between the local network and the relay: "The ways to a device" below | `src/net.rs`, `src/ways.rs`, `src/runtime.rs` | 6, `tests/network.rs`, `tests/ways.rs` 6 |
| Relay for devices in other networks: the account server forwards ciphertext, the Noise channel runs end to end inside it (`--relay`, `--relay-token-file`); the login carries the mesh key binding (`--binding-file`), without one the device does not sign in | `src/relay.rs`, `src/relay_line.rs` | 2 + 4, `tests/relay.rs` 3 (stand-in relay) |
| What may be sent: only regular files inside the shared folders, links followed (`--share`) | `src/transfer.rs` | 1 |
| What a job may run: only a program by bare name inside the jobs folder (`--jobs`); without the folder no job runs | `src/runtime.rs` | 1 |
| Where a job of another device runs: in a cell the launcher builds, or not at all; its cell is ended when the asking device leaves; a job that runs is not started twice ("Jobs in a cell" below) | `src/job_cell.rs`, `src/runtime.rs` | 1 + `tests/job_cell.rs` 2 |
| Service on the bus (`ultar-svckit`), binary `ultar-mesh` | `src/service.rs`, `src/bin/ultar-mesh.rs` | 1 (two real services) |
| The switch: off until the person switches the mesh on, then kept (`<state>/switch`), so it is on again after a restart of the device or of the service; a port that is taken is tried again every 10 s. Until 2026-12-24 nobody kept it and the mesh was off after every start | `src/switch.rs` | `tests/process.rs` `the_switch_and_the_pairing_stand_after_a_restart` |

`tests/network.rs` runs two runtimes over real sockets (pairing, a 1.5 MB document, restart
without a new code, jobs with and without permission, finding each other by announcements, meeting through
a stand-in relay that follows the server's frame rules). `tests/process.rs` starts two real `ultar-mesh`
binaries on two brokers with a stand-in launcher: switched on by the shell, paired, a document handed
over, accepted, opened through `launcher.start` at the same place (`file://…#line=3`).

### In the image

- `tools/vm/make-vmware.sh` builds `ultar-mesh` and `ultar-accountd` into the image (`PROGRAMS`) and starts the
  services `mesh` and `accountd` (`SERVICES_UP`).
- `rootfs/etc/ultar/services/mesh.toml` (editions phone, desktop, server): user 833, group 838, **no kernel
  right**; `--bus`, `--state /data/ultar/mesh/state`, `--inbox /data/ultar/mesh/inbox`, `--files launcher`,
  `--log-socket`, `--relay wss://ultar.code-craft.tech/v1/verbund/relais`, `--relay-token-file`,
  `--public-key-file /run/ultar/mesh/key.pub`, `--binding-file`, `--compositor`, `--activities`. No `--jobs`, no `--share`.
- While the mesh is off and no request to another device waits for its answer, the service rests after 60 s
  (`wake = ["call:mesh"]`, since 2026-12-25; `docs/architecture/dienste-bei-bedarf.md`). What the apps said is open in them
  lies meanwhile in `/run/ultar/mesh/activities` (0600, ends with the system), so that it can still be handed over when
  the person switches the mesh on. An app does not wait for the answer (`Client::tell`).
- Ports 47810 (TCP and UDP) are open in `rootfs/etc/ultar/firewall` only for the service's own sockets
  (`offen 47810 nutzer 833`, since 2026-12-10): while the mesh is off or the service has ended, nothing answers there
  (`tests/port.rs`; `integration/kernel-isolation.md` "Firewall").
- The device's name: `--name`, else `HOSTNAME`, else the kind. The kind without `--kind`: from `ULTAR_EDITION`
  (phone, desktop, server).
- `rootfs/etc/ultar/bus-policy.toml`:
  `system.mesh` registers `mesh`, publishes `mesh.*`, calls `launcher.list`, `launcher.start`,
  `sysdialog.handoff`;
  the shell and `app.settings` call `mesh.*` and subscribe `mesh.*`; `app.*` call `mesh.set_activity` only.
- Relay token: `ultar-accountd` writes the device token after the person signs in to
  `/data/ultar/account-relay/relay.token` (group `accountrelay`, only it and the mesh service), the mesh reads
  it before every connection (`Login::token_file`), so the relay follows sign-in and sign-out without a
  restart. The relay protocol as the mesh uses it (role `dienst`, open frame with the sender's key) is
  checked against the release server by `server/cloud-e2e/tests/live_server.rs`.
- The installer offers the component "Verbund"; leaving it out is recorded in
  `/data/ultar/install/selection.toml` only – the service, its service file and the firewall rule stay in
  the image.
- Surfaces: `docs/integration/mesh-handoff.md`, `mesh-clipboard.md`, `mesh-calls.md`, `docs/ui/mesh.md`.

### The ways to a device

A device is reached in the local network or through the relay, by one channel at a time (`src/ways.rs`, since
2026-12-25; found by the restarts of the fault test, 11.16).

- **Who dials.** The device with the smaller id, so that two devices open one channel. When it has not for 8 s
  although the other one is there (announced, or in the relay's list), the other one dials: the first one takes a
  channel for open that is none any more.
- **Which channel stays.** Two channels that opened within 3 s are twins: the one in the local network goes before the
  one through the relay, then the one the smaller id opened, then the smaller handshake hash – both devices come to the
  same answer. A channel that has stood longer gives way to a new one, because the other device opens a new one only
  when it has none. A dial to a device whose channel has stood for a second is given up in the handshake, before that
  device learns who called (`secure::open_new`): a running call or view is not cut off by a second channel.
- **A device that went without a word** (power, Wi-Fi out of reach). Every 15 s a word goes over every channel in the
  local network (`Runtime::say_alive`: the sign of life of a job that is none; nobody answers it, older versions ignore
  it). When it stays unanswered, the kernel gives the connection up: Linux after 30 s, Ultar's own after nine tries, a good
  minute (`retransmit` in `ultar-kern/src/socket.rs`). `notice_loss` also asks the kernel to look by itself, with socket
  options: Linux acts on them, Ultar's own kernel takes them and does nothing (`sockopt.rs` there), so on the device only
  the word counts. Before, a channel nobody wrote to stood for ever, and a phone that left the house was not looked for at
  the relay.
- **A device that takes nothing more** (gone in the middle of a call or a remote view). One thread sends for all devices:
  when nothing at all of what is sent is taken for 5 s, the channel ends (`STUCK`), and the others go on.
- **Strangers.** Anybody in the local network can connect, to be paired with. What one that is not paired gets is
  bounded, so that it cannot take the mesh from the person's own devices: 16 channels being opened at a time and 4 with one
  address (`net.rs`), 10 s for a whole handshake (`secure.rs`), 32 channels in all and 64 frames in 10 s
  (`STRANGERS`, `STRANGE_FRAMES`). `mesh.state` is published twice in half a second at most, however often a device
  changes its name.
- **What waits for the service.** One thread serves every device and may be busy for seconds. Frames that arrived wait in
  memory, 16 MiB of all channels together (`room.rs`); behind them nothing more is read, and the sender waits.
- **At the relay.** The server ends a connection it hears nothing from for 90 s. The device says every 40 s that it is
  still there and signs in again when the server does not answer for 90 s, when its own way to the server starts at
  another address (it changed the network; looked at every 5 s, nothing is sent for it) and after sleeping longer than
  that. Before, a quiet device was signed out and in again every 90 s, and what waited over the relay (a file offered, a
  question) failed each time. Every step of signing in ends after 10 s. A device that leaves the relay's list takes its
  sessions with it, and a frame of a session a device does not know (it started again) is answered with its end.
- **Coming home.** A device met through the relay and heard in the local network is dialed there, at most every 30 s;
  the channel moves unless a file, a call, a view, sound or a job runs over it (`NetEvent::Closer`).

### An image without the mesh (`OHNE_VERBUND=1`, 6.6)

For a customer who does not want the mesh on the device at all: `OHNE_VERBUND=1 bash tools/vm/make-vmware.sh`
(also through `tools/release/build-release.sh`) builds an image without `ultar-mesh`, without `services/mesh.toml`,
without the two rules for port 47810 in `etc/ultar/firewall`, and Settings starts with `--without mesh` (no page in
the sidebar or the search; quick settings, menus and dialogs of the shells show the mesh only when its service
answers). The build ends with an error when anything of it is left (`tools/vm/ohne-verbund.sh`,
`ohne_verbund_pruefen`). The number 833 and the bus rules of `system.mesh` stay – nobody holds that identity there.
An update brings what **its** image holds: such a device needs its updates built with the same switch, from a channel
of its own. "Off" in Settings › Mesh remains the ordinary way: the service is there and listens to nothing.
Test: `tools/vm/test-ohne-verbund.sh` (lists, configuration, manifest), `ultar-settings` `tests/groups.rs`
`an_image_without_the_mesh_offers_no_page_for_it`. Such an image is built and started by
`tools/vm/abbild-ohne-verbund.sh`: the build itself with the switch, then the image in QEMU up to the desktop and
Settings, whose window is read (no mesh page), and a look into the image (no program, no service file, no port rule).
First green on server1 on 2026-12-25; since then a gate of `tools/kern-test/ci.sh` (`ABBILD-OHNE-VERBUND`, run
`eingabe`) with a fault of its own in `gegenproben.toml`.

### The mesh key is bound to the device identity

Format, files and bounds are in `docs/DEVICE-IDENTITY.md` §4.1; here, what the mesh does.

- **What is bound.** The account service signs with the device key (Ed25519)
  `"ultar-device-mesh-v2" ‖ 0 ‖ device key ‖ mesh key ‖ until` (end 90 days after signing, OFFEN-PLAN 6.3b;
  renewed about every 30 days) and puts the statement as a file beside the relay
  token (`/data/ultar/account-relay/mesh.binding`, group `accountrelay`). The mesh reads it before every
  connection (`--binding-file`), never writes it and shows it only when it holds for its own key. It puts
  its public key where the account service finds it: `/run/ultar/mesh/key.pub` (`--public-key-file`).
- **End (6.3b, since 21.12.2026).** A statement counts only until its end and never further ahead than 90 days
  and a day. `Runtime::check_bindings` (every 30 s from the tick) closes the channel of a paired device whose
  kept key's statement ended or did not hold, re-reads the own file: withdrawn or ended → every channel is
  closed; renewed → sent again to the linked paired devices (`Node::rebind`). The older form
  `ultar-device-mesh-v1` counts until 2027-03-21 00:00 UTC only.
- **On the wire.** Frame `bind { device, proof, until }` (`until` missing in the older form), only inside the Noise XX channel that is already up:
  after `hello` to a paired device and right after pairing. It is checked against the static key the other
  side proved in exactly this handshake – a statement copied into another channel does not hold there. A
  stranger in the network does not learn the device key (it is not sent before pairing). Older versions read
  the frame as `Unknown` and pass over it.
- **Channel proof (6.3b, since 21.12.2026).** After each handshake with a paired device that knows its key, the
  mesh asks the account service to sign this channel's Noise handshake hash (`account.mesh_proof`, only
  `system.mesh` may call it; `src/service_proof.rs`) and sends `fresh { proof }` in the channel
  (`Node::fresh_frame`). The receiver checks it against the device key proved on that link (`on_fresh`); after the
  first valid one, every channel of that device must carry one (`<state>/peers.fresh`; damaged → all must) or it
  counts as not paired. A copied mesh key and binding file cannot sign a new handshake hash: the copy is refused
  by every device that saw a proof. `DEVICE-IDENTITY.md` §4.1. The signature is asked for again every 6 s until it
  went out (`src/channel.rs`, since 2026-12-24): before, one question while the account service was busy or away left the
  device refused until the channel ended (test `tests/binding_fresh.rs`
  `a_channel_that_is_not_signed_yet_is_asked_for_again`). **Repaired on 2026-12-25:** the account service writes the
  signature in base64url, the receiver read it in the standard alphabet of the mesh's frames, so 14 of 15 signatures were
  refused; from the first one that happened to hold neither `-` nor `_`, the device was a stranger on nearly every later
  channel, whatever was restarted (found by the restarts of the fault test, 11.16). The proof now travels like every value
  of the frames, which a device of the version before reads as well, and both spellings are read (test
  `every_signature_of_the_account_service_counts`).
- **Keeping.** The first valid device key of a paired device is kept (`<state>/peers.bound`). The anchor is
  the pairing with the six-digit code, not the account server.
- **Required from then on.** Once a device key is kept for a peer, the peer counts as not paired on every
  connection without a valid statement of exactly this key: nothing is accepted, nothing is sent, running
  offers, remote view and calls end. Refused: a missing statement, another device key, a statement for
  another mesh key, a cut or changed statement. The only way back is pairing again with the code (rights
  back to the default).
- **Without an account.** A device without a device key sends nothing and pairs and connects as before.
- **A device that was reset, removed or replaced.** The account service deletes the statement together
  with the device key; peers that kept the key refuse the device until it is paired again. Signing out alone
  keeps device key and statement.
- **Transition.** The file `peers` keeps its format (it is written in the bus encoding without field names;
  a new field would have made old files unreadable) – the kept key is therefore in its own file
  `peers.bound`. Earlier pairings stay valid; at the first connection with a valid statement the key is
  kept. If `peers.bound` is damaged, none of the paired peers is accepted until paired again (refuse in
  doubt).

### The relay asks for the statement

The relay used to assign a mesh key to the account by the relay token alone: whoever had taken the token
could enter any key of their own under the account.

- **Server** (`server/ultraos-server/src/mesh_binding.rs`, `verbund.rs`). Entering
  (`POST /v1/verbund/geraet`) and signing in at the relay (`/v1/verbund/relais`) require the line of the
  statement file in the field `beglaubigung` (`ultar-device-mesh-v2 <device key> <until> <signature>`). It is
  accepted only if it holds for exactly the mesh key sent (`verify_strict`, weak keys and anything of a
  wrong length refused, at most 180 bytes), its end has not passed and lies at most 90 days and a day ahead,
  **and** its device key is an active device of **this** account –
  with a device token exactly the device of the token. Otherwise nothing is entered and no connection is
  accepted: `binding_required` (no statement sent), `binding_expired` (ended) or `binding_invalid`
  (everything else); HTTP 403 with `{"error":"<code>"}`, at the relay
  `{"typ":"fehler","text":"beglaubigung","code":"<code>"}`. An admitted relay connection is closed by the
  server when its statement ends (with `binding_expired`), and by the mesh itself when the statement it
  signed in with ends or the file changes (checked every 5 s; it signs in again with the renewed one).
- **No trust anchor.** The server still vouches for nothing between devices: a device met through the relay
  is not paired, the code stays the anchor. The check only prevents entering a foreign key with a stolen
  token.
- **A removed or replaced device.** Its statement no longer counts (refused), its entry is no longer in the
  device list from the removal on and is deleted at the next entering or signing in of any device of the
  account. The same holds for entries from before the statement (nobody vouches for them); such an entry
  in another account no longer holds the key either. For this the server remembers the vouching device per
  entry (`verbund_geraete.geraet`, schema 4).
- **Mesh** (`src/relay.rs`). `Login::binding_file` (from `--binding-file`): the file is read before every
  connection, like the token, and sent in the sign-in text. If it is missing or does not hold for the own
  key, the device does **not** sign in (nothing is sent). Why the relay is not up is told by
  `Relay::state()` / `Net::relay_state()`: `Offline`, `Online`, `NoToken`, `NoBinding`, `TokenRefused`,
  `BindingRefused`; the service writes every change to the log (`mesh.relay_no_binding`,
  `mesh.relay_binding_refused`, …).
- **No retry storm.** Network errors and a refused token: growing pauses (1 s to 30 s). A refused
  statement: no new attempt until token or statement file change (read locally once a second), after 10
  minutes at the latest.
- **Transition.** The relay cannot be used without an account (the token comes from the account), and
  whoever is signed in has a device key – so the statement is required, without a grace period. The
  protocol between mesh and relay has no version number; the versions differ by the field: an old mesh does
  not send it, gets `binding_required` and keeps trying with its pauses (every 30 s at most) until it is
  updated. A new mesh at an old server is accepted (the server passes over the field).
- **One check, three places.** Signed in `ultar-cloud`, checked in the mesh and in the server. The server
  is a workspace of its own without shared code with the device crates (as with the transcripts in
  `identity.rs`), so the order of the bytes is written there once more. A reference value in the tests of
  all three crates holds them together (device key seed `[1; 32]`, mesh key `[7; 32]`), and
  `server/cloud-e2e/tests/mesh_binding.rs` (the device client signs, the real server checks).

### Jobs in a cell

The mesh never executes a program for another device: it asks the launcher, which builds a short-lived
cell for each job – the way an app's cell is built, with less in it.

| | |
|---|---|
| Who builds the cell | `ultar-launcher` (`src/jobs.rs`), over the bus: `launcher.job_run {job, program, args}` → `{end, code, output}`, `launcher.job_stop {job}`. Contract: `ultar_bus::messages::launcher` (`launcher_jobs.rs`). Only `system.mesh` may call (bus policy, and the pseudo method `launcher.jobs`) |
| What the mesh sends | a number of its own for the job, the program's bare name, the arguments. No path, no limit, no wish for a network – there is no field for one |
| Network | none: a network namespace of its own (its loopback only). A job cannot ask for more; there is no "network for jobs" yet |
| Files | read-only: the system view every app sees and the jobs folder at `/app`. No file area of the person, no data directory (an empty directory of the launcher the job cannot enter), no socket directory (no bus, no compositor, no sound). Writable: the private `/tmp` of the cell, in memory, bounded (`tmp_mb`), gone with the cell |
| Identity | a user of its own per place (`uid_first` + place; `ids.toml` `[ranges] jobs = 50000-50015`), no supplementary group, every kernel right dropped, no new privileges |
| Limits | memory group `cells/job-<place>` with `memory.max` and `pids.max`; time limit `seconds` (at most 600) – then the cell is ended; at most `max_running` cells at once (more are refused, the asking device tries elsewhere) |
| End | the answer goes out when the group is empty; what the program left running went with its cell. A group that does not empty keeps its place: nothing is started beside a leftover. A launcher that starts again ends the cells of its previous run by their groups |
| No cell | every isolation feature is required strictly (`accept_missing` does not count): without ids, cell, groups or the network namespace – and without `[jobs]`, without the program in the folder, with a folder or program others may write – the call fails and the mesh answers `JobRefused`. A job is never run without a cell instead |
| The asking device leaves | link down, or the mesh switched off: the mesh calls `job_stop`, the cell is ended, the result is neither sent nor remembered (a job of the same id asked later runs anew) |
| Result | as before: `JobDone {id, code, output}` – `code` only from a program that ended by itself; ended by a limit, a signal or a stop: `None`. Output: standard output, line by line, at most 16 KiB |

Configuration: `launcher.toml` `[jobs]` (`programs`, `uid_first`, `max_running`, `memory_mb`, `pids`,
`tmp_mb`, `seconds`) and `--jobs DIR` of the mesh service, which must name the same folder (the mesh
looks there before it asks; the launcher runs only what is in its own). **Shipped: nothing is lent.**
The launcher's table is there, but the mesh service starts without `--jobs` and nobody makes
`/data/ultar/jobs`; lending needs the owner's decision, the folder (root's, not writable by others)
and the right "compute" for the paired device.

In a network namespace of its own `/proc/net/dev` shows `lo` only (`docs/integration/zell-netz.md`).

### Files through the launcher

In the image the person's file areas (`/data/ultar/areas`) are reachable for the launcher only. With
`--files launcher` (shipped in `services/mesh.toml`) the mesh reaches no folder – it gets **open descriptors**
over the bus (`src/file_gate.rs`; launcher side `ultar-launcher/src/handover.rs`; bus rule `pass_fd`,
`docs/integration/ultar-bus.md`). Without the flag (not shipped) the service opens files itself inside
`--share`; the field of `mesh.send_file` is then such a path.

| | |
|---|---|
| Sending | **Only against a ticket** ("A file is sent only when the person chose it" below). The person chooses the file, the launcher opens it `O_RDONLY` – a regular file of one of the person's areas (not the trash), every folder on the way opened one name at a time with `O_NOFOLLOW`, at most 4 GiB – and answers with the descriptor and the name. Anything else: no file, the send ends as "nothing to send" |
| Receiving | Only after the person accepted (unchanged): `launcher.file_receive { name, size }` makes a hidden part file in the **downloads** (`.ultar-part-<n>`, `O_CREAT \| O_EXCL`, mode 0660, the person's files group) and answers with a write-only descriptor and a ticket. The mesh writes the pieces and checks size and SHA-256 as before, then `launcher.file_keep { ticket, keep: true }`: the launcher checks the size again and gives the file a free name (`name`, `name (2).ext`, …) – it takes the name by making it (`O_EXCL`) and moves the part file onto its own empty file, so nothing is ever replaced and a link under that name is not followed. Then it moves into the folder the person chose (next row) – opened again at that moment one name at a time with `O_NOFOLLOW`; when that folder is not there (any more) or the file cannot move there, it stays in the downloads. The answer is its `files://…` URI, which is what is opened |
| The folder for received files | Settings › Mesh, row "Folder for received files" (`docs/ui/mesh.md` §2.1): Change opens Files as the picker for a folder; its `files://` URI goes to `mesh.set_inbox { place }`, `mesh.inbox` reads it (contract `mesh_received.rs`). Taken is only a folder of the person's areas – `home`, `documents`, `downloads`, `media-pictures`, `media-music`, `media-videos`, `desktop`; never the trash or a drive, no `.`/`..`, no hidden name, no encoded `/`, no control character, at most 16 folders deep and 1024 bytes (`inbox_ok`); empty = the downloads (the default). The mesh keeps it in its state (`inbox-place`) and names it with each file (`launcher.file_receive { name, size, folder }`, version 2); since 2026-12-25 each person has their own choice (`people/<account>/inbox-place`, OFFEN-PLAN 1.6), a removed account's goes; the launcher checks it again (`inbox_folders`) and refuses anything else. The mesh itself still reaches no folder. Without `--files launcher` the mesh offers neither call (`UnknownMethod`) and Settings shows no row. Who may set it: whoever may call `mesh.*` (`app.settings`, `system.shell`) |
| Ended early | Declined: nothing is made. Wrong hash, cancelled, silence, link down, the transfer dropped for any other reason: `file_keep { keep: false }` removes the part file. A mesh that starts sends `file_keep { ticket: FILE_KEEP_ALL (0), keep: false }`: the launcher removes every part file that caller still has open (a mesh that died while receiving leaves nothing behind; other callers' files stay; `keep: true` with ticket 0 is refused). A launcher that starts removes part files of its previous run; one nobody ended is removed after 24 hours |
| Opened at the place | A file the launcher keeps opens at the place the sender named: the fragment of a `file://` or `files://` URI (`#line=…`, `?…`) is put on the kept `files://` URI (`handoff::kept_uri`; a URI that already names a place keeps its own) |
| Large files | Up to 8 MiB a file is hashed in the service loop as before; a larger one in a thread of its own (`transfer::Prepared::Hashing`, read with `read_at`, stops when the offer is taken back). The offer goes out at the next tick after its hash is known (at most 10 minutes, `HASH_TIME`; a file that cannot be read fails the offer) |
| Names | checked twice: `transfer::safe_name` in the mesh, `file_name_ok` in the launcher (one path part, not hidden, no control character, at most 120 characters) |
| Bounds | 4 GiB per file, 8 files being received at once (more: refused) |
| Who may | `launcher.file_send`, `file_receive`, `file_keep` and the pseudo method `launcher.files`: `system.mesh` only. The descriptor is passed by the launcher (`pass_fd` in its rule); the mesh has no `pass_fd` |

What the mesh can do with it: read the one file a ticket was made for, or write the one new file. It cannot
list, cannot open a neighbour, cannot write to a file that exists, and cannot name a file itself.

### A paired device as a place in Files (`src/browse.rs`, `src/browse_service.rs`; OFFEN-PLAN 9.6c, B34)

The read contract between two devices (`ultar_bus::messages::mesh_browse`). Files here calls
`mesh.peer_list {device, path}` (answered with `{ok, listing}`, at most 8 s) and `mesh.peer_fetch {device, path}`
(`{asked}`); only Files holds these calls by name (the shell and Settings reach them through `mesh.*`).

| | |
|---|---|
| Asking | Only a paired device that is linked now (`Node::browse`, `Node::fetch`); the path is at most 33 plain names, none hidden (`path_ok`). Frames `Browse {id, path}` and `Fetch {id, path}` in the encrypted channel |
| Answering | `Node::frame` passes these frames only from a paired device whose key is proven. The mesh there reaches no file: it asks its launcher (`launcher.peer_list`, `launcher.peer_ticket` with the asking device's id), which answers only from the shares the person there made for **exactly that device** (`ultar-launcher.md`, "The file broker"). Without `--files launcher` nothing is shared. The listing goes back as `Browsed {id, ok, items}`, cut until it fits one frame |
| A fetched file | The answering device makes the ticket into an ordinary file offer (`send_file`) and announces it first (`Fetched {id, offer}`). Here the announced offer – and only that one, once, within 30 s – is taken without the question and without the other device's right "Send files here", because the person here asked for it; it arrives like any sent file (part file, size and SHA-256, the folder for received files) and is opened with its default app. Any other offer is asked as before |
| Older devices | They ignore the new frames (`Frame::Unknown`); Files says that the device did not answer |

### A file is sent only when the person chose it

1. **The choice** is made in one of two places, both of them the Files window:
   * "Send to device" in Files: Files calls `launcher.file_ticket { place, service: "system.mesh" }`. Only
     `app.files` may (bus rule, and the pseudo method `launcher.choice` beside it, so a rule that names the
     call by mistake makes nobody a speaker for the person).
   * the picker: `launcher.pick_ticket { service, start }` – the launcher starts the Files window as for
     `launcher.pick`, and the caller gets a ticket instead of a descriptor: it never holds the file. Only
     `system.agentd` may (the helper's tool `send_file` no longer takes a path).
2. **The ticket** (`ultar-launcher/src/handover.rs`, `Handover::ticket`/`issue`): the launcher opens the file
   at that moment (`O_RDONLY`, the same walk without links as before) and keeps the **open file** under 32 hex
   digits from the kernel's random bytes. It is bound to that file – not to its name: what is put under the
   name afterwards is not sent – and to the service named; good once; 60 seconds (`TICKET_SECONDS`); at most
   16 wait at once (`MAX_TICKETS`). A ticket is made only for a service that holds `launcher.files`, and
   never for the caller itself.
3. **Sending**: `mesh.send_file { device, ticket }` → the mesh's file gate → `launcher.file_send { ticket }`.
   The launcher hands over the kept descriptor if the ticket exists, is the caller's and not too old – and
   removes it. `file_send` takes **no place any more**; a place, an unknown, a used, an old or another
   service's ticket all give nothing.
4. **Activities**: an app's `mesh.set_activity { file }` is a plain place. With the file gate (as shipped) it
   opens nothing any more: handing over an activity that carries a file ends as "nothing to hand over"
   (`SendOutcome::NoActivity`). Activities without a file (a web page, a place in an app) are untouched.

**"Send to device" in Files** (`apps/ultar-files`): `App::send_targets` lists the devices that are paired,
connected and keep files (`mesh.state`); `App::send_to_device(device)` offers the one selected plain file by
the way above and says in a notice whether the device was asked. A picker window sends nothing.
**The menu entry** (since 2026-12-10): the context menu of the items has "Send to device ▸" while exactly one
plain file is selected (not in the trash, not in a picker window) and at least one such device exists; its
submenu lists the devices by name (menu ids from `action::SEND_TARGET`, at most 16). The devices are taken
from `mesh.state` on every turn of the window (`poll_devices`); a choice from a menu whose device has gone
sends nothing. The menus of the items follow the selection (`sync_menus`), which changes without a new tree.
There is still no approved board for the entry (`docs/DATEIEN-EXPLORER-PLAN.md`, stage D0, plans
"Senden an ▸ … Verbund-Gerät"); the wording follows the existing commands of Files. The desktop icons'
menu (`view/desk.rs`) has no such entry.

Bus policy: `app.files` – `launcher.file_ticket`, `launcher.choice`, `mesh.send_file`, subscribe `mesh.state`;
`system.agentd` – `launcher.pick_ticket`; `system.mesh` unchanged (it has neither ticket call).

### The open file travels with the activity

"Continue on another device" for a document is the person's gesture on a file they already chose – it is
open in the app. The mesh still names no file, and neither does the app:

1. **The app offers** what it shows: `launcher.file_offer` with its open descriptor as the proof
   (`docs/integration/file-picker.md`). The answer is an offer id; the app reports it as the
   activity's file: `mesh.set_activity { activity { app, title, uri, file: <offer> }, window }`. `editor`, `doc`,
   `sheet`, `pdf` and `media` do this through one building block, `ultar_pick::Continued`: the saved file, or – when
   there are unsaved changes that rested for 1.5 s – a **draft** of them (below). Files reports the folder it shows
   and the browser its page, both without a file.
2. **The person hands over**: the shell (desktop and phone) and the helper's `continue_on` call
   `launcher.file_offer_arm` and then `mesh.handoff_send` as before.
3. **The mesh** passes the activity's file to its gate, `launcher.file_send { ticket: <offer> }`. The
   launcher hands the file over if the offer is the mesh's and the person just asked – once per gesture,
   within 60 seconds. On the other device nothing changed: asked there, received into the downloads under
   a free name, opened with `launcher.start` in the same app or the opener.

What the mesh can reach now: a file an app shows and offered, in the minute after the person's gesture, once.
What an app can make travel: a file the person chose for it, one in an area its signed manifest gives it (the next
song of an album: `FileOffer::place`, checked against the open descriptor), or its own draft – never another. A
place or a made-up id as the activity's file sends nothing (`NoActivity`), with or without the gesture.

**Unsaved changes travel as a draft** (OFFEN-PLAN 6.4, 2026-12-25). The app hands the launcher a sealed copy in
memory of what a save would write (at most 32 MiB; `launcher.file_offer { draft: <name> }`); nothing of it is written
on this device. When the person hands over, the draft goes like a file, marked as one (`Frame::Offer.draft`; a device
with an older version ignores the mark and takes it as a file). The question on the other device says so ("Draft: the
changes are not saved on … yet"), and only after "Accept" it is stored there, under a free name in the folder for
received files. The file here stays as it was last saved, and the app here keeps its unsaved changes.

**The window in front decides** (2026-12-25). Every window of an app is a program of its own; `window` names it (its
process id) and the mesh keeps the last word of each (at most 8 per app). When the shell names the app and the title
in front, the report whose title the window's title contains counts, else the newest one. Before, the last window that
spoke won: with two PDF windows open, "continue" on the first handed over the second one's file. A program from
another system (Ultar Office) can only say which file it opened, not where it shows it or when it closed it: it names
no window, and its word counts only for a window whose title names the file.

**The place** travels behind `#`: `#line=N` (editor), `#bN` (block of a document), `#sheet=…&cell=…` (workbook),
`#page=N` (PDF), `#t=<second>` with `&since=<unix time>` while it plays (media: the other device counts on from there,
so nothing has to be said while a film runs). The app there goes to it when it opens the file.

## Behaviour and limits

### Handoff, step by step

1. An app (or the shell for it) reports what is in front: `mesh.set_activity { activity, window }`.
   An app may only speak for itself.
2. The shell asks `mesh.handoff_targets` or sends at once with `mesh.handoff_send`.
3. Stage per target: same app installed → `State` (the file travels if there is one, the place in it –
   `#…`/`?…` of the URI – is kept); else a device that keeps files → `File`; else, when this device can
   show its windows, a device with a screen → `RemoteView`.
4. Receiver: right `Handoff` (plain file: `Files`) is checked first; without it the offer is declined
   without bothering the person. Then `mesh.handoff_incoming`.
5. Accepted → pieces → verified file in the inbox → `launcher.start { app, uri }`, with the activation token of the
   press on "Accept", so the window takes the keyboard. `File` stage: what the person went on with in an app this
   device lacks opens in the app that opens such files here (`launcher.resolve`: a letter of the phone's word
   processor in Ultar Office); a file sent as such is shown by the opener app (default `files`).
   `mesh.handoff_progress` on both devices: Asked → Accepted → Opened, or Declined / Expired (60 s) / Failed.

**The apps a device has** travel in its `hello`. Since 2026-12-24 the mesh asks its launcher while it is switched on
(every 60 s, every 3 s while the launcher knows none) and tells the linked devices when the list changed
(`src/apps.rs`). Before, it asked once when it started – with the bus, before the launcher had registered the image's
apps: the list was empty on a device, every document arrived as a plain file (`File`) and a browser page had no target.

### Rights

A freshly paired device may: offer activities, offer files (`DEFAULT_RIGHTS` in `src/trust.rs`: `Handoff`,
`Files`). Sharing the clipboard, seeing the screen, controlling, calls and sound, computing and the language
model are off until granted (`mesh.set_rights`). Unpaired devices can pair and
nothing else – every other frame is dropped.

The code can travel as a QR code (2026-12-11): `PairJoin::link` in `ultar-bus` writes
`settings://mesh/pair?device=<id>&code=<code>`, `PairJoin::from_link` reads it strictly (a device id of 20
characters `a-z2-7`, six digits, nothing else). The address says no more than the screen that shows the code.
The camera app (`apps/ultar-camera`, tab "QR code") names such a code, shows its digits and hands the address
to Settings through the launcher. Settings › Mesh keeps it as a waiting offer (`update/mesh.rs` `offer`,
`poll_offer`): once the device is in reach, the join dialog opens for exactly that device with the code in the
field; a device that is not in reach or a mesh that is off is said on the page, and the wait ends after five
minutes. Reading a code pairs nothing – the person confirms in the dialog, and the protocol (SPAKE2 over the
code, 5 attempts, 5 min) is unchanged. Settings that already run
get the address too (2026-12-24, `launcher.opening`, `ultar-launcher.md` "An address for an app that runs"): the page
opens and the offer waits as above; the camera hands on the activation token of the click (since 2026-12-24), so the window comes to
the front with the keyboard. Tests (Linux, 2026-12-11): `ultar-bus` `a_pairing_link_is_read_back_and_nothing_else_is_taken`;
`ultar-settings --test mesh` 13, new `a_scanned_code_fills_the_dialog_and_pairs_only_when_the_person_confirms`
and `a_scanned_code_waits_for_its_device_and_ends_by_itself`; `ultar-camera` 37.

### Acting on another device

`mesh.act { device, text }` → `{ ok, steps, by }` (`ultar_bus::messages::mesh_remote`): the helper here asks
the helper of a paired device. The other device accepts only if it gave this device the right "control this
device"; it then calls its own helper (`agent.ask`). While it carries out such a request it accepts no second
one and passes none on. Waiting time 150 s, and `LOAD_TIME` (300 s) more because the other helper's model may have
to load first (`ACT_TIME`).

**Waiting for another device** (since 2026-12-24, OFFEN-PLAN 11.24 a, `src/lending.rs` `Awaited`): loading a model is
not thinking. The lending device waits for its own model `llm::answer_time(max_tokens)` (thinking 110 s, a long answer
longer, loading at most 300 s), the asking one a little longer (`mesh_model::answer_time`), the helper a little longer
than that. A device that is not reachable (or not paired any more) for 15 s (`GONE_TIME`) is not waited for: the answer
is "no". A lender with an older version still says "no" after 120 s. Test `tests/process.rs`
`a_lender_that_goes_away_while_it_loads_is_not_waited_for`.

### What is open, per app

- An app reports with `mesh.set_activity` what is open in it; the mesh remembers it per app (at most 16) and
  window (at most 8 of an app).
- The shell names the app in front with the same call (app and title). If that app reported something
  itself about that window, its report counts (place or file); otherwise the app is simply opened on the other
  device, if it is installed there.
- An activity is kept under the id the launcher knows (`launcher_id`: `org.ultar.files` → `files`). An app's
  bus name is the same id; only under it may it report.
- In the contract (`messages/mesh.rs`): `Grant` (another name for `Right`, for surface code), `Peer::new`,
  `Peer::grants`, `Peer::set_grants`, `SetRights::of`.

### Settings: relay, refused devices and the QR code (UI-6, 2026-12-21)

Settings › Mesh reads `mesh.relay` (`MeshPort::relay`): while this device uses a relay, a row "Route over the
internet" under the switch says its state (`RelayState`, board *SettingsMeshReason*). A paired device that the
mesh refused (its device key no longer proves the pairing) is shown with the paired devices as "Refused" with
the reason the mesh names and "Pair again" (`mesh.near.pair` for that device: the dialog for its new code;
out of reach "pair again when it is near"), not among the devices in reach. A paired device linked through the
relay is marked "Via relay" ("connected via the relay · slower than the local network"). The dialog
"Pair a device" shows the QR code of `PairJoin::link` (this device's id and the code, 192 points) beside the
digits (board *MeshPairQR*); on a phone below them, with "Scan another device's code" (`mesh.pair.scan`:
starts the camera, which hands the link back; board *CompactMeshPairQR*). Pairing still needs the person's
confirmation on the joining device.

### Limits

- Two real devices have never been paired; the real account server and ARM64 are untested.
- The statement is static (no freshness, no expiry): whoever copies token, mesh key **and** statement file
  from the device can keep proving itself. When this device's file is withdrawn or replaced (signed out,
  removed from the account), the mesh sees it within 2 s (`runtime::BINDING_LOOK`) and ends every standing
  direct channel; the paired devices check again on the next link (`tests/network.rs`
  `a_withdrawn_binding_ends_the_standing_channel`). A standing **relay** session and a device removed only at
  the server are not ended by that (OFFEN-PLAN 6.3b).
- `mesh.relay` (`RelayStatus` version 2, `ultar-bus` `messages/mesh_relay.rs`, published by
  `src/service_relay.rs`; `mesh.state` is unchanged) says the relay's state, the paired devices linked through
  the relay (`relayed`; `net.rs` marks a channel opened on relay halves, `Node::set_route`) and the refused
  paired devices with the reason (`refused`, `src/refusal.rs`): `Expired` (a binding signed for this channel
  whose end passed, with the whole days since), `Withdrawn` (none presented although a device key is kept),
  `OtherDevice` (a valid binding of another device key) and `Signature` (does not verify: changed, for another
  mesh key, an end too far ahead, unreadable). The reason is kept after the link ended (in memory, `Trust`) until
  the device proves its binding again, is paired anew or unpaired. Naming the reason changes nothing in what is
  accepted (OFFEN-PLAN 6.3c).
- Nothing is lent in the image (no `--jobs`, no `/data/ultar/jobs`, `mesh.share_compute` off). What this
  device computes itself of a run its own person asked for runs with the service's user.
* Linux only: a job over its memory limit may swap instead of being ended (no swap limit is set;
  the test switches swap off for its own group tree; the Ultar kernel has no swap).
* A job's processor time is not bounded apart from the time limit (no `cpu.max`).
- "Send to device" sends one file: several files at once, a folder and a drive are not sent; the entry is in
  the Files window's context menu only (not on desktop icons) and has no approved board.
* The helper's `send_file` waits for the person in the Files window (up to ten minutes). Since 2026-12-21 it says
  so first (`agent.progress` `Waiting("send_file")` and the card "needs you", as before a system dialog) and sends
  nothing when the person stopped the request meanwhile. `ultar-agentd` `tests/send_file.rs` drives the tool against
  the launcher's real hand-over code (`ultar_launcher::handover::Handover`) under the shipped bus policy: the stand-in
  mesh redeems the ticket and reads exactly the chosen file; cancelled, stopped or a place outside the areas sends
  nothing (Linux, 2026-12-21; counter-check without the waiting note → red). Not run with the launcher process, the
  real Files window or on a device.
* Files itself is trusted to report the person's choice (as it is for `files.picked`); it is still not
  drawn in the compositor's trusted frame.
* The administrator's rule (`launcher.*`) includes `launcher.choice` and `launcher.files`; it still cannot
  make a ticket for itself.
* If the broker drops the launcher's answer (a policy without `pass_fd`), the hidden part file stays until the
  mesh's or the launcher's next start or 24 hours.
* The phone shell names its app in front right before it hands over, as the desktop does; what the app itself
  reported counts, so its file and its draft travel from the phone too (`ultar-mobile/tests/handoff_flow.rs`).
* Ultar Office says nothing itself: its starter and its file window tell the mesh which document it opens or saves
  and offer the file (`ultar_pick::opened`, `external/ibis-office/README.md`, "Continue on another device"). Its
  unsaved changes and the place in the document stay on the device – the program gives them to nobody. The browser
  reports its page since 2026-12-23 (`ultar-web.md`).
* A draft is what a save would write. A workbook or document whose format cannot be written, and one of more than
  32 MiB, has none: then the saved file goes, as it is.
* The gesture arms the next offer the mesh redeems, whichever app made it; the mesh redeems the one of the
  activity in front. An offer stays until the launcher restarts (it is a place, no open file).
* The place in the file is said when the person stayed 0.7 s at it. Until 2026-12-24 the editor would not have opened
  a file with a place behind its name, until 2026-12-25 the word processor would not: `#b12` counted as part of the
  name, so a document that was handed over did not open at all.
* An app asks the launcher on its window's thread when it shows another file (at most 300 ms).
- A speaker or TV is found and paired but has nothing it can be handed. Remote view:
  `docs/integration/remote-view.md` (whether `Config::remote_view` is still off: unchecked at 4eee87dd).
- Computing jobs have no bus call (unchecked at 4eee87dd).

## Verification

Linux (x86-64; last recorded run 2026-12-10, `cargo test --locked -p ultar-mesh` whole: 140 tests – library 55,
`binding` 11, `calls` 5, `calls_process` 1, `clip` 9, `clip_e2e` 1, `files_gate` 7, `handoff` 10, `job_cell` 2,
`media` 5, `model` 3, `network` 5, `pairing` 6, `process` 4, `relay` 3, `remote` 2, `view` 11; 137 on 2026-12-04):

- Binding: `src/binding.rs` 4, `src/trust.rs` 2, `tests/binding.rs` 14 (twelve with wired nodes, two over real
  sockets and the real Noise channel with the account service's file); `ultar-cloud` 3 (format, signature, end),
  `ultar-accountd` `mesh_bind` 5 (write, follow, withdraw, 90-day end and renewal).
- End of a binding (6.3b, Linux on server1 21.12.2026, `cargo test -p ultar-mesh` whole green, library 56): the
  time is set, so each end is checked from both sides – one second before it the link holds, at it the
  channel is named to close (`an_ended_binding_ends_the_link_and_a_renewed_one_holds_it`); a renewed binding
  sent on the open link keeps it; over real sockets `Runtime::check_bindings` closes the channel at the end and
  every channel when the own file is withdrawn (`an_ended_or_withdrawn_binding_closes_the_channel`); an end
  beyond 90 days and a day, a moved or dropped end, v1 after 2027-03-21 are refused (unit tests). QEMU (TCG,
  Ultar kernel 0.9.8, 2026-12-21, branch at b2e93e2): the static test program `tests/binding.rs` 14/14 on the
  Ultar kernel, real sockets included (`tools/kern-test/qtest.py`); not the services in the system image.
- Channel proof (6.3b, Linux on .163 21.12.2026): `tests/binding_fresh.rs` – once a device signed a channel, an
  unsigned link, a proof of an earlier channel (a copy) and another device key's proof are refused, the right
  one holds again; before any proof the link counts as before (counter-check); over the real Noise channel both ends share the handshake hash and the signature holds
  (`a_real_channel_is_signed_over_its_handshake_hash`); `ultar-cloud` layout vector, `ultar-accountd` `mesh_bind`.
- Relay and server: server `src/mesh_binding.rs` 4, `src/migrate.rs` 1, `tests/verbund_binding.rs` 7 (6.3b: ended →
  `binding_expired`, further ahead than 90 days → refused, 90 days accepted, v1 by the date of the run; an admitted
  relay connection ends with its binding after 3 s with `binding_expired`; valid →
- Settings (UI-6, Linux 2026-12-21): `apps/ultar-settings/tests/mesh_reason.rs` – relay row in every state,
  refused device with reason and "Pair again" (counter-check: without `mesh.relay` it stays a device in reach),
  the pairing dialog's QR code read back from the rendered picture with a QR reader (counter-check: no code
  before the dialog), the phone's scan button (none in the wide dialog); `apps/ultar-camera/tests/board_qr.rs`
  reads the QR codes of the boards (counter-check: the drafts' sample pattern is no code).
  entered; missing, empty, another account, unknown device key, another mesh key, cut, changed, too long,
  another device than the token's → refused without an entry, each over HTTP and relay; removed device; entry
  without a voucher); mesh `src/relay.rs`, `tests/relay.rs` 3 (sends it and meets; without the file no
  sign-in; a refusal is not repeated, a new file at once); `cloud-e2e` `mesh_binding` 1. `live_server.rs`
  (against the real server) sends the statement but has not run.
- `tests/remote.rs` (2): acting on another device.
- Jobs:
* `ultar-launcher/tests/jobs.rs` (10; **Linux, as root, with a group tree of the kernel** – elsewhere
  each test says "NOT CHECKED" and checks nothing): result comes back; a file of the host every user
  may read is not there, nothing is writable but `/tmp`, user 50000, second process of its own
  process space, only `lo`, no `/areas`, no `/run`; the time limit ends the cell; a job over its
  memory limit is ended; what a job leaves running ends with its cell; stop by its caller only, and
  by the shutdown; places are bounded; what is not a closed regular file of the folder is refused;
  over a real broker only an identity with `launcher.jobs` runs and stops jobs; and – everywhere –
  without a cell the job is refused and does not run bare.
* `ultar-launcher/src/jobs_tests.rs` (6): the table's bounds, the answer per kind of end, the folder
  rule, the output bound, the isolation features, the shipped files (ids range, policy).
* `ultar-mesh/tests/job_cell.rs` (2; two runtimes on real sockets, a stand-in for the launcher's
  cells): no cell and "cannot build one" → refused, the asking device computes itself; with cells
  the result comes from the lending device; the asking device leaves → its cell is stopped, nothing
  remembered.
- Files:
* `tests/real_launcher/` (2026-12-24, 6.1c, 6.5b): two devices, each with the programs `ultar-launcher` and
  `ultar-mesh` as processes and the shipped bus policy – a file chosen in Files arrives, also after the launcher
  there ended hard and started again; the document of the editor goes on at its line in the editor there; a computing
  job runs in a real cell (root and the kernel's group tree only).
* `ultar-launcher/tests/handover.rs` (11): without a ticket nothing (a place, an empty or made-up ticket);
  a ticket made for another service nothing; the file under the name was swapped after the choice – the chosen
  one is sent; a second use nothing; after its time nothing (`a_ticket_whose_time_is_over_gives_nothing`);
  no ticket for a folder, the trash, a path outside; 16 at once; the picker's ticket (no descriptor for the
  asker, cancelled, a folder); an app cannot redeem, neither an app nor the mesh can make one.
* `ultar-launcher` unit test on the shipped policy: only the mesh sends, only Files speaks for the choice, no
  ticket for a service that may not send or for the caller itself.
* `ultar-mesh/tests/files_gate.rs` (5), two devices with real brokers and the launcher's real code: the file
  the person chose in Files arrives; the mesh naming a place, an activity with a file, another service's
  ticket send nothing; a ticket is good once.
* `ultar-files`: `tests/send.rs` (5 since 2026-12-10; one goes through click, secondary click and the keys of
  the open menu to "Send to device ▸ phone", one checks the entry's words in ar/en/de) and one unit test of the
  device list. `ultar-busd` `policy_tests.rs`:
  who may make, redeem and pass on a ticket. `cargo test -p ultar-mesh -p ultar-agentd`: green.
- The open file with the activity: `ultar-mesh/tests/files_gate.rs` has 7 tests, two paired nodes, on each a real
broker with the launcher's real code: `the_file_open_in_an_app_goes_with_its_activity_when_the_person_hands_over`
(the editor gets the file from the picker – the test is the Files window –, offers it through
`ultar_pick::offer`, nothing before the gesture, then the 60 000 bytes arrive in the other device's downloads
and are opened by their `files://downloads/…` URI; a second send without a new gesture: nothing) and
`an_app_gets_no_offer_for_a_file_it_was_not_handed` (a file of the areas nobody chose for it, a file outside,
a folder, a device; a named place or a made-up id as the activity's file). `cargo test -p ultar-mobile
-p ultar-desktop -p ultar-agentd`: green.
- Surfaces, 2026-12-10 (Linux): `ultar-verbund` 4; shell `ultar-desktop` `tests/mesh.rs` 3 and `mesh_clicks.rs` 7;
  Settings `tests/mesh.rs` 11; phone `ultar-mobile` `mesh_e2e` 1, `clicks` 17, `handoff_flow` 1, `dialog_clicks` 5,
  `mesh_conformance` 3 – all green.
- Under faults (OFFEN-PLAN 11.16): `tools/verbund-chaos/chaos.sh` drives today's mesh since 2026-12-24 – five devices
  in network spaces of their own (four at home, one away), each with the program `ultar-mesh` and a bus with the
  image's rules, and the real account server with its relay. Distributed jobs are computed while devices are killed,
  a cable is pulled, the relay dies, lines lose and corrupt packets, devices are switched off; pairing, rights and
  attacks besides; since 2026-12-25 also twelve restarts seen from both ends, a device that leaves the house and comes
  back, and a hundred seconds of silence. Results by date: `tools/verbund-chaos/ERGEBNIS.md`.

Counter-checks (each fault built in, the named test red, then taken back):

| Fault | Test that went red |
|---|---|
| `Handover::send` does not compare the service | `a_file_is_sent_only_against_the_ticket_of_the_persons_choice` |
| `Handover::send` keeps the ticket after use | the same |
| tickets never expire | `a_ticket_whose_time_is_over_gives_nothing` |
| `Purpose::Edit` opens without `O_NOFOLLOW` | `to_edit_an_app_gets_exactly_the_chosen_existing_file_for_reading_and_writing` |
| a ticket may be made for the caller itself | `by_the_shipped_policy_only_the_mesh_sends_and_only_files_speaks_for_the_choice` |
| `app.editor` gets `launcher.file_ticket` in the shipped policy | `a_ticket_for_sending_a_file_is_made_for_the_persons_choice_and_redeemed_by_the_mesh` |
| every app (`app.*`) may call `launcher.pick` in the shipped policy | `open_files_come_from_the_launcher_alone_and_only_with_three_answers` (now `…_with_four_answers`) |
| a picker window of Files may send | `a_picker_window_sends_nothing` (`ultar-files/tests/send.rs`) |
| the item menus of Files keep the selection of the last build (no `sync_menus`) | `the_context_menu_sends_the_one_selected_file_to_the_chosen_device` (`ultar-files/tests/send.rs`), `the_menu_of_a_package_just_clicked_offers_install` (`ultar-files/tests/foreign.rs`) |
| the mesh opens a path itself when the gate refuses | `the_mesh_sends_nothing_the_person_did_not_choose` (`ultar-mesh/tests/files_gate.rs`) |
| the descriptor's device and inode are not compared | `an_app_offers_only_a_file_the_person_chose_for_it_…` (launcher), `an_app_gets_no_offer_for_a_file_it_was_not_handed` (mesh) |
| an offer goes without the person's gesture | `an_app_offers_only_…` |
| the gesture is not used up | `an_app_offers_only_…` |
| a file chosen for one app counts for every app | `an_app_offers_only_…` |
| `file_discard` removes a file that is not empty | `a_new_file_the_app_does_not_want_is_removed_while_it_is_empty` |
| a save that was given up replaces the file all the same | `saving_into_a_file_handed_over_replaces_it_whole_or_not_at_all` |
| `Kept::save` writes in place when the launcher refuses | `an_app_saves_through_the_launcher_and_a_refused_save_leaves_the_file_whole` |
| every app may say "the person asked" (policy) | `an_app_proves_its_file_by_descriptor_and_only_the_shell_and_the_helper_let_it_go` |

On a device without a hand on it (6.1a, 6.1b, 6.1c, 6.5a, 6.5b, 6.10): `tools/kern-test/geraet-verbund.sh`, also part of the
phase `geraet` of `tools/geraet-lebenszyklus`. The tests themselves (`tools/kern-test/verbund-proben.sh`: `handover`,
`handover_apps`, `jobs`, `files_gate`, `files_gate_ends`, `real_launcher`, `clip_e2e`, built static) run against the image's
`/usr/bin/ultar-launcher` and `ultar-mesh` (`ULTAR_TEST_PROGRAMS`, `ULTAR_TEST_HELPER`), on the data disk, with a group of their
own below `cells` (`ULTAR_JOBS_TREE`); expected: `GERAET-VERBUND: ALLES OK`. `tools/kern-test/geraet-gegenstelle.sh` is a second
device beside the running system (the image's mesh with a key of its own; launcher, dialog and account are stand-ins of
`examples/verbundchaos`): it pairs with the code Settings shows, sends a file, copies a text and comes back without its
binding, so that the real windows can be looked at with one machine (6.3c, 6.10). Both run first in the emulator
(`geraet-verbund-vm.sh`, gate GERAET-VERBUND). Not run on a device yet.

QEMU, on the Ultar kernel: `ultar-launcher/tests/jobs.rs`, built static, with `ULTAR_TEST_HELPER` and
`ULTAR_JOBS_TREE=/sys/fs/cgroup`: 10 of 10 (2026-12-04).

Device (Beelink): 2026-12-04 `jobs` 9 of 10 (the tenth failed at "only `lo`", corrected in the kernel since).
2026-12-05, image `634cfaa4` (`docs/STAND.md`): `fd_pass` 5 of 5; `jobs` one after another 10 of 10, in
parallel 3 of 10 (the tests took each other's cells away, `ultar-launcher.md`); `files_gate` 6 of 7 – the seventh breaks off because `symlink()` in `/tmp`
gives `EPERM` outside a cell.

The folder for received files (Linux, 2026-12-10): `tests/inbox.rs` 2 (`the_person_chooses_a_folder_of_their_areas_and_it_is_kept` – the real `ultar-mesh` on a real bus: set, refused places, kept across a new start, back to the downloads; `a_mesh_with_a_folder_of_its_own_offers_no_choice`), `files_gate` `a_received_file_lies_in_the_folder_the_person_chose` (two nodes, the launcher's real hand-over code: the file lies in `documents/Vom Telefon`, nothing in the downloads), `ultar-launcher` `tests/handover.rs` `a_received_file_lies_in_the_folder_the_person_chose` (chosen folder; gone or a link → the downloads; places outside the areas refused), `ultar-bus` `only_a_folder_of_the_persons_areas_takes_received_files`, Settings `tests/mesh_inbox.rs` 4 (clicks: Change → picker → `mesh.set_inbox`, refusal said, Cancel, no row without the choice). Counter-checks: the gate names no folder → the `files_gate` test red; the mesh takes any place → `inbox.rs` red; the launcher ignores the folder → `handover.rs` red; Settings ignores the picker's answer → 3 of 4 `mesh_inbox` red.

Branch `offen/fn6-verbund-netz` (Linux, 2026-12-21; `cargo test -p ultar-mesh` whole green, clippy `-D warnings`,
`ultar-check all` without findings):

- 6.11: `tests/files_gate_ends.rs` 3 – `a_handed_over_file_opens_at_the_same_line_on_the_other_device` (`#line=3`
  on the kept `files://downloads/…` URI), `a_part_file_left_by_a_mesh_that_ended_goes_when_it_starts_again`,
  `a_large_file_is_hashed_off_the_service_loop` (3 MB with an 64 KiB bound: no frame before the hash, then the
  file arrives whole; taken back while hashing: nothing is offered); `src/handoff.rs`
  `a_kept_file_opens_at_the_place_the_sender_named`; `ultar-launcher` `tests/handover.rs`
  `a_restarted_mesh_removes_the_part_files_it_left`. Counter-checks: without `kept_uri` and with ticket 0
  refused by the launcher the first two went red.
- 6.1b: the link tests (`files_gate.rs`, `ultar-launcher` `handover.rs`, `handover_apps.rs`) make links
  through `link()`: where the tree forbids links they stop with „NICHT GEPRÜFT“ and name `TMPDIR` on the data
  disk instead of an unclear `unwrap` (`std::env::temp_dir` follows `TMPDIR`).
- 6.3c: `tests/binding.rs` (refused, paired anew, a stranger is no refused pairing), `tests/inbox.rs`
  `the_mesh_says_whether_it_uses_a_relay_and_whom_it_refused` (the real program retains `mesh.relay`).
- 6.3b in part: `tests/network.rs` `a_withdrawn_binding_ends_the_standing_channel` (real sockets; without
  `follow_binding` red).
- 6.10: `tests/clip_e2e` step 6 (real compositor with a lock screen: copied while locked, pasted after the
  unlock; without the held entry red); 6.9: `ultar-notifyd` `tests/mirror.rs`.

Two machines, Ultar kernel in QEMU (6.2; `tools/kern-test/verbund-zwei.sh`, a step of `ci.sh`; driver
`examples/meshpaar.rs`), 2026-12-24: each boots the kernel, `ultar-mesh` runs as its own user behind the image's
firewall and bus policy, both hang in one virtual network. They find each other by broadcast, pair with the code, a
3 MB file arrives, the mesh on one of them is killed and started again and a second file arrives without a new code; of 3443 frames between them none
holds the plain text. `VERBUND-ZWEI: ALLES OK`. Not in it: the account server, a relay, Wi-Fi, real hardware.

Not run: Files, helper, shells and apps together as processes; two real devices.

## Open

- see OFFEN-PLAN 6.1b – the link test of `files_gate` on the device (3.13: `symlink()` in `/tmp`).
- see OFFEN-PLAN 6.1c – launcher and mesh together as real services on the device (Linux: `tests/real_launcher/`).
- see OFFEN-PLAN 6.2 – two real devices.
- see OFFEN-PLAN 6.3a–6.3e – roll out the statement on the real server; freshness; relay state in Settings.
- see OFFEN-PLAN 6.4 – "continue there" on two devices (Linux: two services, the launcher's code, the apps).
- see OFFEN-PLAN 6.5a–6.5c – `jobs` in parallel and a lent job on the device; nothing is lent in the image.
- see OFFEN-PLAN 5.12.
- see OFFEN-PLAN 6.13 – pairing by a QR code: remainders.
- see OFFEN-PLAN Abschnitt D.

## History

- 2026-11-24: first version; replaces `ultar-verbund` (v1). Decisions: a device met through the relay is not
  trusted because of the account (v1 trusted every device of the same account; the server could otherwise add
  a device to the person's mesh) – the six-digit code is still needed once; ports 47810 instead of v1's
  47800/47801; without `--share` nothing can be sent, without `--jobs` no job runs.
- 2026-12-04: mesh key bound to the device identity; the relay asks for the statement; jobs in a cell; files
  through the launcher.
- 2026-12-05: a file is sent only against a ticket of the person's choice (before, the mesh could name any
  file of the areas); the open file travels with the activity.
- 2026-12-10: the folder for received files (`mesh.inbox`, `mesh.set_inbox`, Settings › Mesh); before, every
  received file went to the downloads.
- 2026-12-11: the pairing code as an address a QR code carries (`PairJoin::link`); the camera reads it and
  Settings open the join dialog filled in.
- 2026-12-21: two devices that dial each other at once (`--peer` on both) kept no channel when each took the
  other channel last: each kept its newer channel and closed the other one, and `--peer` was dialed only once
  (CI outlier of the helper test `ultar-agentd/tests/together.rs`, OFFEN-PLAN 7.28). Now both keep the channel
  of the smaller id, and a known address is dialed again while unlinked; test
  `tests/network.rs` `two_devices_that_dial_each_other_at_once_keep_one_channel` (red on the old code).
- 2026-12-21: large files hashed off the service loop, the place in the file on a kept file's URI, part files
  of a mesh that ended removed at its next start (6.11); `mesh.relay` (6.3c); a withdrawn binding ends standing
  channels (6.3b in part); an entry of another device that comes while locked waits for the unlock (6.10).
