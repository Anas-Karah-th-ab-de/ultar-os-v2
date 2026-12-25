# ultar-web – the Ultar Browser

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 (bookmarks and history in the menu, OFFEN-PLAN 11.8; branch `offen/prod-apps2`, Linux tests) · 2026-12-23 (lookup for the helper 5.3c, activity for the mesh 6.4; branch `offen/prod-hlf2`, Linux tests) · 2026-12-23 ("Save link as…", branch `offen/prod-datei`, Linux tests) · 2026-12-21 (Servo removed, WPE the only engine; questions of the page – dialogs, `<select>`, file fields, context menu – OFFEN-PLAN 2.10b; branch `offen/ent1-entscheidungen`, Linux tests) · 2026-12-21 (UI-9, approved boards, branch `offen/ui9-dateien-tafeln`, Linux tests on the builder) · 2026-12-21 (FN-9, branch `offen/fn9-dateien`, and FN-11, branch `offen/fn11-apps`, both from `main` 93c369e, Linux tests) · 2026-12-17 (password vault, GH-1: branch `claude/project-thread-4a93zy`, Linux tests) · 2026-12-15 · checked against branch `offen/2.5c-browser-wpe` (from `main` 0e64e832 with the browser of branch `tv-box` 65da4554) · Evidence: Linux (`cargo test -p ultar-web`: 73 unit tests and the click/conformance/headless tests green, 2026-12-15, G2), Ultar kernel in QEMU/KVM (`/proc/net/tcp` for the gate: `FDTEST: ALLES OK`, `NETZ: ALLES OK`, 2026-12-15); the full engine WPE WebKit on the PC: see `wpe-engine.md` "PC"

## Purpose

The browser of the system (`apps/ultar-web`, in `tools/release/apps.list`): the browser **window** per the
boards and the browser core (tabs, address field with search, history, downloads, site permissions, tracking
protection) in pure Rust, `#![forbid(unsafe_code)]`, on the compositor (`ultar-surface`) with the window drawn
by `ultar-ui`. Pages are rendered by an engine behind `trait WebEngine`: the WPE WebKit host `ultar-web-engine`
in a process of its own that confines itself (`docs/integration/wpe-engine.md`; the only full engine since 2026-12-21,
Servo was given up, `docs/legacy/servo-engine.md`), the reader engine when the host is missing or refuses, and a headless test engine.

## Structure

| Module | Purpose |
|---|---|
| `engine` | `trait WebEngine` (tabs, load, back/forward/reload/stop, resize, visibility, pointer, keys, protection per tab, permission answers, download cancel, `poll` → `EngineEvent`, `frame` → BGRX pixels, `wake_fd`) |
| `engine::test_engine` | deterministic headless engine: solid-colour pages, history, scripted downloads / permission requests / blocked counts / new-tab requests / crashes by the address path |
| `engine::remote` + `ipc` + `cell` | the out-of-process engine side (host: `ultar-web-engine`): framed binary protocol (`ipc`, fuzzed), frames as shared memory passed with `SCM_RIGHTS` and read by damaged rows (`pread`, no mapping, no unsafe), host started with the socket as stdin, `env_clear`; the page cell description (`CellSpec::page`: bundle read-only, profile + downloads read-write, network; validated, fail closed) |
| `model` | tabs, history (5000, Arabic-tolerant suggestions), downloads (100, page file names made safe), site permissions (default ask; private answers in memory only), settings (search engine, protection, per-site exceptions); files written atomically (`store`) |
| `url` | typed text → address or search; `javascript:`/`data:`/`file:` refused, control characters, length 8192, hosts checked, fuzzed |
| `filter` | EasyList/EasyPrivacy → WebKit content-blocker JSON (port of the old `ultar-web-filter`, 150 000-rule limit keeps exceptions); bin `ultar-web-filter` |
| `chrome` | the window tree per board *DesktopBottom* (tab strip 48+1 `raised`, chips, toolbar 48+1, start page) and `panels` (page panel, download list, menu, settings) |
| `app` | `Browser<E: WebEngine>`: clicks, keys, pointer, engine events, overlays, page picture and size; `Handoff` ("Show in folder" → `launcher.show_file`, toast when Files cannot be opened) |
| `window` | compositor loop: one toplevel, `ui.paint` into a BGRX canvas, `Window::present` (sealed shared memory where the kernel has it), waits on compositor + engine sockets together |
| `bin/ultar-web` | `ultar-web [ADDRESS] [--socket] [--engine] [--profile] [--downloads] [--filter] [--no-cell] [--lang] [--light] [--private] [--dpad] [--direct]` |

Also in `src/`: `engine/reader` (the reader engine), `engine/offline.rs`, `media` (the browser's sound relay on
`platform/ultar-playback`), `privacy`, `catalog.rs`. The page cell of `src/cell.rs` (`network: false`, read-write only the engine folder and the downloads) was
built for the Servo host (`docs/legacy/servo-cell.md`); the WPE host builds no cell and refuses its options, so the
browser no longer starts a host in it (2026-12-21).

The page is a `Picture` node of the window tree: menus, panels, dialogs and their shadows are
painted over it by the toolkit, under a dialog it is dimmed with everything else.

`bin/ultar-web` starts Tor first and gives the host Tor's proxy; without the host (or when it refuses, e.g.
with a cell) the reader engine shows pages. Since 2026-12-11 both say on standard error which way it went – the
app's log (`ulog query --service app-browser`) shows `ultar-tor: bootstrapped` (or `ultar-tor: bootstrap failed: …`)
and `ultar-web: full engine started` or `ultar-web: reader engine started` (device report HW-3 T1 had no evidence
either way). While Tor is still connecting, `ultar-tor` says where it stands whenever that changes and every 30 s
(`ultar-tor: bootstrap after 2 s: 8%: handshaking with Tor relays; directory is fetching a consensus` – Arti's own
status words, no address in them): device report HW-5f70e717 T1 found neither `bootstrapped` nor `bootstrap failed`
60 s after the start and nothing that told why. Device report HW-8 T1 (2026-12-12): the device stood at `Stuck at 8%:
Our internet connection seems filtered`, while the same library (`ultar-tor-port`) on Ubuntu in the same network
bootstrapped – so the cause is in the device, and the status does not name it. Since then `ultar-tor` (`why.rs`) passes
Arti's own `tracing` events to standard error as `ultar-tor: why <level> <target>: …` – warnings of every part and the
details of the channel, circuit and guard managers (why a link to a relay failed: `ConnectionRefused`, a time-out, TLS,
the link handshake), at most 200 lines per process, addresses replaced by `[addr]` (Arti scrubs its own). **The image `make-vmware.sh` builds has no engine host**
(`/usr/lib/ultar/web/libexec/ultar-web-engine` is part of the WPE bundle, `tools/release/web-pc.sh`, which the
image does not carry yet – `wpe-engine.md`, "PC"): there `full engine not available: engine host could not start: No such file or
directory` followed by `reader engine started` is the expected state, not a finding.

The reader engine (`engine/reader`) shows text, links, pictures (`images.rs`: fetched after the page, decoded
in pure Rust within fixed bounds, kept per tab within a budget) and plays sound and video files in their boxes;
no script runs and no style is applied. `--dpad` (Up and Down go from link to link; the TV box)
and `--direct` (no Tor client starts, the reader engine reaches the internet straight and keeps only public
addresses of a name); both are set by the TV box image, `docs/integration/tv-box-rk3128.md` describes them; on the PC the
setting `tor` decides (below). Where the bundle of the box's full engine is installed (WPE WebKit, `docs/integration/wpe-engine.md`:
`HostConfig` with `direct` and `spatial`), `--direct` starts that engine instead; its host builds no cell on the
kernel of the box and confines itself (never root, no new privileges, a system call filter). It reaches the
internet only through the browser's gate (`privacy/gate.rs`): an HTTP proxy on 127.0.0.1 that resolves every
name itself, connects only to public addresses and serves only processes of the browser's own user. When all 128
places are taken a new connection waits up to 20 s instead of being closed unanswered, a failed thread start is tried
again, and the engine closing a tunnel closes it at the site too (2026-12-17; before, idle HTTP/2 tunnels held their
places for minutes). `ULTAR_WEB_GATE_TRACE=1` (lab and `shot` only) writes one stderr line per connection with site,
bytes and duration – never set by the browser, the addresses are the person's history. Through the gate WebKit's small writes leave as one write of about 1500 bytes; on a path that drops full-size packets
these requests never arrived and YouTube stayed at its skeleton – fixed in the kernel (`kernel-tcp.md`, path-MTU black
hole, 2026-12-17): on G1 YouTube loads through the gate, in `shot` the video shows, in the app the whole page. In the
app the player then asked "Sign in to confirm you're not a bot" for this profile after dozens of automated loads that
day; the same engine and gate from the same address with a fresh profile showed the video. The sound of its
pages goes to the browser's own stream socket of the sound server, which the browser names (`--audio-socket`);
without a cell there is no relay in between.

Typing without keys (2026-12-11, from branch `tv-box`, on `main` since 2026-12-15, `app/text.rs`, `window.rs`): the window names the
text field that is typed in to the compositor (`Request::TextInput`), whose on-screen keyboard shows only for a
named field – the address field (kind "address"), the start page's search field, a text field of the page the
engine reports (`EngineEvent::TextField`, message 115: tab, focused, kind 0–9 of `ultar-ime`; an unknown kind is
refused). The keyboard's text (`Event::Text`) goes into the window's field or, while the page has the keyboard,
to the page as key presses with characters. With `--dpad` a remote control operates
the whole window (`Browser::with_remote`, `Ui::set_remote`); `docs/integration/tv-box-rk3128.md` has the rules.
The test engine scripts a page with a focused field by `/field/<kind>`.

### What it uses outside the crate

| Where | What |
|---|---|
| `platform/ultar-ui` (additive) | `Widget::Picture` + `Ui::{set_picture, write_picture, clear_picture, picture_size}` (pixels an app supplies: the web page), `Canvas::{from_bgrx, write_bgrx}`, `Painter::draw_canvas`; `Card::region(fill, edge)` (`CardTone::Region`), `Card::chip(chosen)` (`CardTone::Chip`); `ButtonVariant::Tab(bool)` (closable document tab: padding 12, edge at the start, semibold when shown, role `Tab` + `selected`); `IconButton::status(icon, colour)` (two icons, 52 wide: the tracking-protection button); new field `IconButton::status` |
| `tools/check-layers.toml` | apps → `platform/ultar-surface` allowed (until `platform/app-api` exists) |
| `tools/check-baseline.toml` | every `apps/ultar-web/*` entry removed (0 violations left there) |
| `design/conformance/coverage.toml` | the 9 `browser.*` actions: `missing` → `ok` with implementation and test |
| `tools/design-conformance/browser_boxes.py` (new), `run.sh` | board boxes of the browser window → `apps/ultar-web/tests/fixtures/browser-board.tsv` (`--check` in run.sh), and `cargo test -p ultar-web --test design_conformance --test clicks` |

Breaking for exhaustive matches in other crates: new variants `Widget::Picture`,
`ButtonVariant::Tab`, `CardTone::{Region, Chip}`; struct literals of `IconButton` need `status`
(none exist outside ultar-ui).

## Behaviour and limits

### A link while the browser runs (OFFEN-PLAN 2.7, 2026-12-24)

A link another app, the search or another device opens comes to the browser that runs and gets a tab in front; the wish for another
window (middle click in the dock) gets an empty tab. The profile – history, cookies, passwords – belongs to one process, so
there is never a second one: the launcher says `launcher.opening`, the browser fetches the address with `launcher.take_opening`
and takes the focus with the token that came along. Only `http` and `https` arrive (the manifest's `[open] schemes`).

### Questions of the page (OFFEN-PLAN 2.10b, 2026-12-21)

A page never draws over the browser: the engine reports what it asks and the browser shows it as its own
dialog or menu and answers (`src/engine/page_ui.rs` types, `src/ipc/page_ui.rs` events 116–119 and commands 17
`PageAnswer`, 18 `Edit`, `src/app/page_ui.rs`):

- `alert`/`confirm`/`prompt` and "leave this page?" → the browser's dialog with the site named (`web.page.*`);
  Esc and closing the tab answer "no"/"stay". Texts are cut (4096 characters).
- `<select>` → a menu of the options (at most 256, labels cut at 160); disabled options and groups cannot be chosen.
- `<input type=file>` → the system picker (`launcher.pick`, `ultar_pick::Picker::ask_answered`, feature `bus`; bus
  rule `app.browser`); each picked file is copied into `<profile>/engine/uploads/` (at most 256 MiB, a safe name, a
  second file of the same name gets a number in front) and only the copies go to the engine. A field that takes
  several (`multiple`) asks after each file: "Add another file" or "Done" (at most 16); closing that question hands no
  file, a cancelled further choice hands those chosen before. The folder is emptied before the next field.
- Context menu (secondary click on the page) → open link / image in a new tab, "Copy link address" (the browser's
  window offers it to the system's clipboard: `SetSelection` with the serial of the last press, `SendData` when
  somebody pastes; at most 8192 bytes), "Save image as…" (the person names the file in the picker, `Purpose::Save`;
  then the engine downloads the picture – command 19 `Download` – as an ordinary download; when it is complete the
  browser writes it into the chosen file, at most 256 MiB, and removes the copy from the downloads folder and its
  line; disabled while the picker is busy), "Save link as…" (2026-12-23, OFFEN-PLAN 9.2c: the same way for what the
  link names; a file that cannot be written there or is larger than 256 MiB stays in Downloads and the toast says so),
  cut/copy/paste/select all, back, forward, reload.
- What WebKit itself copies from the page ("Copy"/"Cut" of the context menu, Ctrl+C) comes as event 120 (`Copied`,
  at most 60 000 bytes) and goes the same way to the system's clipboard. The window offers only while it has the
  keyboard and a key or button press lies back at most 8 s (`window.rs` `Clip`; the compositor takes an offer only
  then and would end the window otherwise): a page that copies on a timer puts nothing on the clipboard.
- Pasting from the system's clipboard (2026-12-24, `app/paste.rs`, Linux): Ctrl+V in a text field of the page and
  "Paste" of the context menu read the clipboard (`ReadSelection`, at most 64 KiB, under the same rule of keyboard and
  recent press). A text of another program is typed into the field like the on-screen keyboard's (at most 20 000
  characters; line breaks become spaces, because a field of one line cannot be told from one of several and Enter
  would send the form; the page gets no paste event). What the page copied last is pasted by the engine itself, with
  its formatting. Ctrl+V, Ctrl+C and Ctrl+X in the address field use the system's clipboard too (before, they reached
  nothing outside the window).
- One question at a time: further questions of the window wait; the question of a closed tab is answered "no",
  in the browser and in the host.

### Clicks (`docs/ui/CLICKS.md`) and keys

`browser.tab` show · middle click closes; `browser.tabclose` (Ctrl+W; the last tab closes the
window); `browser.newtab` (Ctrl+T; caret in the start page's field); Ctrl+Shift+N private tab;
`browser.back`/`forward` (Alt+Left/Right, disabled without history); `browser.reload` (F5; while
loading the same place is "Stop loading", Esc stops too; on the start page it empties the start page's field and
puts the caret there); `browser.address` (both fields: Enter
opens or searches, refused input is the field's error message, Ctrl+L (marks the address, so that typing replaces it; since 2026-12-23), Down opens history
suggestions); `browser.shield` (page panel: blocked count when the engine counts, "Protection for
this site" – switching reloads the page –, camera/microphone/location/notifications Ask/Allow/Block,
connection state; opening switches nothing; without a site – start page, a file – it opens the settings with the
protection for every page); `browser.downloads` (list with progress, Open – in a
new tab –, Show in folder, Cancel, Clear). Browser menu: Menu key, F10, Alt+F, secondary click on
the tab strip or toolbar (New tab, New private tab, Downloads, page panel, Settings). Site
permission requests (camera, microphone, location, notifications) are asked in the **system dialog**
(`sysdialog.permission`, `src/app/ask.rs`, OFFEN-PLAN 7.11): the browser shows no dialog of its own;
the dialog names the app by the caller's bus identity (`app.browser`, `ultar-dialog-core`
`permission_from`) and the site verbatim in its own text (`dialog.permission.site`). One question at a
time on a thread of its own (the window looks for the answer every 100 ms while asking); "Always" is
kept for the site (in a private tab only until the window closes), "This time" answers the page only,
"No" and no answer refuse and keep nothing. Without the bus (`ULTAR_BUS_SOCKET` unset) every request
is refused, never allowed unasked. At most 16 requests wait, more are refused.

### Way to the internet: direct by default, Tor as a switch (OFFEN-PLAN 2.5c, 2026-12-15)

Since 2026-12-15 the browser on `main` goes **straight to the internet** by default, as on the TV box; Tor is a
switch in the browser's settings ("Browse through Tor", `web.settings.tor`, key `tor` in `settings.tsv`, default
off). The switch is read when the browser starts: a change shows the toast `web.settings.tor-restart` and applies
from the next start. `bin/ultar-web` says which way it took (`ultar-web: route direct` / `ultar-web: route tor`).

- **Direct** (`tor` off, or `--direct`): the full engine where its bundle is installed (WPE WebKit,
  `/usr/lib/ultar/web`, `wpe-engine.md`), through the browser's gate (`privacy/gate.rs`: resolves every name itself,
  connects only to public addresses, serves only the browser's own user); else the reader engine straight
  (`Route::Direct`, only public addresses of a name).
- **Tor** (`tor` on): the Tor client starts in the browser as before. The full engine gets the same gate, but the gate
  reaches every site through Tor's SOCKS port by its name (`Gate::start_via`, SOCKS5 with the name, RFC 1928, user and
  password RFC 1929 – the engine never sees Tor's password, no name is resolved outside Tor; an address or a name of
  this device or the local network is refused with 403). If the WPE host does not start, the reader engine over Tor
  shows the pages (the Servo host was removed on 2026-12-21); if Tor itself does not start, no page goes out (`Offline::NoTor`).

Why: the cable network of the test bench filters Tor (OFFEN-PLAN 7.20, `Stuck at 8%` also on Ubuntu there), and with
Tor as the only way the browser showed no page at all in such networks. The gate needs the kernel's table of TCP
connections (`/proc/net/tcp`, `ultar-hal-system` `tcp_peers`): the Ultar kernel has it since 2026-12-15
(`procfs.rs` `net/tcp`, `socket.rs` `tcp_text`; an accepted loopback connection keeps 127.0.0.1 as its local address).

### Password vault (KeePass, GH-1, 2026-12-17)

Menu → **Passwords** (`web.menu.passwords`) opens a panel at the shield: while locked it lists the KeePass files
(`.kdbx`, KDBX 3.1/4, no links, at most 20) in `Documents` beside the download folder and in the download folder,
and asks for the master password; while open it lists the logins for the page with "Fill in user name" and
"Fill in password" and "Lock". `src/model/vault.rs` reads the file with `keepass` =0.18.9 (MIT, no `unsafe`),
`src/app/vault.rs` drives it, `src/chrome/vault.rs` builds the panel.

- **Read only.** The vault is never written; the browser keeps no passwords of its own.
- **Checked before the key is derived:** file ≤ 32 MiB; Argon2 ≤ 512 MiB memory, ≤ 100 passes, ≤ 16 lanes;
  AES-KDF ≤ 50 million rounds; KeePass 1 (`.kdb`) refused. A crafted file cannot take the window's memory or
  minutes of its time. The key is derived on its own thread; the window stays responsive.
- **The master password** leaves its field at once (the field is emptied, also after a wrong one); the
  passwords are kept in `Zeroizing` strings and zeroed when the vault locks: "Lock", 5 minutes without use, and
  the window closing.
- **Typed in, never copied.** A login goes only into the page's focused field, as keys – never onto the
  clipboard – and only when the page is https, its host is the login's host or one below it
  (`login.bank.example` for `bank.example`, never `bank.example.evil.net`), the password only into a password
  field and the user name never into one. Entries in the KeePass recycle bin and entries without an address or
  password are left out.
- Limits: no key files, no YubiKey, no TOTP; one vault at a time; entries are matched by host only (no app
  links, no `KP2A_URL` fields); not run with the full engine or on the Ultar kernel (whether the browser's cell
  sees `Documents` there is unchecked).

### Limits

- **Menu button:** the board has no menu button; the menu is reachable by keyboard and secondary
  click. Proposal for the boards: a `browser.menu` icon button at the end of the toolbar.
- **Site permissions** go through the system dialog since 2026-12-05 (`[permissions] bus =
  ["sysdialog.permission"]` in the manifest, rule `app.browser` in `bus-policy.toml`). The question is
  shown by the system dialog service (`ultar-sysdialog`/`ultar-mobile-dialog`), which alone holds
  `ui.system-dialog`; the browser only asks. Not run on a device.
- **Show in folder** asks the launcher (`launcher.show_file`, `src/app/handoff.rs`, 2026-12-24): Files opens in the
  folder with the file selected; a refusal or no answer is said (`web.handoff.failed`). Without a bus (development) the
  browser starts `ultar-files --select FILE` itself. Open uses a `file://` tab.
- Blocked counts appear only for engines that report them.
- **No page at all:** when Tor does not start (no page goes out without it) or neither the full engine nor the
  reader engine starts, `bin/ultar-web` opens the window over the offline engine (`src/engine/offline.rs`). Every
  load and every reload then fails at once, and the toast says why (`WebEngine::unable`, `Offline::NoTor` →
  `web.offline.no_tor`, `Offline::NoEngine` → `web.offline.no_engine`) – before 2026-12-10 it said "This page
  stopped working. Reload to try again", which a reload never cured.
- An ordinary download goes to the download folder without a question; where a file goes is chosen with "Save link
  as…" and "Save image as…". The browser reports no activity to the mesh.
- `scripts/build-ultar-web.sh` is replaced (2026-12-21) by a note that points to `tools/release/web-pc.sh` (PC,
  `wpe-engine.md`, "PC") and `tools/release/web-bundle.sh` (TV box).
- Not tested: on a real display/compositor session with the WPE engine started by the browser on the PC, on aarch64,
  the browser on the Ultar kernel.

### Menu button and zoom (UI-9, 2026-12-21)

After the board `BrowserMenu` (B23): a button "Browser menu" at the end of the toolbar opens the menu
below it (Alt+F, F10 and the Menu key as before), a second click closes it. The menu has one zoom row as on
the board, "Zoom  [−] N % [+]" (`panels::zoom_row`, a menu row of buttons, `MenuItem::row`; the arrows
move between the buttons, the middle one goes back to 100 %; also Ctrl+−, Ctrl+= / Ctrl++, Ctrl+0):
10 % steps from 30 to 300 %, kept per tab (`Tab::zoom`) and sent to the engine (`WebEngine::set_zoom`; engine protocol
version 3, command 20 `Zoom(tab, percent)`; the WPE host calls `webkit_web_view_set_zoom_level`
through `uw_tab_zoom`). The reader engine leaves the size of its text to the system. The board
`DesktopBottom` shows the button too (the owner approved this change of the board on
2026-12-21); `tests/design_conformance.rs` checks its place, `tests/menu.rs`
`the_zoom_is_one_row_of_buttons` and `the_keys_move_between_the_buttons_of_the_zoom_row` the row.

## Verification

- 2026-12-21 (OFFEN 9.16): only comments and the old build script changed; `lib.rs`, `engine/remote.rs` and `cell.rs` name the engine host `ultar-web-engine` (Servo or WPE) in a cell without network; `scripts/build-ultar-web.sh` now only points to `tools/release/web-pc.sh` / `web-bundle.sh`. No test run needed for this.

Run on 2026-12-10 (Linux, `cargo test --locked -p ultar-web`, `main` 1b79a82d with the fixes of that day): 74 tests,
all green (72 before).

| Target | Tests |
|---|---|
| `ultar-web` unit (`src/`) | 47 (url incl. fuzz 20 000, ipc incl. fuzz 30 000, store, settings, permissions, history, downloads, tabs, cell, filter, test engine, offline engine, reader engine – an unreachable site shows why, in Arabic –, media relay, privacy, catalogs, handoff) |
| `tests/clicks.rs` | 14 – every `browser.*` click, menu, settings, shortcuts, prompts, private tabs, page input, crash, suggestions; reload and the shield on the start page (2026-12-10: they did nothing before); the history outlives the window and "Clear history" empties it on disk |
| `tests/design_conformance.rs` | 4 – 12 board elements' boxes ±1 point, disabled states, colour samples (strip, lines, chips, field, start page), protection green |
| `tests/ui_headless.rs` | 3 – ar/en × dark/light: theme colours, RTL mirroring, page pixels in the window, roles/names/translations |
| `tests/offline.rs` | 2 – the offline engine: opening an address and Reload say that no page can be loaded and why (no Tor, no engine), not "the page stopped working" (red with the old text); the texts in ar/en/de |
| `tests/vault.rs` + `model::vault` unit (2026-12-17) | 3 + 5 – a login is typed into the fields of its own site (user name not into a password field, password only into one), a look-alike or http site gets nothing, a real KDBX 4 file from `Documents` opens with its master password (a wrong one is refused and emptied) and locks after idle; KDF limits for KDBX 3 and 4, recycle bin left out, host rule, files without links |
| `tests/remote_engine.rs` | 4 – stand-in host: ready, commands, shared-memory frame via SCM_RIGHTS read by rows, protocol violations, missing host, the cell without network |
| `ultar-ui tests/w8_browser_bricks.rs` | 2 – picture, region/chip, tab button, status button (not run 2026-12-10) |

Branch `tv-box`, 2026-12-11 (Linux): `cargo test -p ultar-web` green with `tests/typing.rs` (7) and two more
protocol tests; `cargo test -p web-e2e` (2) runs the real window loop in a real compositor with an input method
(`docs/integration/tv-box-rk3128.md`, Prüfung).

The choice of engine (`engine/choice.rs`: WPE host → reader engine → no pages; with Tor wanted nothing goes out beside it,
also when Tor's address cannot be read) is tested with stand-ins (`tests/engine_choice.rs`, 2026-12-23; in the source, 2026-12-21: one host is started, no page cell, the Servo host and its tools are gone); the
questions of a page (2026-12-21, Linux, server 192.168.10.163): `tests/page_ui.rs` against the test engine (dialogs
answered, `<select>` offers only what can be chosen, a file field gets the picked file as a copy, several files one after
the other, closing the "more files" question hands none, context menu opens links and edits, "Copy link address"
offers the address once, "Save image as" writes the downloaded picture into the named file and leaves no copy, a closed
tab's question is answered no, what a page copied is offered); `window.rs` `clip_tests` (an offer needs the keyboard and a
press of the last 8 s); `tools/web-e2e/tests/clipboard.rs` (the real window loop in a real compositor: Ctrl+C through
the compositor's input on a page of the test engine, the clipboard bridge client is told of the copy and reads the
page's text); with the real WebKit through the engine host: `wpe-engine.md` „Prüfung“; each
engine is tested alone. Bookmarks and history (2026-12-23, `app/places.rs`, `model/bookmarks.rs`, `tests/places.rs`): the browser
menu has the submenus History (Ctrl+H) and Bookmarks (Ctrl+Shift+O) of the board BrowserMenu, both feed the suggestions of
the address field; bookmarks are kept in `bookmarks.tsv`, history as before (switch and clearing unchanged). A page to
manage bookmarks or the whole history, saving passwords (the KeePass vault is read only) and translation (DESKTOP-SPEC §9)
are not built;
### Looking something up for the helper (OFFEN-PLAN 5.3c, 2026-12-23)

`ultar-web --helper` (no window, `[service]`, `start = "on-call"`, bus service `web`, `src/lookup.rs`) answers
`web.lookup { words }` with titles, addresses and short texts. Only `system.agentd` may call it, and the helper calls it
only after the person confirmed the exact words in the system dialog, each time. It always goes through Tor (a Tor
folder of its own), asks one search page over https, and refuses local addresses. It leaves after two minutes without
a call. For it the manifest asks for the right `background`. Not run against the real network yet.

### Continue on another device (OFFEN-PLAN 6.4, 2026-12-23)

`src/app/activity.rs` tells the mesh the page in front (`mesh.set_activity`: title and address) and takes it back when
nothing or a **private** tab is in front; a private page is never named. Only http(s) pages count.

### On the device (OFFEN-PLAN 2.10b, 11.1, 11.8, 7.6a, 7.10a, 1.9)

`tools/geraet-oberflaeche/geraet-ober.sh vorher|aussen|nachher|weg <account>`, as root on the device, busybox only. `vorher` puts a
test page on `127.0.0.1:8096` (list, questions, two files, link, picture, cutting, pasting three lines into a field and
into an editable part, scripts) and files into the person's documents, and starts a watcher that notes when bookmarks,
history, vault, the developer's keys, the camera's answers and the bar change. The clicks in between are for a person or
the remote control; the page says itself what is right, its answers stand in the log of the test server. `nachher` judges:
last line `OBER nachher: ALLES OK`. Tried on 2026-12-25 against a rebuilt tree with busybox alone and a headless browser
(without the clicks 18 of 19 checks fail); the run on the device is open.

## Open

- see OFFEN-PLAN 2.5c – the WPE engine of the PC in the image and on the device.
- see OFFEN-PLAN 2.10b – questions of the page on the device; CJK/Thai fonts.
- see OFFEN-PLAN 6.4, 5.3c – "continue there" and the lookup on the device and over the real network.
- see OFFEN-PLAN Abschnitt D.

## History

- 2026-11-24: the window and core rewritten (the old copy with WPE FFI and 160 `unsafe` replaced); the engine
  was planned as WPE WebKit in a host of its own.
- 2026-11-28: owner's decision for Servo as the full engine (`external/servo-host`); the WPE plan is no
  longer followed (its text is in the Git history of this file).
- 2026-12-21: owner's decision: Servo is given up, WPE WebKit is the only engine (OFFEN-PLAN 2.10). The Servo host,
  its scripts and runs are removed; the browser no longer tries it after WPE.
- 2026-12-17: the browser's cell had no sound – `/run/ultar/audio` is now shared read-only into every cell
  (`launcher.toml` `shares`), G1: sound in the browser (person). The engine host acknowledges a picture as soon
  as it is sent (WebKit draws the next one while the browser shows the last); the stutter on G1 is unchanged by
  it (CPU drawing without GPU, OFFEN-PLAN 2.5c).
- 2026-12-17: password vault from a KeePass file (GH-1, `keepass` crate), typed only into the page's own fields.
- 2026-12-18: downloads go to the person's downloads area (`$ULTAR_AREAS/downloads`) – on G1 the Chrome `.deb`
  stayed in the browser's own `/data/Downloads`, and the files app showed „Downloads“ empty.
  A finished download is set to 0644: the engine writes under the cell's umask 077, and the service for programs
  of other systems refused the 0600 `.deb` („cannot install this file from here“).
- 2026-12-21 (FN-11, branch `offen/fn11-apps`): the address field's paragraph is left to right also in an Arabic
  window (it showed `/https://…` on G1, 2026-12-18); Linux: `tests/typing.rs`
  `the_address_field_is_left_to_right_in_an_arabic_window`; not seen on the device yet.
- 2026-12-23 (OFFEN-PLAN 11.8): bookmarks, history menu, suggestions from both.
