# ultar-wayland – the Wayland bridge for foreign apps

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (X11 programs, drags and clipboard between apps with real programs; branch `offen/w4-fremd`, Linux) / 2026-12-24 (files of the person, assessment of dmabuf, Xwayland and drags between windows; branch `offen/w3-fremd`, Linux) / 2026-12-23 (drag and drop inside a window, text fields, branch `offen/prod-fremd`, Linux) / 2026-12-05 · checked against `main` 4eee87dd · Evidence: QEMU (static bridge on the Ultar kernel, 2026-11-28); Linux (six real Ubuntu apps, 2026-11-28)

## Purpose

A Wayland server for **one** foreign app cell. It passes every window of the app on to `ultar-compositor` as one
ordinary client of the compositor's own protocol, so apps from other systems (GTK, Qt, SDL, terminals) run without
the compositor speaking Wayland. Plan: `docs/FREMD-APPS.md` (stage P1); the compositor and its protocol:
`docs/COMPOSITOR.md`, `docs/integration/ultar-compositor.md`.

## Structure

| Crate / file | Area | Content |
|---|---|---|
| `platform/ultar-wayland` (lib + bin `ultar-wayland`) | platform (5) | A Wayland server in pure Rust (`wayland-server` 0.31 with its Rust backend: no libwayland, statically buildable). |
| `platform/ultar-wayland/examples/uwl-demo.rs` | example | a Wayland app without any library (wire format by hand), for the Ultar kernel where no Ubuntu app exists |
| `tools/kern-test/wayland-e2e.sh` | tools | crate tests + real Ubuntu apps with screenshots; last line `WAYLAND: ALLES OK` |
| `platform/ultar-wayland/examples/uwl-kern.rs` | example | static launcher for the kernel run (compositor, then bridge + demo; no shell needed) |
| `tools/kern-test/wayland-kern.sh`, `wayland-qemu.py` | tools | the static bridge on the Ultar kernel in QEMU, verdict from a screenshot |

### How it runs

```
ultar-wayland [--compositor <socket>] [--runtime-dir <dir>] [--app-id <id>] -- <program> [args…]
```

* Started inside the app cell, **with the app's uid**: the compositor sees an ordinary client of
  that uid (rights, limits and the window budget of that uid apply; nothing is shared with other
  cells). Defaults: compositor `/run/ultar/ui/compositor.sock`, the system compositor's socket (or `ULTAR_COMPOSITOR_SOCKET`), app id
  from `ULTAR_APP_ID`, runtime dir `$XDG_RUNTIME_DIR` (else `/tmp/ultar-wayland-<uid>`, mode 0700).
* It listens on `<runtime-dir>/wayland-0`, then starts the program with `WAYLAND_DISPLAY=wayland-0`,
  `XDG_SESSION_TYPE=wayland`, `GDK_BACKEND`, `QT_QPA_PLATFORM`, `SDL_VIDEODRIVER`/`SDL_VIDEO_DRIVER`,
  `MOZ_ENABLE_WAYLAND`, … set to Wayland (first; X11 second where there is an X display) and `WAYLAND_SOCKET` removed. The child is
  started by fork + exec (`src/run.rs`; written for kernel gap K10, which is fixed since: the kernel releases a vfork parent at `execve`, `docs/integration/kernel-process-wakeups.md` – the fork path stays in the code).
* It ends with the program and returns its exit code (signal → 128 + n). If the compositor goes
  away, the program is ended and the bridge exits with 70; a program that cannot start gives 127;
  wrong arguments 64. Messages in Arabic, English, German (`ULTAR_LANG`/`LANG`).
* The only sockets: the compositor connection, the own Wayland socket and, where the area has `Xwayland`, the X display
  of the cell ("X11 programs").

### Protocols

| Global | Version | Notes |
|---|---|---|
| `wl_compositor`, `wl_region`, `wl_callback` | 6 | damage and buffer damage, buffer scale/transform-free, frame callbacks (≤ 64 per surface) |
| `wl_subcompositor` | 1 | subsurfaces are blended into their window (≤ 32 children) |
| `wl_shm` | 1 | ARGB8888 / XRGB8888; pixels read with `pread` (no mmap → no SIGBUS from a shrinking file), buffer released at commit |
| `wl_output` | 4 | from the compositor's outputs (scale rounded up to an integer, `preferred_buffer_scale` on v6 surfaces) |
| `wl_seat` | 7 | pointer (enter/leave/motion/button/axis/frame), keyboard with an XKB keymap of three groups (Arabic, English, German, generated from the compositor's own layout tables; the active group follows the compositor's layout switch), touch; key repeat stays in the compositor |
| `xdg_wm_base` | 5 | toplevel: title, min/max size, maximize, fullscreen, minimize, interactive move/resize, configure + ack, close; popups with positioner (anchor, gravity, offset; shown as native popups of the window, closed by an outside click when grabbed); window geometry crops the shadow; pings are passed on (a hung app shows as "not responding") |
| `zxdg_decoration_manager_v1` | 1 | server-side by default; an app may draw its own title bar only with the compositor right `CLIENT_HEADER` |
| `xdg_activation_v1` | 1 | tokens accepted (focus stays the compositor's decision) |
| `zwp_text_input_manager_v3` | 1 | the field with the keyboard and its kind reach the compositor (`Request::TextInput`), which shows its on-screen keyboard; that text and the compose key's come as `commit_string` + `done`, editing keys as keys. Hidden or sensitive fields count as passwords. Text around the cursor is not passed on, no preedit |
| `wp_viewporter` | 1 | a part of the buffer shown at a size of its own (nearest scaling); Wine's Wayland driver needs it (since 2026-12-24) |
| `wl_data_device_manager` | 3 | clipboard both ways (text, HTML, pictures, links, ≤ 8 types, ≤ 16 MiB each) and drag and drop (both below) |

## Behaviour and limits

The bridge says once in the log that its program has a window (`ultar-wayland: window 768x456`): from outside a cell nothing
else shows it (`tools/foreign/geraet-fremd.sh`).

### Security and limits

* A wrong or excessive request ends **that Wayland connection** with a protocol error
  (error `no_memory` of `wl_display` for limits); the bridge and its other connections go on. Errors on new
  objects never leave an object without data (that would abort the server).
* Per bridge: 16 connections; per connection 256 surfaces, 128 pools (≤ 512 MiB each), 1024
  buffers, 256 positioners; 64 input objects and data objects of each kind; titles cut to the
  compositor's limit, control characters removed.
* Every native request stays inside the compositor's limits, because a refused request would end
  the native connection and with it every window of the app: at most 30 native surfaces and 8
  popups, buffers within 7/8 of the compositor's byte budget, sizes ≤ 8192. A frame that does not
  fit is dropped (the window keeps its last picture); a window too many ends the Wayland
  connection with `no_memory`.
* Clipboard: copying and pasting need the keyboard focus and a fresh user action (a press within
  8 s; the compositor allows 10 s). Without them the copy is cancelled and the paste returns
  nothing – the compositor is never asked for something it would refuse.

### Drag and drop (`src/drag.rs`, inside a window since 2026-12-23, between windows since 2026-12-24)

Inside the app's own windows and to and from every other window, any type. The bridge hands `start_drag` on to the
compositor (`StartDrag`, `docs/COMPOSITOR.md` §2b) and makes `enter`, `motion`, `leave` and `drop` of what the compositor
tells about the surface under the pointer; the types the program accepts become the answer `AcceptDrag`. Data between two
windows of the app goes through a pipe from its source to its reader and never leaves the cell; from or to another app it
goes through the compositor, once, after the person let go there. A drag starts only from a press still held (its
serial); it ends without a drop when nobody takes the type or no action is agreed, over nothing, with Escape (the app does
not get that key) and with the lock. The app's drag picture is not shown.

### Clipboard (`src/data.rs`, `src/types.rs`, `src/transfers.rs`)

Up to 8 types each way: text under all its usual names, HTML, pictures, links. Several reads at once wait in line (the
compositor allows one transfer per reader); a read that cannot be answered – nothing there, an unknown type, no focus –
closes the program's pipe at once, so no program waits for ever.

### Files of the person (`src/files`, since 2026-12-24)

When the launcher gives the bridge the files channel (`ULTAR_FILES_FD=0`, a socket as standard input), it offers the
program a session bus of its own with the file chooser portal and keeps the copies of the chosen files; the program gets
`/dev/null` as standard input. An Android app needs its standard input for the lines of its runtime: there the channel comes
as a descriptor with the first byte of it (`ULTAR_FILES_FD=arrives`), and the program reads on behind it. The answer of the
portal goes out when the program listens for it, at most two seconds later (Qt listens only once it has heard of its
request). Everything about it: `docs/integration/ultar-foreign.md`, "Files of the person". Without
the channel nothing changes.

### X11 programs (`src/x11`, since 2026-12-24, OFFEN-PLAN 3.21)

Programs that know only X11 (Motif, Xt, Xlib, Tk, old Electron and games) run with an X server of their cell: `Xwayland`
of the Linux area. Decision and alternatives: `docs/architecture/adr-x11-fremdprogramme.md`.

* **Start.** The bridge takes the first free display number (0–63: the socket `/tmp/.X11-unix/X<n>` of the cell and its
  name without a file), sets `DISPLAY` and starts the server only with the first program that connects (`display.rs`); an app that
  speaks Wayland never has one. GTK, Qt and SDL are told to try Wayland first, then X11. The server ends with the app;
  if it ends earlier, the next program starts another. An area without `/usr/bin/Xwayland`: no `DISPLAY`, as before.
* **Windows.** The server is one more Wayland client of the bridge (`-rootless`, pixels in shared memory); only its
  connection sees `xwayland_shell_v1`, which says which surface is which X window. Every X window becomes a native window
  with the compositor's title bar (`shell.rs`); menus and tooltips (`override_redirect`) become native popups of the
  window they belong to: the one the program names (`WM_TRANSIENT_FOR`), else the one in use.
* **Window manager.** A small one, on a thread of its own (`wm.rs`), because the server and the bridge wait for each other
  otherwise. Titles, smallest and largest size, Motif's "no decoration", moving, resizing, full screen and maximised
  (`_NET_WM_STATE`, `_NET_WM_MOVERESIZE`), focus (`WM_TAKE_FOCUS`), closing (`WM_DELETE_WINDOW`; a program that does not
  know it loses its connection). Every window lies at 0,0 of the X screen: a program does not learn where it is, and its
  menus are placed relative to its window.
* **Clipboard** (`clip.rs`): the X selection `CLIPBOARD` both ways under the compositor's rules, up to 16 MiB, pieces
  (`INCR`) of a program included. `STRING`, the text type of old programs, is Latin-1 there and becomes UTF-8 here and the
  other way round (what it does not know: `?`).
* **Who gets in.** The server runs as the app's own user in its cell and takes only programs of this user (Xwayland's rule without
  a key file; `tests/x11.rs` tries it as another user). Within an app its programs see each other's windows and keys, as
  X11 is made; no other app is there to be seen.
* **Limits:** no dragging files into or out of X11 programs, no primary selection (middle click), no OpenGL through GLX
  (no graphics card in the cell), integer scale only, a window's own icon is not shown.

### Assessed and not built (2026-12-24, OFFEN-PLAN 3.21)

* **`zwp_linux_dmabuf`**: nobody could fill such a buffer. The cells have no render node (on purpose: it would open the
  graphics driver to foreign code) and Mesa in them is set to its software renderer; the compositor has no import either.
  It makes sense only together with a decision to give foreign apps a GPU.

### Not supported

* GTK 4 draws its own header bar and does not negotiate xdg-decoration: without the compositor
  right `CLIENT_HEADER` the window would show two title bars. Every `app.foreign` app gets that right
  (`ui.client-header`, `docs/integration/ultar-foreign.md` "Title bars").
* No GPU buffers (`zwp_linux_dmabuf`): apps render in software (GTK with `GSK_RENDERER=cairo`,
  Qt/SDL fall back to shm by themselves).
* No input method of the app's own system (ibus, fcitx), no primary selection, no drag picture,
  no fractional scale (integer scale, nearest scaling for odd scales).
* No layer shell, on purpose: cells get no panels.
* Popups: shown as native popups of their window, at most 8 per window, nested popups are placed
  relative to the window; positioner constraints (flip/slide) are not applied – the compositor
  clamps popups into the window.
* The bridge ends with its program; helper processes of the app that still hold a Wayland
  connection (e.g. `wl-copy` serving the clipboard) end with it.

## Verification

* 2026-12-25 (branch `offen/w4-fremd`, Linux on server1, root): programs of the Linux area (Ubuntu 26.04) in a view like their
  cell's, behind the real bridge and compositor, used with keys and pointer; every line `ALLES OK`:

| Test | Line | Programs, what is done |
|---|---|---|
| `programs.rs` | `LINUX-GTK4`, `LINUX-QT6` | gnome-text-editor, featherpad: open and "save as" through the picker, one and several files, the written bytes |
| `x11.rs` | `X11-WINDOW` | nedit (Motif): window, typed and saved, a menu, larger, Alt+F4 with exit code 0, the server gone with it; another user is refused by the server |
| `x11.rs` | `X11-CLIPBOARD` | xclip in xterm: 1.6 MB copied and read by another app, 1.4 MB of umlauts and Arabic back, byte for byte |
| `wine.rs` | `WINE-WAYLAND`, `WINE-FILES`, `WINE-PICK` | Notepad and every way of `comdlg32` (`docs/integration/ultar-foreign.md`) |

  What their first runs found: Qt programs waited for ever in the file dialog (the portal answered before they listened), the X
  server refused every program (the app's user had no name in the area) – both runs are the counter-checks of the fixes.
  The view of the tests has the devices of a cell, `/dev/tty` too: without it xterm finds no terminal.

* 2026-12-24 (branch `offen/w3-fremd`): `cargo test -p ultar-wayland` green (Linux), new `viewport.rs`, `files.rs` (with a real
  GTK 3 program; GTK 4 was not installed) and `wine.rs` (Notepad of the area's Wine, run by
  `tools/foreign/windows-e2e.sh` on server1: `WINE-WAYLAND: ALLES OK`).

* `cargo test -p ultar-wayland` – unit tests (args, keymap with real libxkbcommon semantics,
  pixels, popup placement) and end-to-end tests: the real compositor (headless, in-process), the
  bridge as its own process and a raw Wayland client: window with its pixels 1:1, click and key
  (incl. layout switch), maximize → bigger configure → bigger window, clipboard both ways with a
  native app, drag and drop (`tests/drag.rs`: a type that is no text dropped and read, nobody takes it, a serial
  that is over, out of the window, Escape), text fields (`tests/textinput.rs`: kind told, text and Enter of an
  on-screen keyboard arrive, nothing without a field, off with the focus and with the window), popup shown/closed by an outside click, Alt+F4 → close → the program's exit code,
  limits, fuzzing. `ULTAR_WAYLAND_SHOTS=<dir>` keeps screenshots.
* `tools/kern-test/wayland-e2e.sh` – the above plus `tests/real.rs` with installed Ubuntu apps
  (each with `WAYLAND_DEBUG=1`, so its own log proves which events arrived): window, click, key,
  typed shell command (terminals), clipboard via `wl-copy`/`wl-paste` (foot), Super+Up resize,
  Alt+F4 close. Last line `WAYLAND: ALLES OK`.
* `tools/kern-test/wayland-kern.sh` – static `ultar-compositor`, `ultar-wayland`, `uwl-demo` on
  the Ultar kernel in QEMU; verdict `WAYLAND-QEMU: OK|FAILED` from a screenshot.

Last recorded results (2026-11-28, server .8: Ubuntu 26.10, commit d011619); not run again on 2026-12-05:

* `cargo test -p ultar-wayland`: 9 unit tests, 5 bridge tests, clipboard, fuzzing (200
  connections, every one ended by a protocol error, the bridge never), 3 limit tests – all ok.
* `tools/kern-test/wayland-e2e.sh`: `WAYLAND-REAL: 6/6 apps OK`, last line `WAYLAND: ALLES OK`.

| App | Window | Click | Key | Typed in shell | Clipboard (wl-copy → wl-paste) | Super+Up resize | Alt+F4 close |
|---|---|---|---|---|---|---|---|
| weston-simple-shm | ok | – (no pointer) | ok | – | – | ok | ok |
| weston-terminal | ok | ok | ok | ok | ok | ok | ok |
| foot | ok | ok | ok | ok | ok | ok | ok |
| gtk4-demo (`GSK_RENDERER=cairo`) | ok | ok | ok | – | – | ok | ok |
| Qt 6 (PyQt6, `QT_QPA_PLATFORM=wayland`) | ok | ok | ok | – | – | ok | ok |
| SDL3 testsprite (`--resizable`) | ok | ok | ok | – | – | ok | ok |

  Screenshots: `out/uwl/e2e/shots/<app>-window.png` and `<app>-maximized.png`.
* Ultar kernel (QEMU, KVM): `tools/kern-test/wayland-kern.sh` → static `ultar-compositor`,
  `ultar-wayland`, `uwl-demo`, started by `uwl-kern`: `WAYLAND-QEMU: OK frame=1280x800
  demo_pixels=350128` (screenshot `out/uwl/qemu.png`).

## Open

- see OFFEN-PLAN 3.21.
