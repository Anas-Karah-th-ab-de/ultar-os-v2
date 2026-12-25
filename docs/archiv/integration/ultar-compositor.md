# ultar-compositor – the compositor (crates, wiring, protocol additions)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (windows without the person's sign open behind the one in use; branch `offen/w4-fremd`, Linux tests) · 2026-12-24 (operating trees, `docs/COMPOSITOR.md` §2a, Linux tests) · 2026-12-23 (the picker's frame, branch `offen/prod-datei`, Linux tests) · 2026-12-05 · checked against `main` 4eee87dd · Evidence: device (the desktop session of the Beelink runs on it, `docs/STAND.md`); QEMU (`tools/kern-test/compositor-qemu.py`, desktop session and UI regress steps of `ci.sh`); Linux (crate tests)

## Purpose

The compositor owns the display and the input devices and puts the windows of all clients on the screen. It
tells clients apart by kernel uid, gives special roles (shell, lock screen, system dialog, keyboard, capture) only
to uids named in a rights file, and bounds what any one client can take. Design, protocol and security model:
`docs/COMPOSITOR.md`; kernel side: `docs/integration/kernel-compositor-gaps.md`. This document describes the
crates, the wiring and the protocol additions made after the design.

## Structure

| Crate / file | Area | Content |
|---|---|---|
| `system/hal/ultar-hal-gfx` (lib) | HAL (3) | `shm` (sealed memfd buffers, read-only mapping + copy), `fdpass` (`SCM_RIGHTS`, ≤ 4 per read), `kms::Kms` (DRM/KMS dumb buffers, every connected connector, implements `ultar_hal::Display`), `fbdev::FbDev` (`fb0`, `pwrite` of damaged rows, implements `Display`), `evdev::Evdev` + `Decoder` (raw `input_event`, keys, rel/abs pointer, single/multi touch, implements `ultar_hal::Input`). The only `unsafe` of the stack (2 mmaps, 2 munmaps, 1 copy, fbdev/evdev `ioctl`s), each with `SAFETY:` |
| `platform/ultar-surface` (lib) | platform (5) | `wire` (frames, bounded reader/writer), `proto` (28 requests, 30 events, types, rights), `client::{Client, Window, WindowConfig, ClientError}`, `ui::{UiWindow, translate, device_size}` (feature `ui`, default) |
| `platform/ultar-compositor` (lib + bins `ultar-compositor`, test helper `ultar-compositor-testclient`) | platform (5) | `server::Compositor` (loop), `state::*` (clients, requests, windows, layers, input, keys, grabs, transfers, outputs), `render::Renderer`, `pixels`, `decor`, `wm`, `keymap`, `output::Layout`, `backend::{Backend, Headless, HalBackend}`, `config::{Config, Limits, RightsTable}`, `msg` (ar/en/de) |
| `tools/kern-test/compositor-qemu.py` | tools | QEMU run on the Ultar kernel + screenshot + verdict |
| `tools/check-layers.toml` | – | platform may use `system/hal/ultar-hal-gfx`; apps may use `platform/ultar-surface` |

`unsafe`: none in `ultar-surface`, `ultar-compositor` (`#![forbid(unsafe_code)]`). C libraries: none
(`rustix` linux_raw, `drm` pure Rust). Static: `RUSTFLAGS="-C target-feature=+crt-static" cargo build
--release -p ultar-compositor --bins --target x86_64-unknown-linux-gnu` → static-pie, 6.3 MB each
(fonts of `ultar-ui` included).

### Wiring

1. Service file `rootfs/etc/ultar/services/compositor.toml`: own user 811, group seat 812, right `raw_device`
   only, `notify`, socket directory `/run/ultar/ui`; `ultar-compositor --socket /run/ultar/ui/compositor.sock
   --rights /etc/ultar/compositor-rights.toml --seat-group 812 --seat-state /run/ultar/seat/modes
   --allow-virtual-owner 827 --app-rights /run/ultar/launcher/compositor-apps.toml --app-uids 20000-49999
   --app-rights-owner 805`. The desktop session starts locked (not on the installation medium). Checked by
   `ultar-init`'s `tests/shipped_services.rs`. Further options: `--headless WxH` runs without
   hardware, `--inline` forces the inline transport, `--lang ar|en|de`, `--light`, `--no-cursor`,
   `--kms PATH`, `--fb PATH`, `--allow-root` (development only).
2. Rights file `rootfs/etc/ultar/compositor-rights.toml` (`uid = "names"`; root and `u32::MAX` are refused, a uid
   twice is refused). Shipped: 814 `ui.lock-screen`; 815 `ui.system-dialog, ui.call-screen`; 816 `ui.shell`;
   839 `ui.input-method`; 817 `ui.output-config`; 825 `ui.capture, ui.sight`; 843 `ui.capture, ui.remote-input` (screen
   service of the remote view); 833 `ui.clipboard-bridge`; `ui.screen-reader` goes to the user of the screen reader. Rights of
   apps come from the launcher's file (`docs/integration/ultar-launcher.md`).
3. Apps: `Client::connect(path, app_id)` → `Window::create` + `Window::present(pixels, size,
   damage)` for any renderer, or `UiWindow::new(client, &WindowConfig::toplevel(title), ui)` +
   `UiWindow::dispatch(timeout)` for an `ultar-ui` tree (returns the toolkit's actions). An app that draws its
   text itself (editor, document, remote view) reads what is typed with `take_unhandled_keys`; text that comes as a
   whole (`Event::Text`: the Arabic key "لا", a composed accent, the on-screen keyboard) arrives there character by
   character, and with `set_typing(true)` the on-screen keyboard comes for it once a finger touched the window
   (test `tests/processes.rs` `a_key_that_writes_two_letters_reaches_an_app_without_a_field`).
   Reconnect after a compositor restart: `Client::connect_retry`.
4. Shell: bar/dock = `Role::Panel{edge, size}`, notifications = `Role::Overlay`, lock screen =
   `Role::Lock` + `Unlock{surface}` after the password check, keyboard = `Role::InputPanel` +
   `ImeCommit`, wallpaper = `Role::Background`, password/permission prompts of system services =
   `Role::SystemDialog` (title = requesting app) – each needs its right in the rights file. The
   shell reacts to `SessionLocked{true}` by starting the lock screen client (Ctrl+Alt+Del / Super+L
   lock in the compositor itself). Launcher: on a click, `Client::request_activation(serial)` →
   `ActivationToken{token}` → start the app with `ULTAR_ACTIVATION_TOKEN=<token>`; the client
   library presents it with the first toplevel (`Activate`), which then gets the focus. The token is
   the **sign of the person's wish**: a window without it opens behind the one in use, see
   "Windows without the person's sign".

### Public API (summary)

```rust
// compositor
Compositor::new(Config, Box<dyn Backend>, Box<dyn Clock>) · set_listener(UnixListener) · set_wake(UnixStream)
  · add_stream(UnixStream) · dispatch(Option<Duration>) · render_now() · render_reference(OutputId)
  · frame(OutputId) · inject(&[InputEvent]) · rescan_outputs() · take_wake() · flush() · stats · state
Config { lang, theme, layouts, limits: Limits, inline_only, rights: RightsTable, cursor }
Backend trait: outputs · present(hal, &Image, &[Rect]) · input_fds · read_input · hotplug
Headless::new(&[(w,h)]) · push_input · plug · unplug        HalBackend::open(&OutputKind::{Auto,Kms,Framebuffer})
State: windows, layers, focus, pointer, keyboard, layout, damage; hit_test, scene, work_area,
  set_window_state, focus_window, unminimize, request_close, outputs_changed, damage_all
Layout: add/remove/set_scale/set_primary/set_mode(DisplayMode::{Extend,Mirror,Single}) · primary · output_at · bounds
wm: snap_rect · snap_target · keyboard_snap · place_new · constrain · clamp_size
// client
Client::connect/connect_retry/with_stream · send · send_with_fd · next_event · transport · rights · outputs
Window::create · present · handle · can_draw · configure · close_requested · destroy
UiWindow::new · dispatch · draw · ui_mut · client_mut · window
```

### Protocol and API additions after the first version

**Protocol (version stays 1):** requests `Unlock` (26),
`RequestActivation` (27), `Activate` (28), `ListWindows` (29, capture right); events `ActivationToken` (29),
`SessionLocked` (30), `WindowList` (31: app id, title, shown, shared memory per toplevel, ≤ 64);
`Role::SystemDialog` (7), `Rights::SYSTEM_DIALOG` (32, `ALL` = 63). Client library:
`ACTIVATION_ENV`, `Client::take_activation_token`, `Client::request_activation`.
**Compositor API:** `Limits` gained `clients_per_uid`, `reserved_clients`, `total_bytes`, `popups`,
`transfer_queue`; `RightsTable::parse_with(text, allow_root)`, `RightsError::{Duplicate,
Privileged}`; `State::{session, lock, locked, lock_surface, system_dialog, text_target,
scene_parts, total_bytes, throttled, recording, tick_indicator}`; `Window::{secure,
activate_on_map}`; `TitleKey::secure`; `Backend::rescan_input` (default: nothing); module
`cursor` (pointer and indicator images; `render` re-exports the pointer items).
**HAL:** `ultar_hal_gfx::uevent::{UeventSocket, Uevent}`, `Evdev::{empty, rescan}`,
`GfxError::Sparse`.

**Later API:** `Limits` is grouped: `share: ShareLimits {clients_per_uid, reserved_clients,
uid_bytes, total_bytes, reserved_bytes, windows_per_uid}`, `transfer: TransferLimits {bytes, queue,
held, ms}` (old flat fields removed); `state::is_system`; `State::{lock_provider, memory_room,
uid_bytes}`; `State::lock() -> bool`; `Window::activate_on_map: Option<Grant>`; `HIT_ALPHA`;
`HalBackend::open(kind, SeatPolicy)`; `ultar_hal_gfx::evdev::{SeatPolicy, Evdev::open_seat}`;
command line `--seat-group`, `--allow-virtual-input`. Protocol: no new message; `SendRequest` is now
repeated per chunk (sources should send one `SendData` per `SendRequest`).

### Overview protocol

Requests 34 `WindowThumbnail`, 35 `SwitchWorkspace`, 36 `MoveToWorkspace`; events 36
`WindowThumbnail`, 37 `Workspaces`; `ShellWindow.workspace`. Right `ui.shell` only, refused while
locked, system dialogs on all workspaces and never copied, ≤ 512 × 512 per copy, ≤ 32 copies per
client and second, ≤ 8 workspaces (`state/workspaces.rs`, `tests/shell_workspaces.rs`). Details:
docs/integration/desktop-shell.md.

### Right `ui.call-screen`

Role `Role::CallScreen` (wire 8) and right `Rights::CALL_SCREEN` (128 since the wave-8 integration – 64 is `OUTPUT_CONFIG` of the display service), manifest
name `ui.call-screen`. The incoming-call screen is a band at the top of the screen
(`CALL_BAND_PERCENT`, 30 % of its height) – locked and, since 2026-12-03 by the owner's decision,
unlocked too (it filled the screen then; its size no longer changes with the lock). Locked it is
stacked above the lock screen (rank 7) and shown with the lock screen and the on-screen keyboard;
unlocked it stays below system dialogs and the windows under the band stay usable. It gets
pointer and touch input only: keys and IME commits keep going to the lock screen (`text_target`),
and `Unlock` is refused (it needs a lock surface of the same client). Without the right the role
is refused with `Permission`. Tests: `tests/call_screen.rs` (2). Details:
[ultar-phone.md](ultar-phone.md) §4. Holder since 2026-12-04: the system dialog service (user 815
in `compositor-rights.toml`), not the phone app; the right never comes from the launcher's file
(S-7, `APP_GRANTABLE` unchanged).

### Right `ui.client-header`

Request `ClientHeader { surface, on }` (opcode 42; 30 is the shell's `ShellFocus`, 41 its `SetPhoneMode`) with `Rights::CLIENT_HEADER` (256, `ALL` = 511 since the wave-8 integration),
manifest name `ui.client-header`: the toplevel draws its own header; the compositor draws no title
bar (`Window::client_header`, `decorated()` false) and sends a configure for the larger content.
Refused (`Permission`) without the right and for system dialogs. Move/resize/snap, Alt+F4 and the
"not responding" handling stay with the compositor. Tests: `tests/call_screen.rs`.

### The system's choice of a file (`Request::PickerFrame`, OFFEN-PLAN 9.2b)

Request `PickerFrame { surface, ticket }` (opcode 69; ticket at most 32 bytes): the toplevel lets the person choose a
file for another app. The launcher's file `app-pickers.toml` beside the app rights file (`src/app_pickers.rs`, trusted
like that file) names per ticket the uid of Files and of the asking app; for any other client, an unknown ticket or one
used already nothing happens. `state/picker.rs`: the window gets the security frame and header (`Window::framed`), not
the scrim of a system dialog; it takes the focus when the person works with the asking app (or nothing) – also when it
names the ticket after its first picture –, comes to the front with that app's windows, cannot be minimised, and holds
those windows back (`picker_over`: no keys, no pointer, a press raises both). It is an ordinary window of the stack:
other apps go over it and work on. Phone mode: held back, no frame (windows have no title bar there).
Design in [file-picker.md](file-picker.md), tests `tests/picker_frame.rs`.

### Windows without the person's sign

Decision of the session of 2026-12-25 (the owner may change it): **a window never covers what somebody is
typing in.** Before, a window that might not take the keyboard opened in front all the same – the person saw it and
typed into the one below.

| The window | Where it opens |
|---|---|
| comes with a valid activation token (the sign), is a system dialog, belongs to the app in use or to one the person just acted on, or is the choice of a file for the app in use or for the helper (it asks only on a person's request) | in front, with the keyboard |
| any other, while a window is in use | right behind the one in use – behind the window of the app too, when that one waits for a choice of a file –, without the keyboard; the shell's list says `ShellWindow::waiting` |
| any other, with nothing in use | in front, with the keyboard |

The same holds for an app that shows its minimised window again by itself. `waiting` ends when the window gets the
focus or is put away. The desktop's bar and dock show it as a gold point on the app's symbol, a click on the tile brings
that window; on the phone the button "recent apps" carries the point. Code: `state/windows.rs` (`window_mapped`,
`put_behind`), tests `tests/without_sign.rs`, `tests/picker_frame.rs`.

**Who gets the sign.** Whoever starts something for the person passes it on in `launcher.start`:

| Start | Sign |
|---|---|
| a click, tap or key in an app or a shell (tiles, search, "Files" opening a document, a notification's "Open") | the app or the shell asks the compositor with the serial of that very action |
| the helper, after a request at this device (typed, spoken, "Do it"), and the remote control of the developer access (`ultar-sshd … oeffne`) | the shell vouches: `shell.sign` on the bus; the shell asks with serial 0, which only `ui.shell` may, and never while the session is locked |
| a service that opens its app because the person pressed a button of its notification (the Store's "Show") | `shell.sign` too; the shell gives an app one sign, within ten seconds of a press on a notification of that very app (`ultar_shell_host::sign`) |
| a flow of the helper, a request from another device, a drive that was plugged in, a program that starts by itself | none: it opens behind what somebody works in |

A start the shell has to make again, because the app's old program was still ending, keeps the sign of its click
(`ultar-desktop`, `app/desktop/relaunch.rs`). As before a sign is good for one window and 30 seconds, and void once the
person turned to another window.

### A panel hidden in place (`bar.autohide`)

Request `SetPanelHidden { surface, hidden }` (opcode 63; body: surface `u32`, a strict bool) with
`Rights::SHELL`, for a surface of the sender with the role `Panel` only: `Permission` without the
right, `UnknownObject` for any other surface (a window, a popup, another client's panel). Asking
for the state the panel has changes nothing. Code: `state/panel_hide.rs`, tests
`tests/panel_hide.rs`.

- A hidden panel keeps its surface, its size and its place, but is **not drawn** and **reserves
  nothing**: `State::work_area` leaves it out, so windows get the whole edge.
- A line one logical point thick (`HIDDEN_EDGE`) at the panel's screen edge still takes the
  pointer, at the panel's place in the stack – below overlays, system dialogs (modal as ever), the
  on-screen keyboard, the lock screen and the call screen, and not at all while the session is
  locked. The pointer on it gives the panel the usual `PointerEnter` (coordinates of the whole
  panel); the shell answers with `SetPanelHidden { hidden: false }`. During a pointer grab (a
  window being moved or resized, a drag) no surface is entered, so the line does nothing then.
- **Popups of a hidden panel** (sheets, menus, banners) are hidden with it: not drawn, no pointer,
  and the shell's keyboard focus is taken back from them (`ShellFocusLost`); `ShellFocus` on a
  hidden panel or its popup is not granted. They are shown again with the panel. The shell is
  expected not to hide the bar while one is open, and to show the bar before it opens one; the
  compositor chose the side on which nothing invisible holds the pointer or the keys.
- **Windows follow the work area.** Whenever the primary output's work area is not the one the
  windows were last laid out for – a panel hidden or shown, a panel that got its first content,
  lost it or went (the shell died) – every maximised and snapped window whose place differs gets
  a configure for its new place, as when it was maximised or snapped (`sync_work_area`). Free
  windows stay, minimised ones are placed when they come back, fullscreen ones never depended on
  it. This runs on those events only, never per frame; changes of the outputs were already
  handled by `outputs_changed`.

No new right and nothing for apps: a panel still needs `ui.shell` to exist, and a hidden one
takes less room and less input than a shown one.

## Behaviour and limits

### Security properties from the two reviews, with their tests

| Finding | Fix (root) | Tests |
|---|---|---|
| C1 lock fails open | `Session::locked` is compositor state: set by a lock commit and by Ctrl+Alt+Del / Super+L, cleared only by `Unlock{surface}` from a `ui.lock-screen` client showing a lock surface; dead lock client → ground colour, no input, a new lock client takes over | `lock_screen_stays_locked_when_its_process_dies`, `unlock_needs_the_lock_screen_and_a_new_lock_client_takes_over` |
| C2 IME to the app | one `text_target()` (lock surface while locked, else system dialog, else focus) for keys, `ImeCommit` and `ImeState` | `on_screen_keyboard_types_into_the_lock_screen_while_locked` |
| C3 no trusted path | popups drawn right after their parent window (below panels), clamped and cut to the work area of the parent's output, ≤ 8 per toplevel; hit test skips alpha-0 pixels; secure attention keys; `Role::SystemDialog` (right `ui.system-dialog`): above panels, modal, lock icon in a compositor title bar, everything below (panels too) dimmed | `an_app_popup_cannot_cover_the_shell_panel`, `an_invisible_popup_cannot_take_other_apps_clicks`, `secure_attention_keys_lock_and_are_never_forwarded`, `system_dialogs_are_above_panels_dim_the_rest_and_are_modal`, `decor::system_dialogs_carry_the_lock_mark` |
| M1 focus stealing | focus on map only if nothing/its client has it, a user action on the client since the last focus change (≤ 10 s), or an activation token (`RequestActivation` → `ActivationToken` → `Activate`, single use, 30 s, ≤ 16); an app's own restore from minimised does not focus; what may not take the focus opens behind the window in use | `tests/without_sign.rs`, both `a_background_window_cannot_steal_focus_*`, `activation_tokens_move_the_focus_once`, `windows_map_cascade_and_only_the_first_takes_the_focus` |
| M2 client slots | uid without rights: ≤ 8 connections and never the last 8 of 64 slots | `one_uid_cannot_take_every_client_slot`, `reserved_client_slots_stay_for_system_clients` |
| M3 memory | 1 GiB for all clients (buffer creation and commit growth); sparse memfds refused (`st_blocks`), `SharedBuffer::create` `fallocate`s | `total_client_pixel_memory_is_bounded`, `sparse_buffers_are_refused`, `shm::sparse_memory_files_are_refused` |
| M4 pacing | callbacks without damage answered once per refresh interval (moves the pacing clock) | `frame_callbacks_without_damage_are_paced` |
| M5 flow control | a transfer's source is not read (nor polled) while a reader has > 2 MiB queued | `a_large_paste_does_not_disconnect_the_reader` |
| M6 input hot-plug | dead devices: held keys released, `DeviceRemoved`, out of the poll set; netlink uevents (input/usb/hid) and SIGHUP rescan `/dev/input`; the backend refreshes its poll set | `a_hung_up_input_device_is_dropped`, `evdev` unit tests, `uevent` parser test |
| M7 frame cost | popup cap + overdraw budget (translucent area of apps without rights: 2 screens per uid, 3 for all, bottom to top; the rest is left out of the scene); `opt-level = 3` for the compositor in release | `review_bench::translucent_stack_frame_cost_is_bounded` (asserted ≤ 16 ms CPU p99) |
| M8 rights/uids | rights file refuses uid 0 (unless `--allow-root`), `u32::MAX` and duplicates; the compositor runs as its own user 811 (`compositor.toml`) | `config::tests::rights_file`, `shipped_services` |
| m1 | every invisible format character removed from titles | `titles_lose_every_bidi_format_character`, `text::titles_lose_format_characters` |
| m2 | `Output::user_scale_milli` kept apart from the effective (mirror) scale | `mirror_then_extend_restores_the_scale` |
| m3 | `SYN_DROPPED` releases held keys and buttons | `syn_dropped_releases_held_keys` |
| m4 | pointer to the primary's middle when its display went | `unplugging_the_display_under_window_and_pointer` |
| m5 | move offset from the press point | `a_title_drag_keeps_the_grabbed_point_under_the_pointer` |
| m6 | recording indicator (compositor dot, 2 s after), capture paused while locked, key repeat/release to the press's surface, grab/drag/touch end on lock, shadow cache per output, fbdev `x/yoffset` + 32-bit `line_length`, rights file `u32::MAX`/duplicates | `capture_shows_the_indicator_and_pauses_while_locked`, `a_key_release_goes_where_the_press_went`, `fbdev` origin test, `rights_file` |

| Finding | Decision / fix (root) |
|---|---|
| N1 SAK bricks | **Decision:** no compositor-internal lock screen (it would need password checking inside the compositor). A lock happens only while a lock screen client is connected (`State::lock_provider`: holds `ui.lock-screen`, said `Hello`); otherwise the secure attention keys do nothing (still swallowed). Once locked, the lock stays even if that client dies (C1). `lock()` returns whether it locked. |
| N2 token abuse | `RequestActivation` uses up the serial (one action, one token); without a serial only `ui.shell` gets one – it may bring any window forward anyway. Tokens carry their expiry and the user-focus epoch; a parked `activate_on_map` is a `Grant` checked at map time (expired or after a user focus change = void). The state clock never goes back. |
| N3 faint popup | Popups clamped (and shrunk) to the parent's content; hit test ignores pixels below opacity 32/255 (`HIT_ALPHA`). |
| N4 overlay over dialog | Stacking: panels < overlays < system dialogs < OSK < lock; overlays dimmed and not hit under a dialog; overlay size ≤ a third of the screen each way. |
| N5/N6/N7 shares | `Limits::share` (`ShareLimits`): every uid ≤ 32 connections and (non-system) ≤ 512 MiB; 8 slots and 128 MiB of the 1 GiB reserved for system uids (`ui.shell`/`ui.lock-screen`/`ui.input-method`); `State::memory_room`. 32/512 MiB because all apps share one uid until K9. |
| N8 TOCTOU | Buffers are sealed `FUTURE_WRITE` after the app's writable mapping exists; the compositor requires `SHRINK|GROW|FUTURE_WRITE|SEAL` (punch-hole and new writable mappings refused by the kernel). |
| N9/N10 transfers | Per-transfer pull: `SendRequest` again for each next chunk while the reader has ≤ 2 MiB queued; unasked chunks held ≤ 2 MiB per transfer, then the transfer is cancelled (both sides told). The source is always read and polled (no freeze, a dead source is removed at once). `Limits::transfer` (`TransferLimits`). |
| N11/N12 budget | `state/budget.rs`: cost = translucent content + window title/shadow band, per uid 2 screens, 3 for all non-system uids, ≤ 32 visible windows per uid; spent from the top down, the focused window never left out, popups only with their window. |
| N13 device churn | Devices are known by node (`st_rdev`, inode); `ENOBUFS` on the uevent socket forces a rescan; every `event*` is scanned. |
| N14 injection | `SeatPolicy`: `--seat-group GID` (nodes must belong to the seat group devd sets) and software devices (`/devices/virtual/` in sysfs = uinput) refused unless `--allow-virtual-input NAME`. Done (FIX2 of the service agent): `ultar-devd-seat` sets the seat's nodes to root:seat (812) 0660, `/dev/uinput` root 0600, refused software devices root 0600; `compositor.toml` has `--seat-group 812`, `--seat-state /run/ultar/seat/modes` (on a kernel that gates `/dev` by rights – Ultar kernels before device node modes – the state says `kernel-gated` and the group check is dropped; the current Ultar kernel keeps modes, the state is `kept` and the check applies; missing or other: kept, fail closed), `groups = [812]`, `after = ["seat"]`. An input node's `change` event now triggers a rescan (devd-seat announces a node again after giving it to the seat). See `ultar-devd-daemon.md` §9. |

### Limits

* Kernel side: on the Ultar kernel frames arrive over shared memory (`COMPOSITOR-CHECK: … transport=shared-memory`);
  the remaining kernel gaps are listed in `docs/integration/kernel-compositor-gaps.md` (not re-checked here).
* Input to picture: `Stats::input` (`clock.rs` `InputLatency`) times every key press from the loop's reading it to the
  next changed picture handed to the display, client drawing and pacing included; `--input-ack` (test builds) writes
  count, sum and longest. Measured 2026-12-24 in QEMU/KVM on a loaded build machine: 76 presses at the lock screen
  and desktop, mean 23.4 ms, longest 156 ms (budget 30 ms, `COMPOSITOR.md` §9). Not in it: the way from the device to
  the loop and the panel; not measured on a device. The frame budgets are asserted on CPU time, not wall time.
* No GPU renderer, no page flips, no direct scan-out; no XWayland (foreign apps come through
  `docs/integration/ultar-wayland.md`). No swipe gestures.
* A lock screen that dies while the session is locked: `ultar-init` starts it again (`restart = "essential"`), the
  session stays locked meanwhile and afterwards. `desktop-e2e.sh` (QEMU/KVM, 2026-12-24) ends it twice with SIGKILL:
  back after 236 and 393 ms, no picture of the desktop in between, keys typed in the gap do nothing, a wrong password
  does not unlock, the right one does.
* The hidden panel (`SetPanelHidden`) was not seen on a device or in QEMU when it was written.

## Verification

Tests in the tree (`platform/ultar-compositor/tests/`, 38 files, among them the reviewers' `review_*.rs` and
`review2_*.rs`); not run again on 2026-12-05. Core targets and what they cover:

| Target | Tests | What |
|---|---|---|
| `ultar-hal-gfx` unit | 20 | shm create/seal/map/copy, unsealed/foreign/too small refused, fd passing incl. flood, fbdev geometry + damage writes, KMS mode/copy, evdev decoder (keys, rel, abs, single/multi touch, SYN_DROPPED, bounds) |
| `ultar-surface` unit | 12 | every request/event round trip, truncation/trailing/limits, wire, client errors, damage clipping, toolkit translation |
| `ultar-compositor` unit | 32 + 1 (bin) | geometry/regions, pixel ops (over formula, clipping, scaling, corners, shadow), outputs (DPI scale, extend/mirror/single, primary), wm snapping/placement, keymap (Arabic/English, lam-alef, shortcuts), decorations (RTL buttons, hit test, token colours), rights file, conn, surfaces/commit, transfers, cursor, command line |
| `tests/input_routing.rs` | 9 | focus by click, coordinates relative to the surface, keys only to the focused client (Arabic default), implicit grab, title drag → snap, Super+arrows, double click, close button + Alt+F4 (not passed on), Arabic close button on the left, touch, Alt+Tab, minimise/restore |
| `tests/damage.rs` | 4 | **differential**: 60 random operations, incremental frame == full composition after each, one and two outputs, 125 % scale, killed client; Arabic snapshot |
| `tests/protocol_fuzz.rs` | 7 | random bytes (300 sessions), random requests with hostile fields (40 × 60), huge sizes, order (no Hello, double Hello, id 0, roles without right), unsealed/too small/pipe descriptors, descriptor flood, lying stride, proper shared buffer shows its pixels |
| `tests/processes.rs` | 7 | two client **processes** + PNG snapshot + focus/keys; `ultar-ui` app process (snapshot, button click → action in the app); hostile processes (foreign surface id, capture without right, flood – victim still served); never-reading client dropped; capture with right; kill -9 mid-grab + death mid-frame (half a message); **restart of the real compositor binary**, client reconnects and shows its window again |
| `tests/bench.rs` | 1 + 2 ignored | idle = no frame; full-HD and caret budgets in release |

Release budgets (`cargo test --release -p ultar-compositor --test bench -- --test-threads=1`), last recorded
(thread CPU, p99, three runs): full HD with four windows 1.4 / 1.4 / 2.0 ms (budget 4 ms), caret-sized damage
5–9 µs (0.3 ms), hostile translucent scene 12.4 / 12.3 / 12.2 ms (16 ms), 504 thin opaque windows median
5.4 / 5.0 / 4.7 ms (16 ms).

Snapshots (checked by eye, then pinned, in `tests/snapshots/`): `two_windows_en.png` (two processes, English),
`two_windows_ar.png` (Arabic: buttons left, close outermost, Arabic title shaped), `ui_app_en.png`
(ultar-ui app process).

Ultar kernel in QEMU (`tools/kern-test/compositor-qemu.py`, q35, 2 CPUs, OVMF, std VGA 1280×800): passes only
with both verdicts OK – the screenshot (`COMPOSITOR-CHECK: OK windows=2 frame=1280x800 …`) and the in-kernel
`kerncheck`, which
counts the apps from the compositor's window list (`ListWindows`; a covered window counts – the screenshot
shows only 3 132 pixels of the lower one) and prints how their frames arrived:
`COMPOSITOR-CHECK: OK windows=2 transport=shared-memory offered=shared-memory frame=1280x800 colours=534`.

## Open

- see OFFEN-PLAN 4.5a – measure the GPU copy for the compositor.
- see OFFEN-PLAN 9.2b – the frame of the file choice in phone mode.
- see OFFEN-PLAN 7.4 – the call screen against the real call service.
- see OFFEN-PLAN, section D – phone sheets with a gesture: no swipe gestures in the compositor.
- see OFFEN-PLAN 4.16.

## History

- First version against a5eb384 (2026-11-23); fix round 1 and 2 after two independent reviews (findings C1–C3,
  M1–M8, m1–m6, N1–N14, table above).
- Apps got their own uids with the launcher; the rights file, shipped empty at first, names the system clients.
- 2026-11-24: `ui.call-screen`; 2026-12-03: the call band also unlocked, `SetPanelHidden`; 2026-12-04: the call
  screen right belongs to the system dialog service (user 815).
