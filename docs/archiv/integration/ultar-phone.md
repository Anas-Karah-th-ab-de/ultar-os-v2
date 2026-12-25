# ultar-phone – the phone app, the call contract, the call screen

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (cameras without MJPEG, branch `offen/w4-treiber`) · 2026-12-23 (the band over the lock screen with the real call service, branch `offen/prod-fremd`, QEMU/KVM) · 2026-12-13 · modem line ignores released calls until the modem drops them: branch `fix/hw9-befunde` on `main` d31cb1b54 (TELEFON on the Ultar kernel 60/60, before 39/40) · before: 2026-12-10 · checked against `main` 66d11fd0 (phone settings and ringtone: `main` bccfa3bb with branch `claude/project-thread-6cyy4s`; vibration: `main` e65fb01f with that branch) · Evidence: Linux (`cargo test -p ultar-phone`, `-p ultar-call`, `-p phone-e2e`, `telefontest` on the host, 2026-12-10); QEMU (`tools/kern-test/telefon-e2e.sh`, `pcm-e2e.sh`, `kamera-e2e.sh`, called from `ci.sh`; last recorded runs 2026-11-24/25); on a device: not run

## Purpose

The phone app (`apps/ultar-phone`, app id `phone`) with the boards PhoneDial, PhoneIncoming, PhoneInCall
(DESKTOP-SPEC §12.2; clicks `account.copy`, `win.*`, `phone.*` of `docs/ui/CLICKS.md`), the bus contract `call.*`
of the call service `ultar-calld`, calls between Ultar numbers end to end, the camera in a call, and the call
band above the lock screen.

## Structure

| Part | Where | Content |
|---|---|---|
| Bus contract `call.*` | `system/core/ultar-bus/src/messages/call.rs`, `call_requests.rs` | topic `call.state` (retained: both ways' availability, own number, ≤ 2 live calls, last ended call, audio), 16 calls `call.dial/answer/decline/hangup/hold/mute/output/dtmf/video/camera/share/text/log/forget/block/snapshot`, typed `CallError` as `ErrorCode::Service(code)`, limits (`MAX_CALLS` 2, number 32 B, text 160 B, log 200, blocked 256), `check_number`, `check_text`, `is_emergency` |
| Call service | `system/services/ultar-call/src/{line,session,session_cmd,calllog,service,fake,ultar_line}.rs` | `Line` (one per way) + `AudioRoute` + `Clock` traits; `Session` state machine (dialing → alerting → active ⇄ held, ringing / waiting, ended with `End::{Local, Remote, Declined, Missed, Busy, Blocked, Failed(Failure)}`), emergency numbers without SIM/service, hold-on-dial, swap, answer-and-hold / answer-and-end, third call refused (logged missed), blocked numbers declined unheard, mute reset after the last call; `Service` (bus loop: registers `call`, answers, publishes `call.state` on change, polls lines every tick); `fake::{FakeLine, FakeControl, FakeAudio, ManualClock}` test double; `UltarLine` adapts a `CallBackend` (`E2eCall` of §8, or `MockCall`) as the Ultar-number line. |
| Phone app | `apps/ultar-phone` (lib) | `model` (pure state), `view` (ultar-ui widgets + tokens only; wide/medium = boards, compact = one column with Call/History tabs), `app::PhoneApp` (events, clicks, rebuild with focus/hover kept, toasts, held backspace, timer), `port::{CallPort, BusPort, Host}`, `locales/{ar,en,de}.ftl` (152 keys, Arabic reference) |
| Call screen right | `platform/ultar-surface` (`Role::CallScreen` = 8, `Rights::CALL_SCREEN` = 64, `ALL` = 127), `platform/ultar-compositor` (`ui.call-screen` in `PERMISSION_NAMES`, rank 7 above the lock, full screen, shown while locked) | see §4 |
| E2E crate | `tools/phone-e2e` | phone app ↔ real broker ↔ call service + fake line (apps may not depend on services; tools may) |
| Conformance | `tools/design-conformance/phone_manifest.py`, `design/conformance/phone.tsv`, `apps/ultar-phone/tests/design_conformance.rs`, `run.sh` | 83 board elements (55 of the call boards, 28 of *PhoneContacts*/*CompactContacts* since 2026-12-21): presence, size ±1, fill/border colour ±16 |

### Wiring

1. **Bus policy** (the call service and the phone app):
   ```toml
   [[rule]]
   identity = "system.calld"
   register = ["call"]
   publish = ["call.state"]
   [[rule]]
   identity = "app.phone"
   call = ["call.*"]
   subscribe = ["call.state"]
   ```
   Only the phone (and later the lock screen's call banner) may call `call.*`: `call.log` and
   `call.state` carry numbers and names.
2. **Call service daemon:** `ultar-calld` (`rootfs/etc/ultar/services/call.toml`), with the Ultar line
   (`--account`, "Ultar-number calls" below) and the modem line (`--modem`, `ultar-ril` `bus::ModemService`,
   contract `ultar_bus::messages::modem`).
3. **App glue:** in the app's binary (`bin/ultar-phone.rs`; apps may use `platform/ultar-surface`,
   `tools/check-layers.toml`):
   `PhoneApp::new(Look{lang, theme, mode, size}, port.snapshot()?, BusPort::new(client, timeout), host)`;
   feed `app.handle(event)`, `app.set_state(state, now_ms)` for every `call.state` from
   `BusPort::states()`, `app.tick(now_ms, wall_s)` at least once a second and at `ui().next_wake()`,
   `app.set_utc_offset(s)`; paint `app.ui()`. `Host` = clipboard (`account.copy`), window
   operations (`win.*` – the app draws its own header like the board: protocol request `ClientHeader`,
   right `ui.client-header`), open the phone settings (`launcher.start` to Settings, `ultar_phone::launch`;
   the bus rule `app.phone` carries `launcher.start` and the `contacts.*` calls).
4. **Call screen:** not the app's (since 2026-12-04, OFFEN-PLAN 7.4, security rule S-7). The
   system dialog service `ultar-sysdialog` (user 815, `ui.call-screen` in the fixed compositor
   rights file) follows `call.state` and shows the band on a `Role::CallScreen` surface while a
   call rings or waits: name or number, "Answer" (`call.answer`), "Decline" (`call.decline`);
   it goes as soon as the call no longer rings. The app shows a ringing call in its own window
   only and asks for no call screen. Code: `platform/ultar-desktop/src/dialog/call.rs`,
   `src/app/sysdialog_call.rs`; tests `platform/ultar-desktop/tests/call_band.rs`.
5. **Contacts:** the phone is where the person keeps them – list, search, add, change,
   remove, call; names of known numbers in the history, the suggestion and on the call screens. They
   are stored by the contacts service (`docs/integration/ultar-contactsd.md`, bus `contacts.*`);
   `HostOp::Contact` is gone.

### Call screen over the lock screen (compositor)

`Role::CallScreen` needs `Rights::CALL_SCREEN` (`ui.call-screen`, default deny). It is laid out
full screen and stacked above the lock screen (rank 7); while locked it is the only surface
besides the lock screen and the on-screen keyboard. Pointer and touch reach it (it can be
answered/declined); keys, IME commits and `Unlock` never do – the text target stays the lock
screen and `Unlock` needs a lock surface of the same client. Tests:
`platform/ultar-compositor/tests/call_screen.rs` (2), `ultar-surface` proto tests.

### Toolkit, window, real line, QEMU

| Point | Done |
|---|---|
| Toolkit gaps | `RadioLayout::Choices`, `TextField::end_action` + `fill_height`, `Tabs::pills`, `Button::tile` + `toggled` (ultar-ui wave 8, `tests/w8_phone_bricks.rs`, snapshots `tests/snapshots/phone-bricks/`). Phone: **55 of 55 board elements equal, 0 MISSING, 0 DIFFERENT**; no `phone/…` line in known-differences.txt; all 23 actions `ok` in coverage.toml. In-call controls are toggles (mute, output = loudspeaker, hold, video, share) with the board labels; `pressed` is announced. |
| Window | `tools/check-layers.toml`: apps → `platform/ultar-surface` ("compositor client API for app windows"). Protocol request `ClientHeader { surface, on }` (opcode 42 since the wave-8 integration), right `ui.client-header` (`Rights::CLIENT_HEADER` = 256, `ALL` = 511): no compositor title bar; refused without the right and for system dialogs; move, resize, snap, Alt+F4 and "not responding" stay with the compositor (tests `ultar-compositor/tests/call_screen.rs`). `ultar_phone::window::PhoneWindow`: toplevel with own header, input, damage-free full repaint, clipboard (`SetSelection` + `SendData`), min/max/close through `SetState`/close, call screen while ringing; `QueuedHost`. Test: `tools/phone-e2e/tests/window.rs` in a headless compositor. |
| Real line | ultar-ril: `tel::{build_manage_call, build_dtmf, build_mute}` (command ids `// VERIFY` on the A30 like the other NET/SS ids), `Engine::{hold_swap, dtmf, mute, release}`, `bus::ModemService` (`modem.*`, contract `ultar_bus::messages::modem`), daemon `--daemon --bus SOCKET` (ril.toml). ultar-call: `modem_line::{ModemLine, ModemAudio}`, `fake_modem::{FakeModem, FakeModemControl}` (test double of `modem.*`), binary `ultar-calld` (`--bus --log --modem --fake-modem --ultar --lang`), `rootfs/etc/ultar/services/call.toml` (user 829 `calld`, no kernel rights, `/data/ultar/calls`), `ids.toml`, `bus.toml` (sockets `calld.sock` group 829, `ril.sock` root), `bus-policy.toml` (`system.calld`, `system.ril`, `app.phone`). Persistent history: `logstore` (mode 0600, atomic temp+fsync+rename+dir fsync, ≤ 128 KiB, corrupt lines skipped and counted, fixed-seed fuzz), blocked numbers kept too, `call.clear` + menu item "Delete whole history". |
| QEMU | `tools/phone-e2e/examples/telefontest.rs` (broker, test-double modem, the real `ultar-calld --modem` process, the phone app) and `tools/kern-test/telefon-e2e.sh`, called from `ci.sh` (verdict `TELEFON: ALLES OK`). |

### Ultar-number calls end to end

The server only connects two numbers; it never learns keys, voice, pictures or who talked how long, and
keeps nothing (signalling: no log line, `ULTRAOS_LOG=warn`; TURN: random user tag, coturn without log file).

| Part | Where | What |
|---|---|---|
| Protocol | `ultar-call/src/e2e/{crypto,engine,pins}.rs` | hello (call id, ephemeral X25519, device Ed25519) → reply (own keys, signature over the transcript T = SHA-256 of both) → sealed confirm (caller signature, video flag, candidates); the callee rings only after both signatures check. HKDF-SHA256 keys per direction for signalling and media, ChaCha20-Poly1305 with counter nonces and a replay window. Keys pinned on first call (TOFU); a changed key shows a warning; both phones show the same 60-digit safety number (`call.state` `safety`, `key_changed`). Every server message is an opaque `{"to","type":"e2e","data"}`. |
| Network | `e2e/{stun,net,media}.rs` | STUN binding, TURN allocate/ChannelBind/refresh (RFC 8489/8656), direct and relayed candidates, probes pick the first working way; `relay_only` hides the own address; both sides relay-only meet relay to relay on the same server (coturn allows its own address as a peer, its firewall only the relay ports: `server/ultraos-server/DEPLOY.md` §5). |
| Voice / picture | `e2e/{audio,video}.rs` | 16 kHz mono 20 ms IMA ADPCM with jitter buffer; JPEG 320×240 in 1100-byte pieces, 12 fps. |
| Device key | `ultar-accountd` `link.rs` (`account.device_*`) | The device key never leaves accountd: calld asks for the signalling hello/answer, the public key, a signature over T (label `ultar-call-e2e-v1`, hash only) and TURN credentials. Policy: `system.calld` only. |
| Sound | kernel `gen_hda` + `svcdev/pcm.rs`, `ultar-call/src/pcm.rs` | `/dev/ultar/pcm` (path from `ultar-hal-system::seat_nodes::pcm_node`): 48 kHz 16 bit stereo running output and input rings, one opener, right `sound` (bit 12, `call.toml`). |
| Daemon | `ultar-calld --account [--pcm NODE]` | `BusDevice` + `E2eCall` as the Ultar line next to the modem line. |

### Camera and the other side's picture

| Part | Where | What |
|---|---|---|
| Kernel | `drivers/gen_xhci/uvc.rs`, `svcdev/kamera.rs` | USB Video Class 1.1/1.5 (rules in `drivers/kernel/uvc`, shared with the USB driver process), MJPEG, without it YUY2 or NV12: at attach only the descriptors (frame 320×240, else the smallest larger one); opening `/dev/ultar/kamera` (right `camera`, bit 13, one opener) negotiates VS_PROBE/VS_COMMIT at 15 pictures a second, selects the largest alternate setting that carries the payload (falls back when the bus refuses the bandwidth), queues 192 isochronous TDs (xHCI isoch TRBs, start as soon as possible) and puts frames together (frame id, end of frame, error bit); the reader gets the newest whole picture per `read` (a JPEG, or an uncompressed one behind a head of 16 octets, of which `ultar-camerad` makes a JPEG). The event ring has 1024 entries. |
| Call service | `ultar-call/src/camera.rs` | `Camera` reads the node without waiting, puts in the standard Huffman tables (cameras leave them out), decodes and scales to 320×240; `CallVideo` = camera (optional) + `PictureSink` (the camera's own JPEG goes on for the own picture, nothing is encoded twice). Without a camera a video call still shows the other side. `--camera NODE` (default from `ultar-hal-system::seat_nodes::camera_node`). |
| Bus | `call.picture` (`CallPicture{own, jpeg}`, ≤ 256 KiB, not retained) | published by `system.calld`, followed only by `app.phone` (bus policy). |
| Phone app | `src/picture.rs`, `view/call.rs`, `bin/ultar-phone.rs` | the other side's picture (`PixelArea`, 320×240) and the own camera's (in the small own card, made smaller to fit) appear with their first picture and go when no call is active; a burst of pictures shows only the newest of each. |

## Behaviour and limits

### Clicks (CLICKS.md → implementation)

`account.copy` → `Host::copy_text(own number)` + toast "Copied" (error toast if refused) ·
`win.min/max/close` → `Host::window` · `phone.way` → radio cards (mobile network unavailable
without modem, detail "SIM n" / "no SIM") · `phone.number` → LTR field, prefix `UOS-` fixed on the
Ultar way, Arabic-Indic digits converted, Ultar numbers grouped `XXXX-XXXX`, Enter calls ·
`phone.backspace` → one digit (with its dash); held `motion.long_press` → all ·
`phone.suggest` → newest named history entry containing the typed number · `phone.digit` →
appends; in a call with the keypad sheet open → `call.dtmf` · `phone.call` / `phone.call.video` →
`call.dial` (video only Ultar; disabled when the way cannot call, except emergency numbers on the
mobile network) · `phone.filter` → all / missed · `phone.settings` → the phone's own settings dialog (below) ·
`phone.callback` → dial back on the entry's way · `phone.entry.more` → menu Add to contacts
(the contact form with the entry's number, or the contact that has it), Block number (`call.block`),
Delete entry (`call.forget`) · `phone.accept` →
`call.answer{others: Hold}` · `phone.decline` → `call.decline` · `phone.decline.msg` → decline,
then dialog with three ready messages → `call.text` · `phone.mute` → `call.mute` (label becomes
"Unmute") · `phone.output` → menu of the present outputs (current checked) → `call.output` ·
`phone.keypad` → sheet with tones · `phone.hold` → hold / resume · `phone.video` → own camera on and off (a video
call that another device of the person answered has it off, 2026-12-24; [mesh-calls.md](mesh-calls.md)) ·
`phone.camera` → next camera (≥ 2 cameras) · `phone.share` → `call.share{on}`; the call service
asks the person in the system dialog (`sysdialog.permission`, `ScreenShare`, naming who would see
the screen, `dialog.permission.call_share`) and starts sharing only after a yes, shown in `call.state`
(OFFEN-PLAN 7.11; the app has no dialog of its own); again = stop, without a question · `phone.hangup` → `call.hangup`.
States: no modem / no SIM / no network / airplane / emergency only (info bar, emergency numbers
still dial), signed out / server offline, dialling / ringing / on hold, ended / remote ended
(duration) / declined / missed / busy / failed with reason (info bar + "Call again"), muted,
speaker (output menu), hold, keypad + DTMF, second incoming call (answer & hold, answer & end,
decline), held call with "Swap", failed requests as danger toast with the reason.

### Phone settings and the ringtone (since 2026-12-10, OFFEN-PLAN 11.11)

The gear (`phone.settings`) opens the phone's own settings dialog (`src/ring.rs`, `src/view/ring.rs`):

| Part | What it does | Contract (`call.*`, `system/core/ultar-bus/src/messages/call_prefs.rs`) |
|---|---|---|
| Ringtone | Classic, Soft, Digital, Silent; choosing one plays it for a moment | `call.set_prefs`, `call.ring_test` |
| While "Do not disturb" is on | nobody rings / a number that called within 15 minutes rings the second time (default) / everyone rings; a call always shows | `call.set_prefs` (`QuietCalls`) |
| Ring on my other devices | on (default) / off: a ringing Ultar call is offered to the person's paired devices only when on | `call.set_prefs` (`other_devices`) |
| Vibrate when ringing | on (default) / off; shown only on a device with a vibration motor (`can_vibrate` in the answer of `call.prefs`); turning it on gives one short pulse (300 ms) | `call.set_prefs` (`vibrate`, contract version 2) |
| Blocked numbers | the list with "Set free" per number, a field to block one more | `call.blocked`, `call.block{on}` |
| App rights | one button to Settings › Apps (`settings://apps/phone`) | – |

Decisions (made in the thread for best security and performance, owner's order of 2026-12-10):

- **The call service owns it.** Preferences and the block list live in `ultar-calld` (a small file beside
  the call log, mode 0600, bad file → defaults); only the phone app may read or change them (`call.*`). A
  change takes effect at once, as on other phones; a refused change shows why and keeps the old value.
- **The lines are the device's, the list is the person's** (since 2026-12-25, OFFEN-PLAN 1.6,
  `architecture/adr-personen.md`; `ultar-call/src/service_person.rs`). A call rings for whoever is in front. The list of
  calls, the blocked numbers and the preferences lie in `people/<account>/` below the service's folder; the first person
  in front keeps what the device had before. While nobody is in front a missed call waits for whoever signs in next, and
  a number that anybody here blocked does not ring. Who signs out ends their calls – nobody hears the one who comes next –,
  except an emergency call. A removed account's list goes. Tests `ultar-call/tests/person.rs`.
- **Tones are made, not files.** The ringtone is synthesised in the call service (16 kHz mono, 8 ms fades,
  made 120 ms ahead of the clock) and played through the sound server as a stream of class `ring` (right
  `audio.ring`): it goes over music and pauses for a call's voice. Without a sound server the ringer runs
  quietly; a `call.ring_test` ends by itself.
- **"Do not disturb" is read, not copied.** `ultar-calld` reads `notifications.do_not_disturb` through
  `settings.get` when a call rings.
- **Vibration through the power service, every pulse ends by itself.** A ringing call that rings through
  (the same rule as the tone, "Do not disturb" included) vibrates 1 s on, 1.5 s off (`ultar-call`
  `buzz.rs`) by calling `power.vibrate { ms }` (policy: only `system.calld`). `ultar-powerd` writes the
  pulse to the motor (`ultar-hal-system` `vibrator.rs`: `timed_output/vibrator/enable`, or an LED class
  device `vibrator*` with `duration` and `activate`); the kernel ends each pulse by itself (at most 5 s), so a
  call service that hangs never leaves the motor on. `ultar-devd-seat` gives the control files to group 819
  (`vibrator_group` in `rootfs/etc/ultar/devd-seat.toml`), owner root, mode 0660. Answering, declining or the
  call ending cuts the pulse that is on. A device without a motor answers `present: false` and is not asked
  again during that call.

### Contacts (boards *PhoneContacts*, *CompactContacts*; OFFEN-PLAN 1.8, UI-6 2026-12-21)

`src/view/contacts.rs`: on a wide surface the page Contacts takes the whole body – the list at the start
(heading with "New contact", search, the contacts grouped by their first letter as rows, `phone.contacts.open`),
at the end the page tabs Dial / Calls / Contacts (`phone.tab`) and the card of the chosen contact: picture,
name, number, "Ultar number · encrypted" for an Ultar number, Call (`phone.contacts.call`, the way follows the
number), Video call (`phone.call.video`, only for an Ultar number), the last call with this number from the
history, Change (`phone.contacts.edit`) and Remove (`phone.contacts.remove`, asks first; calls stay in the
history). The dial surface keeps the board *PhoneDial* (the button beside the history leads to the contacts).
Compact: the tabs, the search, the grouped list and "New contact" at the end of the page; a contact opens as a
page with Back (`Click::ContactClose`, not on the boards). A new contact is chosen at once after saving.

### Limits

- Samsung-IPC ids of SS_MANAGE_CALL (0x0C07), CONT_DTMF states and SND_MIC_MUTE (0x0901) are from
   libsamsung-ipc naming and must be checked on the A30; IPC has one release for all calls
   (`Engine::release` checks the index, then releases). Speaker routing of the modem path is not in
   the modem contract (output = earpiece on the mobile network).
- The contacts surface is not on the design boards and has no rows in `docs/ui/CLICKS.md` (its clicks have no
  action name); not looked at on a real screen.
- The permission prompt for screen sharing is the system dialog's, asked by the call service (OFFEN-PLAN 7.11);
  the app has no dialog of its own (`tests/clicks.rs` `in_call_controls`). `call.text` is unsupported by both real
  lines (as of 2026-11-24; not checked again).
- Vibration: a motor behind an input device with force feedback (mainline phones) is not driven; no
  vibration pattern per contact, no vibration for messages or notifications. Not felt on a device.
- The ringtone on a real device (speaker, loudness, the `ring` class over music) has not been heard.
- Cameras without MJPEG give YUY2 or NV12 up to 1280×720 (2026-12-24; other codes – UYVY, H.264, grey – are not offered). A
  camera that streams over a bulk endpoint works, too. Both only with the scripted camera (`kamera-e2e.sh`,
  `kamera-usb.py bulk|yuy2|nv12`), never with a real one.
- Arabic texts were written by the agent, not reviewed by a native speaker.

## Verification

- `cargo test -p ultar-phone`: unit tests (model, clicks, port, when, app), `tests/clicks.rs` (every
  phone/call CLICKS entry by real pointer/keyboard input), `tests/states.rs`, `tests/render.rs` (3 surfaces ×
  ar/en × dark/light × 1280×800 / 360×720), `tests/design_conformance.rs` (55 of 55 board elements equal).
- `tests/contacts_board.rs` (9, Linux 2026-12-21): the app with the boards' contacts has every `phone.*`
  element of *PhoneContacts* and *CompactContacts* (docs/ui/CLICKS.md) with its accessible name (counter-check:
  without a chosen contact the card's buttons are missing), and one test per new action; `tests/contacts.rs` (9)
  follows the new layout.
- Call service: unit tests (session, log, fake, lines, crypto, replay, STUN, ADPCM, engine, media over loopback,
  camera) and `tests/service.rs` over a real broker; `tests/modem.rs`.
- `tools/phone-e2e`: phone app ↔ real broker ↔ call service; `tests/window.rs` (fake launcher);
  `examples/telefontest.rs`.
- `platform/ultar-desktop/tests/call_band.rs` (the band of `ultar-sysdialog`).
- End to end against the real server:
`server/cloud-e2e/tests/calls.rs` (two devices against the real server: video call, both hear the other's
tone, see ≥ 10 pictures, same safety number, server database unchanged); `tests/live_call.rs` (ignored; through
the release server's TURN relay); `tools/kern-test/pcm-e2e.sh` (in `ci.sh`: `PCM-E2E: ALLES OK`, the tone
reaches QEMU's speaker, input recorded at the card's pace).
- `tools/kern-test/telefon-e2e.sh` on the Ultar kernel (QEMU, 2 CPUs, OVMF): `TELEFON: ALLES OK` in 4 of 4
  runs (2026-11-24); it uses a test-double modem and does not show the band above the lock screen.
- `tools/kern-test/desktop-e2e.sh` (in `ci.sh`): while the session is locked a call comes in at the real
  `ultar-calld --modem` (stand-in modem `modemdoppel`, commands over the console). The band shows over the lock
  screen; Decline reaches the modem (`MODEM: frei`), a second call is answered (`MODEM: 1 Active`), and the session
  is still locked after both (QEMU/KVM, 2026-12-23, `DESKTOP: ALLES OK`).
- Camera:
`tools/kern-test/kamera-e2e.sh` (in `ci.sh` without a camera: the node is absent; with
`KAMERA_USB=046d:08e5` a real camera passed into QEMU). Real run 2026-11-25: Logitech C920 through
usbipd → WSL → QEMU `usb-host` (`KAMERA_HOSTOPTS=isobufs=32,isobsize=64`): 12 whole pictures in 8 s,
none broken, no transfer errors; the low rate is the usbip path (whole frames lost on the way), not
the driver.
- Not run: on a device; with a real modem.
- 2026-12-10, Linux (`main` 66d11fd0): `cargo test -p ultar-phone` 73 tests green (unit 25, `clicks.rs` 20,
  `contacts.rs` 9, `states.rs` 13, `window_size.rs` 4, `render.rs` 1, `design_conformance.rs` 1); `cargo test -p
  phone-e2e` 3 green (`e2e.rs` incoming → answer → hold → end over a real broker and call service, `window.rs` in a
  headless compositor); `examples/telefontest` against the real `ultar-calld --modem` process on the host:
  `TELEFON: ALLES OK` (incoming, answered, held, ended, history on disk). QEMU was not run (no QEMU in the
  checking container).
- 2026-12-10, Linux (branch `claude/project-thread-6cyy4s` after merging `main` bccfa3bb): `cargo test -p ultar-phone`
  79 green (unit 25, `clicks.rs` 20, `contacts.rs` 9, `states.rs` 13, `window_size.rs` 4, `render.rs` 1,
  `design_conformance.rs` 1, `ring.rs` 6: tone chosen and heard at once, exceptions and other devices kept, a
  blocked number set free and another blocked, a refused change, no call service, the dialog fits a phone in
  every language); `cargo test -p ultar-call` 84 green (unit 65 with 6 `ring_tests`, `tests/ring.rs` 3 over a real
  broker: a ringing call plays until answered, preferences kept and "Do not disturb" holds the tone back, a ring test
  plays and a blocked number is set free); `cargo test -p ultar-bus call` 25 green (contract incl. `call_prefs`).
- 2026-12-10, Linux (branch `claude/project-thread-6cyy4s` on `main` e65fb01f, vibration, OFFEN-PLAN 11.11):
  `cargo test -p ultar-phone` 80 green (`ring.rs` 7, new: the vibration switch shows only with a motor and is kept);
  `cargo test -p ultar-call` 91 green (unit `buzz.rs`: pulses every cycle and cuts the last one, a late step skips
  missed pulses, without a motor nothing more is sent, an absent power service is asked again, feedback is one short
  pulse; `ring_tests`: vibration follows the wish and "Do not disturb", not the tone; `tests/ring.rs`: a ringing call
  vibrates until it is answered and turning it on is felt, over a real broker with a stand-in power service);
  `ultar-powerd` `tests/process.rs` (the call service pulses the motor and others may not; without a motor
  `vibrate` says so); `ultar-hal-system` `vibrator.rs` (LED vibrator gets `duration` then `activate`, no vibrator
  and other LEDs are not one); `ultar-devd` seat (both files of an LED vibrator are given to the group or none). No
  motor was felt: not run on a device.

## Open

- see OFFEN-PLAN 1.2b – things to look at on the device.
- see OFFEN-PLAN 4.18.
- see OFFEN-PLAN 4.19.
- see OFFEN-PLAN 1.8.

## History

- 2026-11-24: app, contract and call screen right; toolkit gaps closed (55 of 55 board elements), `ClientHeader`,
  modem line over `ultar-ril`, QEMU check.
- 2026-11-25: Ultar-number calls end to end, camera.
- 2026-12-02: contacts in the phone, stored by `ultar-contactsd`.
- 2026-12-04: the call band is `ultar-sysdialog`'s, not the app's (security rule S-7).
- 2026-12-10: phone settings dialog, ringtone in the call service, blocked numbers can be set free (OFFEN-PLAN 11.11).
- 2026-12-10: vibration when ringing (power service, App-Welle 4).
- 2026-12-13: hanging up a mobile call no longer brings it back. `ModemLine::release` forgot the modem index at once;
  a `modem.state` the modem had sent before it handled the release still listed the call, which then looked like a
  new incoming call: it rang shortly and went into the history a second time as missed (`telefontest`: "App zeigt 2
  Eintraege", 1 of 40 runs on the Ultar kernel). Released indices are now ignored until a state no longer lists
  them; `telefontest` names which half of the history check failed. TELEFON 60/60 under KVM on G1.
- 2026-12-25: list of calls, blocked numbers and ringing for each person (branch `offen/w4-personen`, Linux).
