# Desktop shell, lock screen, system dialogs

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (the sign for windows others open for the person, the mark of a window that waits; branch `offen/w4-fremd`, Linux) / 2026-12-25 (one person at a time: a shell for each person, the question before leaving, the sign-in; branch `offen/w4-personen`, Linux) / 2026-12-23 (Super+P through the display service; branch `offen/prod-apps2`, Linux) / 2026-12-21 (FN-11, branch `offen/fn11-apps`, base `main` 93c369e; evidence of the new parts: Linux) / 2026-12-10 · checked against `main` 1b79a82d · Evidence: Linux (host tests of 2026-12-10, see "Verification"; the QEMU run `tools/kern-test/desktop-e2e.sh` was last reported on 2026-12-05 against 4eee87dd and not run again)

## Purpose

The session's own surfaces: the desktop shell `ultar-desktop` (bar, quick settings, overview, app grid, start
surface), the lock screen `ultar-lock`, the system dialogs `ultar-sysdialog` and the authentication service
`ultar-authd`. Every element of every board covered here is listed in
[desktop-shell-matrix.md](desktop-shell-matrix.md) (board → element → action → status → code →
test; written by `tools/design-conformance/matrix.py`); this file gives the architecture and the security
properties.

## Structure

### Programs

Three compositor clients, each its own process and kernel user (rootfs/etc/ultar/ids.toml), each
with one compositor right (compositor-rights.toml) and its own bus socket and policy rule
(services/bus.toml, bus-policy.toml):

| Program | User | Compositor right | Bus identity | May call / offers |
|---|---|---|---|---|
| `ultar-authd` (system/services/ultar-auth) | 813 authd | – | `system.authd` | offers `auth` (users, verify, set_secret) |
| `ultar-lock` (platform/ultar-desktop) | 814 lock | `ui.lock-screen` | `system.lock` | offers `lock`; calls `auth.users/verify`; counts `notify.posted` |
| `ultar-sysdialog` | 815 sysdialog | `ui.system-dialog` | `system.sysdialog` | offers `sysdialog` (permission, authenticate, consent – allow or deny one step of the helper without a password, asked by `system.agentd` only, `ultar-agentd.md`; owner – "was that you?", the PIN of the person in front, asked by `system.voiced` only, `ultar-voiced.md`); calls `auth.*`, `settings.confirm/revert` |
| `ultar-desktop` | 816 desktop | `ui.shell` | `system.shell` | calls `launcher.*`, `settings.get/set`, `display.apply`, `lock.lock`, `sysdialog.permission` |

`ultar-lock` runs with `restart = "essential"` (new in ultar-init, `spec.rs` + `supervisor_exit.rs`,
test `an_essential_service_is_never_given_up`): a crash loop never ends its restarts, because a
locked session without a lock screen could never be unlocked; it stays locked meanwhile (the
compositor keeps the lock, §8a). The UI services are `manual = true` like the compositor.

**Supplementary groups:** the bus and the log service are members of one group per service with a
socket; with the session and the system services these are more than the 16 the kernel first allowed. The
kernel's bound is 48 (`kernel/ultar-kern/src/cred.rs`, `MAX_GROUPS`). The bus's
`pids.max` is 384 (its sockets' connection bounds need 282 threads).

### Compositor protocol (ultar-surface, ultar-compositor `state/shell.rs`)

Requests 30–33 (`ShellFocus`, `WindowAction`, `SetDisplayMode`, `SetKeyboardLayout`), events
32–35 (`ShellKey`, `WindowsChanged`, `KeyboardLayouts`, `ShellFocusLost`); popups of the shell's
panel; Super alone / Super+key go to the shell (never while locked, also while one of its popups
has the keyboard – a second Super+X closes the quick menu; a further modifier is no key of its
own), Print too; Caps Lock in modifiers. A
lock screen that attaches to an already locked session gets `SessionLocked{true}` at once
(`shell_welcome`), so a restarted lock screen shows itself. Tests: `tests/shell_protocol.rs`,
`tests/shortcuts.rs`, `tests/layout_switch.rs`.

Overview (board Overview): `WindowThumbnail {window, max_width, max_height}`,
`SwitchWorkspace {index}`, `MoveToWorkspace {window, index}`; events `WindowThumbnail
{window, width, height, data}`, 37 `Workspaces {current, count}`; `ShellWindow.workspace`
(`ALL_WORKSPACES` = 255). Rights check (`state/workspaces.rs`): only `ui.shell`, refused
(`Permission`) while locked; system dialogs are on every workspace and never copied; a copy is at
most 512 × 512 (1 MiB), at most 32 per client and second (`Limit`), scaled from the window's last
committed buffer (no decorations, nothing of other surfaces); at most 8 workspaces, empty ones at
the end go, a window opens on the shown one, `Activate` shows its workspace, Alt+Tab stays on
the shown one. Tests: `tests/shell_workspaces.rs` (4), `state/workspaces.rs` (fit), proto
round trips and bounds.
The display service took requests 34–37 / events 36–38, so the overview's are requests 38–40, events 39–40.

**Phone mode of the compositor** (`state/phone.rs`): request 41 `SetPhoneMode {on}` (right
  `ui.shell`), event 41 `EdgeSwipe {edge: Bottom | Side, held}` (shell clients only, never while
  locked), `WindowAction::Back` (Escape pressed and released in the window's app). In phone mode
  app windows have no title bar and fill the work area (maximise does nothing); a touch or a
  primary-button drag starting within 16 points of the bottom or a side edge is kept from the
  apps; 48 points make a swipe, a finger resting 400 ms at the end makes "held". The phone's own
  shell `ultar-mobile` asks for it at start (`program/shell.rs`) and answers the edge swipes (home,
  recent apps, back; docs/MOBILE.md); `ultar-desktop` has no phone shape. A system dialog opened in phone mode keeps its
  trusted title bar and covers the work area below it (the phone's `ultar-mobile-dialog` draws
  its question as a sheet from the bottom edge). Tests: compositor `tests/phone_mode.rs` (6),
  phone shell `platform/ultar-mobile/tests/e2e.rs`.

End-to-end aid: the compositor takes `--input-ack <file>` (test only: the number of key events
  taken, never which key); `desktoptest` passes it and prints `EINGABE: <n>`;
  `desktop-qemu.py` sends each key once and waits for its acknowledgement, sending it again only
  when it never reached the compositor; Space is judged by the screen change.

### The app launcher (`launcher.start` version 2)

`ports/bus.rs` calls `launcher.start {app, role: Ui, activation_token, uri, new_window}` and
`launcher.list`. `shell::Opening` says what to open: Trash `trash:///` (Files), Settings pages
`settings://network` (qs.wired), `settings://power` (qs.battery), `settings://keyboard`,
`settings://<panel>` (search results), `settings://apps/<id>` (App settings of `shell.appmenu`), the
Store's app page `store://app/<id>` (apps.details, About) and its removal dialog
`store://app/<id>?action=remove` (apps.uninstall; base apps cannot be removed), and "New window"
(`new_window = true`). A refusal of the launcher (scheme not declared, `12 no open` for a running
instance) shows the shell's own banner `desk.launch.refused` and keeps the launcher usable; an
unreachable launcher disables the app controls with their reason. The apps must declare their
schemes (`[open] schemes`): Files `trash`, Settings `settings`, Store `store` – owners of those apps.

A start carries the sign of the click, tap or key that asked for it (`activation_token`): the app's window comes to the
front with the keyboard. A window without it opens behind the one in use
([ultar-compositor.md](ultar-compositor.md), "Windows without the person's sign") – then the app's tile in the bar and in
the dock carries a gold point at the symbol's top corner and says "a new window is waiting"
(`ShellWindow::waiting`, `Brick::calling`); a click on it, or Super with the tile's number, brings that window, also when
the app has several. For the helper, the remote control and a pressed notification the shell vouches: its service `shell`
on the bus answers `shell.sign` (`ultar_shell_host::sign`, the same for the phone shell) beside `shell.places` and
`shell.arrange`. Tests: `tests/waiting_window.rs`, `tests/e2e_places.rs`, phone `tests/scenarios.rs`, `tests/e2e.rs`.

The shell also tells the launcher which apps show a window that is not minimised (`shell.windows`, retained,
only when the set changes; `ports/bus.rs::shown_apps`, `tests/e2e_windows.rs`) – what the light sleep of apps
needs (`ultar-launcher.md` "Light sleep"); the phone shell does the same.

### System services

The shell follows the retained topics `power.actions`, `session.state`, `audio.state`, `net.state`,
`bluetooth.state`, `volumes.state`, `media.state`, `notify.dismissed`, `calendar.changed`
(`app/desktop/topics.rs` → `model::services::Services`) and makes each control's call as
`Effect::Service(Call)` through `ports::services::ServicesPort` (bus implementation
`ports/bus_services.rs`; lock screen `LockCall`). A control whose service never reported stays
disabled with its reason; an answer other than done becomes the shell's banner
(`desk.service.failed`), a saved screenshot `desk.service.shot_saved`.

| Control (CLICKS id) | Contract | State |
|---|---|---|
| `qs.wifi`, airplane (`qs.toggle`), `qs.bluetooth` | `net.set_wifi`, `net.set_airplane`, `bluetooth.set` | works; tile hidden without the radio, disabled by the hardware switch / airplane mode |
| `qs.bluetooth.list` | bluetooth v2: `devices`, `scan`, `pair`, `connect`, `disconnect`, `forget` | works: devices page (`view/bluetooth.rs`), refreshed on `bluetooth.state`; pairing asks through `sysdialog.bt_pair` |
| `sysdialog.bt_pair` (system dialog) | `PairConfirm {device_name, address, kind, question: Consent / Compare(n) / Show(n)}` → `PairConfirmReply{accept}` | works: trusted frame, number as six digits, Show closes when `bluetooth.state.pairing` leaves Running; unanswered → `accept: false` |
| `qs.wifi.list`, join dialog | `net.networks/known/join/disconnect/forget`, topic `net.wifi` | works (round 3): networks page + join dialog (`view/wifi.rs`, `shell/network.rs`), also in the phone's sheet; `net.networks` (15 s), `net.join` (30 s) and `vpn.set` run on a worker (`app/desktop/slow.rs`), the loop never waits; disabled with the reason without a Wi-Fi device the service drives |
| `qs.volume`, `qs.output` | `audio.set_volume`, `audio.outputs` + `set_output` (menu) | works; disabled without a device / volume control |
| `qs.shot` | `capture.screenshot` | works |
| `qs.power` | `power.suspend/restart/off` (from `power.actions`), `session.sign_out`, `session.switch_user` (only with a second account; the lock screen shows everybody who may sign in) | works; with apps open the shell asks first ("Leaving the session") |
| `note.action`, `note.dismiss` | `notify.posted` v2 `actions` → `notify.invoke`; `notify.dismiss`, topic `notify.dismissed` | works |
| `cal.event` | `calendar.day` (on open, day change, `calendar.changed`) → opens `calendar://event/<id>` in `org.ultar.calendar` | shown; no package is the Calendar app, so while the launcher lists none the appointments are disabled with the reason `desk.reason.no_calendar_app`; adding, changing, removing appointments (`calendar.add`/`remove`) has no surface in the shell |
| `shell.drive` | `volumes.state` tiles, only `kind` usb/card (built-in disks stay in Files › Other places), named by label or kind + size; a notice only for `plugged` drives → opens the uri in Files; menu `volumes.eject` | works |
| `lock.media`, `lock.power` | `media.previous/play_pause/next`, `power.off` (when `power.actions` allows it without an administrator) | works |
| `login.user` | every account, while nobody is signed in: a locked session is its owner's ("Others sign in after … has signed out"); where the accounts are not listed (`users.list_on_login` off) a field for the name takes their place, and an unknown name is answered like a wrong password; after the password check `session.signed_in {user}` (not `account.session`), "Getting the files ready …" until it answers | works |
| `login.access` | `settings.accessibility`, `settings.set_accessibility` (round 3, lead decision) | works: menu of four switches (`lock/access.rs`); the narrow right accepts only `accessibility.*` with the schema's types, every other key `PermissionDenied` (settingsd `server/accessibility.rs`, test `tests/accessibility.rs`); `system.lock` has no `settings.set`/`get` |
| `qs.vpn`, `qs.vpn.list` | `vpn.state`, `vpn.set` | works (round 3): last used on/off, none set up → `settings://network/vpn`, the connections page; disabled with the reason without TUN (`NoTun`, the Ultar kernel today) |
| `lock.sos`, `qs.mobile` | telephony, modem | disabled with the reason (or absent) – as written for round 3. `qs.mesh` and the helper have their services since (`mesh-handoff.md`, `ultar-agentd.md`); the state per element is in the matrix |

`bus-policy.toml`: one rule each for `system.shell`, `system.lock`, `system.sysdialog` and
`system.authd`; `system.sysdialog` subscribes `bluetooth.state`; `account.session` is not in
`system.lock` (the session service tells the account service).

### Shapes of the shell

`ultar-desktop` is one program with two shapes (`model::Shape`, `shell/shapes.rs`); state and
click handling are the same, only the panels and the place of popups differ. The phone has its own
shell, `ultar-mobile` (docs/MOBILE.md, boards Compact*).

| Shape | Chosen by | Surfaces |
|---|---|---|
| bar at the bottom (standard, §11) | default | panel bottom 56 + popups |
| top bar + dock (board DesktopTop) | setting `bar.layout = "top_bar_dock"` (followed live: the panels are reopened) or `--bar top` | panel top 32, translucent panel bottom 68 (dock 56 + 12), popups of the top panel |

The phone's lock screen (board CompactLock) belongs to `ultar-mobile` (`program/lock.rs`); `ultar-lock` has no compact cover.
The bar follows the setting `bar.layout` (`bottom_bar` | `top_bar_dock`, panel "Desktop bar" of the settings
schema; there is no second key `desktop.bar_position`). On a phone the compositor runs in phone mode
(no title bars, the whole work area, edge gestures).
Toolkit bricks (ultar-ui `widgets/brick_phone.rs`, `brick.rs`): `PhoneCell`, `PhoneStatus`,
`Handle`, `Scrim`, `BarButton`; `Card::top_sheet()` and `Card::dock()`.
`Flex::stack()` (ultar-ui `ui/stack.rs`): children in one box, later
  ones on top and hit first; a growing child fills the box, the others sit by `main`/`cross`.
  Tests: `tests/layout.rs` (geometry ltr/rtl, hit), snapshot `stack-corner-normal-*`. Used by the
  overview's close button (inside the card's top end corner, inset 4).

### Brand (docs/BRAND.md §3, §4)

Mark through the icon pipeline (`IconId::Mark`, `accent_text`, never mirrored; `BrickKind::Mark
{points}` for sizes other than 24): overview button 24 (bar, dock, phone), lock and login 48 at the
start of `brand.product` (weight 600, key `lock.brand` removed), label `brand.label.mark`; the
overview's empty state 96 + "no windows". No second mark in the overview.

## Behaviour and limits

### Lock screen security

- Fail closed: the compositor owns "locked"; no input reaches apps while locked; a dying shell or
  lock screen does not unlock; a new lock screen takes over (e2e, real compositor + bus).
- Passwords: Argon2id (m = 19 MiB, t = 2), per-user exponential waits 1 s·2ⁿ up to 300 s,
  persisted; a damaged file makes everyone wait the maximum. Unknown users cost a dummy hash.
- The typed password lives in one pre-reserved buffer that is zeroed on deletion and drop
  (`TextField` password mode, `widgets/text_field/secret.rs`); the bus `Secret` type wipes itself
  and prints `<hidden>`; no secret in logs, Debug output or command lines (`ultar-authd passwd`
  reads stdin).
- The lock screen shows per app only the number of notifications, never their content.

### Banners

The banners wait while the pointer is anywhere on the banner surface (`HostSurface::pointer_inside`). Esc in
an open popup of the shell closes the newest banner first, then the popup; with the keyboard in an app Esc
stays with the app.

### The apps the shell starts

The catalog is the launcher's list (`launcher.list`, `model::apps::from_launcher`) plus the
Assistant, which is no package of the launcher: its tile, pin, search hit and menu open the
helper sheet (`shell/bar.rs` `launch`) instead of asking the launcher. The other 15 apps of the
base system start with their launcher id (`ports/bus.rs` `launcher_id`), the ids the VMware image
installs (`tools/vm/make-vmware.sh` `APPS`).

### Leaving the session (2026-12-24)

Signing out, switching users, restarting and switching off end every app. For the first two the shell names the open apps and
asks (`shell/leave.rs`, `view/leave.rs`; "Cancel" has the focus, Escape does the same; without an open app it happens at once).
Then, for all four, it asks the windows to close first, exactly as their
close button does (`model/leave.rs`, `app/desktop/effects.rs` `leave`): an app with unsaved work shows its own question
and keeps its window. With the last window gone the call is made. When windows stay longer than 3 s, a notice names up
to three of them and offers "Stay" and "Continue anyway"; without an answer nothing happens. Before, the apps ended
without being asked. Test `tests/leave.rs` (real compositor and bus, Linux; counter-test red), `model::leave`.

### A shell for each person (2026-12-25, OFFEN-PLAN 1.6, `architecture/adr-personen.md`)

For each person who comes in front `ultar-desktop` starts its shell anew, with its connections to the compositor and the bus
(`app/desktop/person.rs`): notices, "Recent", searches, the names of files, the helper's sheet and the places of windows went
with the shell before. While nobody is in front it is nobody's shell and looks at no folder. Its own files lie in
`<state>/<account>/`; a removed account's go with `account.removed`. The phone's shell does the same (`ultar-mobile`
`program/person.rs`), also with the arrangement of its home screen.

The shell says whose desktop it shows once the bar and the background are drawn (`shell.person`, only the lock screen takes it).
After the right password the lock screen asks the session service (`session.signed_in`), which answers when the launcher put the
person's files in place, and then waits for that word (`LockState::may_lift`): up to 3 s for a shell that does not come, and for
as long as it takes while the shell still shows somebody else's desktop. If the files cannot be put in place the screen stays
with the reason. A mere lock changes nothing of all this: the same person comes back to the same shell.

Tests (Linux): `tests/leave.rs`, `tests/e2e_person.rs` (real compositor, locked; three changes of persons), `ultar-lock-core`
`session::tests`, `ultar-mobile` `tests/sign_out.rs` and `tests/persons`.

A change of a setting that could not be written (`settings.write_state`) is said by a notice that stays until the value
is on the disk (`model/notes.rs` `unsaved`); the Settings app says it on every page.

### Reading direction

A surface is laid out in the direction of **its own language** (`ultar-surface` `ui.rs`, `ultar-shell-host` `surface.rs`,
the browser's window), not of the `rtl` flag in the compositor's `Configure`: that one follows the compositor's language
and arrives before or after a change of language (an English question was shown right to left, found 2026-12-24).
Test `tests/look_live.rs` (Linux; counter-test red).

### The files of the search

`search.source.files` (Settings › Search) is followed: the search lists files of the person's areas by name, after the
settings (DESKTOP-SPEC §5.1). `--areas /data/ultar/areas` (`rootfs/etc/ultar/services/desktop.toml`) names the root;
the shell reads it with the files group it already has for the desktop folder (`userfiles`, `ids.toml`) – the same areas
Files shows the person in front, never the trash or a drive. `model/file_search.rs` walks home, documents, downloads,
pictures, music, videos and desktop breadth first: names only (no file is opened), no link followed, no hidden name,
at most 5000 names, 20000 entries, 8 folders deep and 500 ms. The walk runs on a worker (`app/desktop/file_scan.rs`)
while the start surface or the overview is open and again when its names are older than 30 s; the loop only takes the
finished walk and filters the names in memory, at most six hits. A hit shows its kind's icon and where it lies
("Documents › Projekte"); choosing it asks the launcher which app opens its `files://` URI (`launcher.resolve`), starts
that app on it and remembers it like a file opened on the desktop. Switched off, no walk runs and the names are
forgotten. `search.file_places` (places to search) is followed since 2026-12-24 (`settings-wiring.md`, section 1).

### Limits

- **Kept per person beside the shell:** the bar's pinned apps (`bar.json`, since 2026-12-21; no file yet: the
  standard pins), the start surface's pins (`start.json`) and the desktop's shortcuts (`desktop.json`).
- **Accessibility settings take effect** only where something follows them; large text and high contrast change
  what the toolkit draws (test since 2026-12-21); an on-screen keyboard exists (`app/osk.rs`); the screen
  reader is a service of its own since 2026-12-24 (`ultar-reader.md`), the shell says when it is on without a voice.
- VPN import (`vpn.import {name, config: Secret}`, refusals with `ConfProblem` + line) and Settings > Network >
  VPN belong to the Settings app (`docs/integration/settings-wiring.md`).
- `qs.vpn`: disabled with the reason without TUN (`NoTun`) – whether the Ultar kernel has TUN today: unchecked.

## Verification

Status: 2026-12-10 · checked against `main` 66d11fd0 · Evidence: Linux

`cargo test --locked -p ultar-desktop` on 2026-12-10: 273 passed, 0 failed (268 before the
fixes of that day), plus `tests/search_tools.rs` (4) added afterwards and run on its own. Among them:
clicks (`clicks.rs` bar/sheets/overview/projection, `clicks_lock.rs` lock/login/keep dialog,
`clicks_grid.rs` app grid and banners – every CLICKS.md entry of these boards has its effect, is
disabled with a reason, or is listed as missing; only `shell.drive` is still listed as missing),
`base_apps.rs` (each of the 16 base apps – the 15 of `tools/vm/make-vmware.sh` `APPS` and the
Assistant – starts from the app grid incl. its menu, from a pinned tile incl. middle click, from the
search and from the start surface's pins and "All apps"; the launcher is asked with an id it lists,
the Assistant opens the helper sheet), `search_tools.rs` (characters, commands, calculator in Latin
and Arabic digits, store catalogue hits), access (keyboard-only paths, screen reader tree), boards
(sizes/positions/colours against the board HTML), screens (snapshots in `tests/snapshots`),
screens_shapes (top bar with app menu, overview with window copies), top (DesktopTop geometry,
`shell.appmenu`), e2e (compositor + bus on real sockets, incl. banners: hover pause, expiry, Esc; a
wrong then the right password in the same lock screen), shortcuts. Protocol (`platform/ultar-compositor`):
`tests/shell_protocol.rs`, `tests/shortcuts.rs`, `tests/layout_switch.rs`, `tests/shell_workspaces.rs`,
`tests/input_routing.rs` (close, maximise and minimise buttons of the title bar; 10 passed on
2026-12-10), `tests/phone_mode.rs` (the compositor's phone mode, which the phone shell
`platform/ultar-mobile` uses).

The files of the search, against 1b79a82d on 2026-12-10 (`cargo test --locked -p ultar-desktop`: 284 passed, 0
failed): `model::file_search` (walk without trash, hidden names and links; budget of names, entries, depth, time),
`tests/search_files.rs` (a name typed in English and Arabic shows the file and where it lies; a click and Enter open
it and remember it; the switch off takes the files away) and `tests/e2e_files.rs` (real compositor, real shell loop with
`--areas` on disk, stand-in launcher on a real bus: Super, the name typed on the keyboard, the walk on the worker, a real
click → `launcher.resolve` and `launcher.start` of the PDF app on `files://documents/Bericht%202026.pdf`). Counter-checks:
without `scan_files` in the loop the end-to-end test times out waiting for the hit; without the switch's check the
switch test fails.

### End to end on the Ultar kernel

`tools/kern-test/desktop-e2e.sh` (in `ci.sh`, and in `vmware-like.sh` on pc + NVMe + e1000e + xHCI +
VMware SVGA II): `examples/desktoptest` sets a test account with `ultar-authd passwd` on stdin, starts
`ultar-init` with the shipped definitions of logd, bus, seat, authd, compositor, lock, sysdialog,
desktop (paths moved, `manual`/`editions` dropped), checks every one runs as its user (801/802/0/813/
811/814/815/816); `tools/kern-test/desktop-qemu.py` then judges screenshots: the session starts locked
(`--start-locked-in system`, docs/integration/vmware.md, "Behaviour and limits") → Space + the test password → desktop bar with the mark →
Super+L (virtual USB keyboard, `sendkey`) → lock cover → Space, a wrong password (still locked) → two incoming
calls in the band, one declined, one answered (still locked, since 2026-12-23) →
the test password → the bar is back: `DESKTOP: ALLES OK`. The VMware image
(`tools/vm/make-vmware.sh`) runs this session; its account's
password comes from `VM_PASSWORD_FILE` or is random (`out/vmware/UltarOS-v2.password`).
- 2026-12-21 (FN-11, branch `offen/fn11-apps`, Linux): the bar's pinned apps are kept per person beside the shell
  (`<state>/<person>/bar.json`, effect `Effect::BarPins` after every pin change; `model::places`
  `the_bar_pins_survive_a_restart`, `tests/desk.rs`); a start from the bar goes into "Recent" (`tests/start.rs`
  `an_app_started_from_the_bar_goes_into_recent`, raising a window is no start), since 2026-12-25 every app that shows its
  first window, however it was opened (`shell/history.rs` `windows_opened`; not the Files window, which is also the choice
  of a file for another app, and not an app of `apps.autostart` at the sign-in), since 2026-12-24 also a file an app
  opened or saved (`launcher.file_used`, `model/history.rs` `file_used`: one entry however its address was written;
  nothing while `search.history` is off; `tests/e2e_files.rs` `a_file_an_app_opened_is_remembered_and_kept`); the shell
  follows `launcher.locales`
  and leaves a removed language pack at once (`a_removed_language_pack_falls_back_at_once`); large text and high
  contrast change what the toolkit draws (`tests/access.rs` `large_text_and_high_contrast_change_what_is_drawn`).
  Not run in QEMU or on the device.

## Open

- see OFFEN-PLAN 1.1b – `vmware-input-e2e` run `usb-xga`: high contrast after a restart, fixed 2026-12-22/23, no red run since.
- see OFFEN-PLAN 7.4 – the call band above the lock screen against the real call service.
- see OFFEN-PLAN 5.4 – the helper's cards and the phone sheet.
- see OFFEN-PLAN 1.9.
