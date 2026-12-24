# Ultar OS v2 in VMware Workstation

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-10 · checked against `main` 66d11fd0 · Evidence: QEMU (gates `vmware-like.sh`, `vmware-input-e2e.sh`; the registration check of all 15 apps and the search step for the other ten apps, both from 2026-12-10, not run yet); VMware Workstation itself only by hand by the owner

## Purpose

`tools/vm/make-vmware.sh` builds a VMware Workstation machine from the tree, `tools/vm/install-vmware.ps1` puts
it on the Windows PC and starts it, `tools/kern-test/vmware-like.sh` is the kernel gate on the same kind of
hardware. **QEMU is the test bed for all of it; no tool starts VMware Workstation itself.** The owner ran images
in VMware Workstation by hand; the faults found there are listed under Behaviour and limits.

## Structure

### What the kernel has for VMware's virtual hardware

| VMware device | Kernel | Checked in QEMU with |
|---|---|---|
| UEFI firmware, GOP frame buffer | `efi.rs`, `grafik::init_gop`, `/dev/fb0` | OVMF, `-vga std` and `-vga vmware` |
| VMware SVGA II (15ad:0405) | **no driver**: the firmware's GOP picture and resolution stay (no mode change, no acceleration) | `-vga vmware` |
| NVMe (`nvme0`) | `drivers/nvme.rs` (MSI-X or MSI, else polled) | `-device nvme` (start disk, installer target) |
| SATA/AHCI (`sata0`) | `drivers/gen_ahci.rs` (interrupt, else polled; disks only, no CD/DVD) | q35 AHCI (start disk, installation medium) |
| LSI Logic SAS/parallel, BusLogic, PVSCSI, IDE (PIIX4) | **no driver** | – |
| e1000 / e1000e | `drivers/gen_intel_eth.rs` (8086:100e, 10d3, …) | `e1000`, `e1000e` |
| vmxnet3 | **no driver** | – |
| xHCI (`usb_xhci`) | `drivers/gen_xhci.rs`: keyboards, mice, absolute tablets (HID report descriptor), hot-plug, hubs, mass storage (BOT); the controller is polled, its interrupt is switched off in the code (`USE_INTERRUPT = false`, OFFEN-PLAN 4.7b) | `qemu-xhci` + `usb-kbd`, `usb-tablet` |
| UHCI/EHCI (`usb`, `ehci`) | **no driver**: what VMware attaches there is not seen | – |
| PS/2 keyboard and mouse (i8042), VMware absolute pointer (backdoor) | `drivers/ps2kbd.rs`, `drivers/ps2maus.rs` | i8042, `vmmouse` of QEMU |
| HD audio (`hdaudio`) | `drivers/gen_hda.rs`; the machine is built without sound | – |
| VMCI, PCI bridges, PCIe root ports | bridges: `drivers/bruecke.rs`; VMCI is turned off in the `.vmx` | PCIe root port in `ci.sh` |

PCI is read through the ports `0xCF8/0xCFC` over all 256 buses, so devices behind VMware's PCIe root ports are
found without the PCIe configuration space. Nothing essential is missing for a start.
In VMware the kernel line "every device has a driver" will not appear (SVGA II, PIIX4 IDE, UHCI/EHCI are
listed as driverless) – that is expected and does not stop anything.

### Session start by the kernel: `/etc/ultar/session`

In `start::init_starten` (called from `main.rs` on an installed system): when the system partition holds
`/etc/ultar/session` with the word `init`, the kernel starts `/sbin/ultar-init` (else `/usr/bin/ultar-init`)
as PID 1 with the system language in `ULTAR_LANG`, instead of `ultar-shell`. Without the file, with another
word, or when the program is missing or does not start, everything is as before (`ultar-shell`, then the
start page).

### The machine

`make-vmware.sh` → `out/vmware/UltarOS-v2/{UltarOS-v2.vmx, UltarOS-v2.vmdk}`, `out/vmware/UltarOS-v2.zip`
(+ `.sha256`), logs and screenshots `out/vmware/UltarOS-v2-*.{log,ppm}` (`.png` with Pillow).

* Disk: written by the installer's engine (`ultar-install-headless` on the build computer: the wizard and the
  writing engine of `ultar-installer-ui`, medium image → empty 4 GiB disk file; until 05.12.2026 the kernel's own
  installer in QEMU):
  `ULTAR-EFI` (loader), `ULTAR-BOOTCTL`, `ultar-kernel-a/b`, `ultar-system-a/b`, `ultar-data`; then
  `qemu-img convert -O vmdk` (monolithicSparse).
* System: `/sbin/ultar-init`, the shipped `init.toml`, `ids.toml`, `bus-policy.toml`, rights and seat files,
  the shipped service files `logd`, `bus`, `settingsd`, `devd`, `seat`, `authd`, the app launcher and the
  services the shell talks to (`sessiond`, `powerd`, `notifyd`, `calendard`, `audiod`, `mediad`, `captured`,
  `netd`, `btd`, `volumed`, `displayd`, `accountd`), and `compositor` without its line `manual = true` (this
  image has no `ultar-shell` that would drive the same display); plus the desktop session (lock, sysdialog,
  desktop: the shipped definitions without `manual`; one account, password from `VM_PASSWORD_FILE` or random
  in `out/vmware/UltarOS-v2.password`). `/bin/busybox` when the build computer has a static one. Language:
  `LANG_CODE` (default `ar`) on `ULTAR-EFI` and in the system.
* System apps: Settings, Files, Store, Phone and the browser, each a package (`/usr/lib/ultar/apps/<id>.uap`)
  signed with the system key and installed by a one-shot service `app-<id>` (`ulaunch install` on the
  administrator's socket) at every start; the launcher runs each in its cell as its own user.
* Start: firmware → `ultar-loader` (slot A) → kernel (start picture in Arabic) → `ultar-init` (PID 1) → logd,
  seat, bus, compositor, devd, settingsd, authd, launcher and the shell's services → compositor on `fb0`,
  **locked**: the lock screen first, the account's password unlocks, then the shell's bar (Arabic: mirrored),
  sheets, overview, app grid; Super+L locks again. `ultar-shell` (the old surface) is not in this image. The
  check (`vmware-vm.py check`) wants the lock screen (and no bar) on the screen and every app installed.
* `.vmx`: hardware version 16, `firmware = "efi"`, 4 GiB, 4 processors, NVMe disk, e1000e (NAT), UHCI/EHCI +
  xHCI with VMware's USB pointer on the xHCI, PS/2 keyboard, no sound, no VMCI, `serial0` → `serial.log`
  beside the `.vmx` (the kernel's whole log – the first thing to read when the screen stays black).
* Checks (`tools/vm/vmware-vm.py check`, each on a copy-on-write layer, the `.vmdk` is delivered unstarted):
  the raw disk on NVMe, the `.vmdk` on NVMe with the VMware SVGA II adapter, the `.vmdk` on AHCI. Verdict
  `VMWARE-CHECK: OK` needs the `[boot] slot` line of the loader, `ready` of the six services, `start` of
  both windows, `settled`, no refused or ended service (a one-time step may end; so may, with code 0, the two E610 driver processes `netztreiber-e610*`, whose card the virtual machine does not have, and `netztreiber-e1000`, whose card the kernel keeps where it cannot isolate it – `tools/vm/vmware-vm.py` `NO_DEVICE`), no panic, no virtio device, and at least 1 000 pixels
  of each window colour on the screenshot. A one-time step (`oneshot = true`: the app installations, `ident`,
  `firstboot`) ends on purpose: its exit line with `code=0` and the mark `one-time step done` that ultar-init
  writes for every oneshot unit is not counted as ended; another code or a signal is.

### Installation machine

`INSTALLER_IMG=1 tools/vm/make-vmware.sh` also writes `out/vmware/UltarOS-v2-installer.zip`: the installation
medium as a SATA disk (`UltarOS-v2-medium.vmdk`, VMware's AHCI – the kernel reads disks only, no CD/DVD, so the
medium is not an ISO), an empty sparse NVMe disk as the target (`UltarOS-v2-target.vmdk`, `TARGET_GIB`, 32) and
`README.txt`. No account is in it: the installer creates it. The machine starts from the medium (the target has
nothing bootable); after "Restart" on the last step power it off and remove the SATA disk, then it starts from
NVMe. On the PC: `install-vmware.ps1 -Installer -Zip <zip>`. GitHub: Actions → "Installer image" → Run workflow
(artifacts `UltarOS-v2-installer-vmware` and `-usb`).

## Behaviour and limits

### Input, lock screen and apps: faults found in VMware and their fixes

Found in VMware Workstation 26 on the image of `b18f58b` (desktop drawn, no input, no lock screen, nothing
opens); reproduced in QEMU with the same disk and only emulated devices (`tools/vm/vmware-input.py`).

| Symptom | Root cause | Fix |
|---|---|---|
| Keys do nothing (USB and PS/2) | the kernel's input nodes had **one** event queue each: whoever read first took the event. In this image `ultar-init` is PID 1 and watches every node with volume keys for its emergency exit (`rescue.rs`, Vol+ and Vol− held) – every keyboard has them – so it read away the keys before the compositor (in the desktop gate `ultar-init` is not PID 1: no watch, no loss). Pointer nodes have no volume keys and were not affected | kernel `input.rs`, `eingabe.rs`: one queue per open descriptor (as Linux' evdev clients); every reader gets every event; a descriptor of a number that now belongs to another device reads `ENODEV` |
| Desktop visible at start, before any password | the compositor locked only on the first lock surface, Super+L or Ctrl+Alt+Del; nothing locked at boot (the lock screen stays hidden until told) | compositor `--start-locked-in system` (`Config::start_locked`): the session starts locked in the boot profile `system` (`ULTAR_PROFILE`, now passed to every service by `ultar-init`), not on the installation medium. Nothing but the lock screen is drawn or gets input until it unlocks with the password; a lock screen that attaches is told `SessionLocked{true}` at once and shows itself. Test `tests/start_locked.rs` |
| Clicking Settings, Files, Store, browser, phone opens nothing | (1) no app launcher and no app in the image; (2) the shell asked the launcher for `org.ultar.settings` etc., which can never be a launcher id (system apps have one-part ids, `install.rs`); (3) apps could not reach the bus at all (every bus socket is a service's own, `0660` + its group), Settings and Files end without it; (4) the Store looked for `/run/ultar/ui/compositor`; (5) no `ultar-phone` program; (6) the browser ends when its engine bundle (WPE WebKit, aarch64 only) is missing | (1) image: launcher, the shell's services, the apps as signed packages, one-shot installs, `accept_missing = ["net"]` (the kernel has no network namespaces); (2) shell `ports/bus.rs` maps `org.ultar.<id>` ↔ `<id>`; (3) bus socket `/run/ultar/appbus/bus.sock` = identity `app.shared` (`0666`, ≤ 32 connections, only rule `app.*`), bound read-only into every cell (`launcher.toml` `shares`); (4) the shipped socket; (5) `apps/ultar-phone/src/bin/ultar-phone.rs` (without a call service every request says it is not reachable); the phone draws its own header, which needs the compositor right `ui.client-header` – the launcher did not know it, so the compositor ended the phone's connection at once: new launcher permission `ui.client-header` (system apps get it at installation), the phone's manifest asks for it; (6) `engine::offline`: the window opens, every page load fails at once |
| Settings: "service not available" on every page although every service ran (owner, main `da001df`) | apps reached the bus only as one shared identity `app.shared` (rule `app.*`: update/notify/media); `app.settings` existed in the policy but no peer could ever be it, and even that rule lacked `settings.list/set`; Network, Bluetooth and Sound were "not available in this version" pages; About read `/etc/os-release`, which a cell does not see; Files got no file area; every cell got the bus socket | per-app bus identity: `ultar-busd --listen-apps` + the launcher's uid map (`bus-apps.toml`), socket bound only into cells of apps that declare bus access (ultar-launcher.md §8); policy rules per system app (`app.settings`: settings/display/devices/update/account/net/vpn/bluetooth/audio read+change, `power.state`, never `*.admin`; `app.files`; App-Builder); image manifests take `[permissions]` from `apps/*/ultar-app.toml` (new: phone); Settings pages Network/Wi-Fi, Bluetooth, Sound show the services' retained state (`view/status.rs`), About falls back to `/usr/lib/os-release`; file areas for system apps (`/areas/<name>`, group `userfiles`); each opened page writes `ultar-settings: page <area> <ok\|error key>` to stderr (log `app-settings`) |
| Settings, maximized: a stray narrow column at the left (a "1" badge, letters one below the other); in the normal window the content was cut off; Accounts: the cards lay over each other, text broke letter by letter (owner, 1024x768) | pages had the boards' fixed columns (Displays 640 + the rest, Accounts 320 + rest + 336) whatever the window's width - the column that got "the rest" was a few points wide; the page was laid out once and not again when the window changed its width; card headers gave their buttons the room and squeezed title and text; titles were one line, cut off | pages choose their columns for the width they have (`view::content_width`): side by side when all fit, else one below the other; card headers, driver rows and the account's head wrap (controls below the texts) on a narrow page; the driver table becomes blocks; titles wrap between words; the display tiles shrink onto the stage; `App::resized` lays the page out again for a new width (maximize, resize). Test `tests/layout.rs`: every page at 1024x768, 640x480 and the window's opening size in ar/en/de - nothing outside the window or its parent, no one-line text cut off, no text narrower than its longest word, no untranslated key - and a resized window equals a new one |
| A changed setting showed no effect in the window itself | the Settings window kept the theme it was started with | the window follows `appearance.theme` (at start and on every change, `App::apply_stored_theme`); test `the_window_follows_the_theme_setting` |
| Accounts: the raw key `accountd.link.no_server`, "0 attempts left" after the first try without a server, a red "sign-in failed" although nobody tried | an app's cell sees no service catalog folder; `attempts_remaining` was 0 in the service's state; every reason was shown as a failed sign-in | the catalogs of settingsd, devd, accountd and the updater are built into the app (`i18n::SERVICE_CATALOGS`; tests: equal keys in ar/en/de, every key the sources name has a text, every area and panel has a name); only a refused password counts attempts (`link::SIGN_IN_ATTEMPTS`, the bar shows the number only then); "no account server yet" is an information bar |
| `app-settings`, `app-files` … ran 0.3–0.7 s at every boot | they are the one-shot registrations (`ulaunch install` of the signed package), not the apps | kept; service key `description` (ultar-init): `start/exit app-x … one-time step: registers the system app x with the launcher` |
| ultar-init tried `/compat`, `/data`, `/vendor`, `/efs` on the desktop ("optional nicht gemountet") | one mount table for every edition | `[[mounts]] editions` (init.toml): `/vendor`, `/efs` phone only, `/compat`, `/data` phone and server; the desktop's kernel mounts system and data itself |
| The right password often ended on the cover again (found by the new gate) | after `Unlock` the lock screen drew the sign-in once more; every frame of a lock surface locks (§8a), so that late frame locked the session again | `app/lock.rs`: hidden at once when it sends `Unlock` (the surface goes, no frame); e2e regression check |
| Lock screen: the accessibility menu shows four switches without a word (owner's VMware screenshot) | the menu added only switches; a switch carries just its accessible name, it draws no text | `lock/access.rs`: the name as text beside each switch |
| Sign-in: "no user on this device" under the user's own name | the sign-in sets that error before the user list arrives and never cleared it | `app/lock.rs` `refresh_user` clears it once a user is known |
| The lock screen's accessibility switches changed nothing (owner) | the settings service stored `accessibility.*`, nobody read it; no high-contrast palette, no text scale in the toolkit; no screen reader and no on-screen keyboard program exist | toolkit: palette `[theme.contrast]` (tokens.toml, ≥ 7:1) and a text factor (`Ui::set_high_contrast`, `Ui::set_text_scale`, `PaintEnv`); lock screen and shell follow `accessibility.high_contrast` / `large_text` (1.25) live (`Look::with_access`; the shell through `settings.changed`); the screen reader and on-screen keyboard switches are disabled with "not available on this system yet". Apps do not follow yet (no settings right on `app.shared`) |
| Ctrl+A, Ctrl+C, Ctrl+V did nothing (owner) | text fields had no selection and no clipboard commands (Ctrl+letter went to the app); a paste with an empty clipboard was a protocol error that ended the app | toolkit text field: selection (drawn), Ctrl+A/C/X/V/Z (also on the Arabic layout's keys), undo (32 steps, none for passwords), nothing copied or cut out of a password field; `UiWindow` offers copies and reads pastes (compositor clipboard `SetSelection`/`ReadSelection`); compositor: an empty clipboard answers `TransferCancelled`. The shell's and the lock screen's own fields (desktop `Host`) and the browser's window loop do not take part yet |
| A second, nameless bar button next to Settings / the browser | their windows announced `app.settings` / `ultar-web` | window app ids `org.ultar.settings`, `org.ultar.browser` |
| Files: "show as list" hangs the window (owner, 1024x768) | in list view the tree never showed the state's selection: the table was built without its marked rows and the app read the selection only from grid tiles, so after any selection every turn of the window loop found a difference and built the whole tree again (100 % CPU, the press of every click lost between its down and up); the table was not in a scroll container (1 000+ rows unreachable) and drew only the keyboard row as selected | `apps/ultar-files/src/app.rs`: the selection is read from tiles or rows, compared as sets, nothing happens on an idle turn; `view/items.rs`: the table sits in a `Scroll` (rows painted and given accessibility nodes only in the viewport) and shows the state's selection, the scroll offset survives a rebuild; toolkit `Table` draws every marked row. Tests `apps/ultar-files/tests/listview.rs` (REAL-INPUT: down, idle turn, up; 1 500 entries; empty folder) |
| Quick settings: the Wi-Fi symbol and tile, the tiles with an arrow (wired, VPN, power mode), gear, lock and power open nothing; sliders say "0%" with the knob at the end (owner) | a tile without its service (Wi-Fi, VPN, Bluetooth, Airplane in the image) and its arrow were disabled: clicks were swallowed; the bar's status button had one meaning only; Settings' manifest in the image declared no `[open]` scheme, so the launcher refused `settings://network` (wired tile, "Wi-Fi settings", the settings tiles) and Settings ignored the URI anyway; a refused lock was silent; sliders without a device showed the value 0 (in Arabic the knob of 0 sits at the right end) | shell: a tile that cannot switch opens its page (Wi-Fi, VPN, Bluetooth – the page says why, its switch is disabled, "… settings" still leads on) or its area of Settings; arrows always open their page; the network symbol on the bar opens the Wi-Fi page (toolkit: a status icon click reports `Selected(icon)`); a failed lock posts a notice; sliders without a value write "—" and draw no knob (`Slider::unknown`). Launcher: `[open] page_arg` (manifest) hands the page of `<scheme>://<page>` to the app as its own argument; the image's Settings manifest: `schemes = ["settings"]`, `page_arg = "--area"`. Tests `platform/ultar-desktop/tests/e2e_quick.rs` (REAL-INPUT: real compositor at 1024x768, absolute pointer like VMware's), `clicks.rs`, launcher `tests/opening.rs`; gate `tools/kern-test/ui-regress.sh` in `ci.sh`, VMware gate steps "list view" and "quick settings" |

### Not checked, and what to try

* VMware Workstation itself: firmware, processor features, timer calibration, start of the further
  processors, VMware's NVMe/AHCI/xHCI models and its USB pointer were never run with this kernel.
* Screen stays black or the machine restarts: read `serial.log`. Disk not found: `install-vmware.ps1 -Disk
  sata`. Pointer does not move: `install-vmware.ps1 -Ps2Mouse` (then click into the window; Ctrl+Alt frees
  the pointer).
* Network only as far as the kernel's DHCP line.

### Limits

* No tool runs VMware Workstation. The USB pointer VMware attaches (`0e0f:0003`) is parsed as a tablet; its
  reports were never seen in a test (QEMU's `usb-tablet` has another report descriptor). When the guest turns the
  VMware absolute mouse on (`[maus] absolute Maus (VMware-Schnittstelle) aktiv`), VMware may send the pointer
  there instead – both paths reach the compositor (`event0` / `eventN`).
* The screen keeps the firmware's size (no SVGA driver). In QEMU the session fills the firmware's screen at
  1024x768, 1280x800 and 1920x1080.
* The browser's engine: with no engine bundle the window opens and every page load fails at once
  (`engine::offline`); the full engine is WPE WebKit (Servo removed on 2026-12-21), its bundle is not in this image (OFFEN-PLAN 2.5c).
* Files: whether the user's areas are bound into the cell on the Ultar kernel in this image was not checked
  against current `main` (the launcher probes it as `file_binds`, `ultar-launcher/src/platform.rs`).
* Only the Arabic image was run through the gate; the English catalogue is the same program with other strings.
* The kernel's own installer no longer builds this disk; `make-vmware.sh` uses `ultar-install-headless`
  (`docs/integration/installer-boot.md`).

* PS/2 mouse and VMware absolute pointer are polled (no IRQ 12). Every packet is taken in; each change of
  the buttons between two polls is kept (`drivers/kernel/zeiger`, at most 32) and reported in order, so a
  press and release that both fall between two polls still give a click (before 2026-12-06 only the last
  state counted and such a click was lost: the gate's sporadic "… did not open" in the ps2 variant).
* A click is also kept when the shell builds a surface anew between press and release: the bar is built
  again for every minute of its clock (and on every change from the bus), and the press lived only in the
  old tree, so the release in the new one was no click. Run of 2026-12-07 (commit 797b04cfc, ps2 variant):
  "app-browser: no window", no `launcher.started app=browser` in the guest log; the browser click was due at
  about 14:58:00.2 by the 9.7 s rhythm of settings/files/store (14:57:31.2, :40.8, :50.5), the screenshot
  before it shows 17:57 and the one after 17:59 – the click fell on the turn of the minute (evidence: timing,
  not a trace). Since 2026-12-07 `HostSurface::replace` (ultar-shell-host) carries press, hover, drag and
  the last click to the node with the same `Target` (`Ui::carry_input`, ultar-ui); tests:
  `ultar-desktop/tests/e2e_rebuild_click.rs` (real compositor, press, new minute, release – fails without
  the change) and `ultar-ui/tests/pointer.rs`. Checked along the rest of the path without a finding for
  this run: kernel (`ps2maus`/`eingabe`), evdev decoder, compositor `State::button`. Kernel lines for the
  next run, each at the 1st, 2nd, 4th … time only: `[maus] Tastenwechsel nicht gemerkt`, `[maus] vmmouse
  meldete Fehler … neu eingeschaltet`, `[maus] vmmouse wies eine Abfrage ab`, `[eingabe] Schlange von Leser
  … voll`. After a vmmouse error the whole packets still queued are taken first and the queue is emptied
  before READ_ID (QEMU 8.2 `hw/i386/vmmouse.c` keeps the queue and appends the ID behind it; before, the
  ID check read an old packet and the absolute mouse stayed off).
* The gate exports the guest log with the machine's chain key (`ulog export --key-file`); without it the
  export showed `records: 0`.

## Verification

### Kernel gate `tools/kern-test/vmware-like.sh`

The programs and markers of the first boot of `ci.sh`, without any virtio device (a bound virtio driver fails
the run): `q35-ahci-usb` (AHCI start disk, e1000e, xHCI keyboard + tablet), `q35-nvme-ps2` (NVMe, e1000 as
the only network card – here geraetetest runs its bind cycle –, i8042 input only), `pc-nvme-svga`
(i440FX/PIIX, NVMe, e1000e, xHCI, VMware SVGA II: only the IDE controller and the display may be driverless
and the GOP picture must be there). `REPEAT=3`, `RUNS=…`, `VL_LOG=<prefix>`; verdict `VMWARE-LIKE: ALLES OK`.
`qtest.py` takes `MACHINE`, and `fenstertest` does not assume that no USB
input device is plugged in at the start (it then opens `event2` instead of expecting it to be absent).

### Input gate `tools/vm/vmware-input-e2e.sh`

**Gate, app content** (`vmware_input_gate.py`, the block "App content": `settings_pages`, `settings_maximized`,
`store_and_files`, `settings_change`; the screen is read with `tesseract` ara+eng through
`tools/vm/screen_text.py`): after the five windows, Settings is opened from the bar and driven with the keyboard
alone - Tab three times reaches the first sidebar entry, the arrows move through the entries, Enter opens one
(the app's test `the_keyboard_alone_opens_a_page_and_changes_its_first_setting` holds the same keys). Network,
Bluetooth, Displays, Sound, Power, Desktop, Windows, Appearance, Notifications, Privacy, Accounts, Region, Date
and time, Drivers and About are opened; each must be the page asked for (its title on the screen; a lost key is
answered with a new window, three tries), the first four and About must show a value of their service, and no
page may show a "not available" text (`app.settings.error.unavailable`, `.status.unavailable`,
`.panel.unavailable`, `.no_service`, `.display.no_outputs/no_settings`, `.account.unavailable`) or a catalog
key. The maximize button (pointer) makes the window fill the work area, the Displays page is complete in the
normal and in the maximized window, a second click puts the window back. The Store must list its catalogue,
Files the home folder (`README.txt` of the image). **A change takes effect and stays**: on Appearance the theme
(the page's first control: Tab past the sidebar, Space, arrow, Enter) is switched to light - the desktop
shell's bar turns light at once (settingsd stored the value and published `settings.changed`, the shell
follows); the machine is reset, and after the sign-in the bar is light again; then the theme is switched back
and the bar is dark, as the image was. Each page the app opens and each change also writes `ultar-settings: page
<area> <ok|key>` / `ultar-settings: set <key> <ok|key>` to its standard error (log `app-settings`, for
diagnosis; the run's log is not complete enough on disk to be a verdict). The negative case (an app without bus
declarations cannot reach any method; another app's identity cannot call outside its rule) is the broker test
`ultar-busd` `apps::a_real_broker_applies_the_policy_per_app_and_refuses_apps_without_bus_access`. The run
`usb-xga` does all of it on a 1024x768 firmware screen (the size VMware starts with). `GATE_ONLY=content`
(`tools/remote/appbus-test.sh content`) runs only these steps while working on them; it never gives a verdict.

**Gate** `tools/vm/vmware-input-e2e.sh` (in `vmware-like.sh`, so in `ci.sh`; `VMWARE_INPUT=0` skips it):
builds the disk with `make-vmware.sh` (test password, digits: the lock screen starts with the Arabic layout)
and drives it **only** through QEMU's emulated devices with QMP `input-send-event` – no `--input-ack`, no
developer remote control, no write into an input node: run `usb` (q35, xHCI keyboard + tablet, as the
`.vmx`) and run `ps2` (i440FX, i8042 keyboard + VMware absolute pointer through the backdoor, VMware SVGA II,
no USB) and run `usb-hd` (as `usb` with a 1920x1080 firmware screen). Steps, each judged on a QEMU screenshot: lock screen from the first frame (the bar must never be
seen before the unlock) → a key opens the sign-in, which is checked against board Lock: the whole frame
buffer covered (no black band), brand, avatar, name and password field drawn (Arabic and Latin glyphs), the
accessibility menu closed until clicked and then with the names of its switches → a wrong password stays locked → the password shows the
desktop at the first try and it stays → every system app of the image is registered (`exit app-<id> … code=0`
for all 15 of `tools/vm/system-apps.sh`; until 2026-12-10 only for the five opened below; that each of the 15
starts and shows its window is `tools/kern-test/apps-e2e.sh`) → the start button (found by the brand mark on the bar) opens the overview → Settings, Files,
Store, browser (bar) and the phone (app grid) each open a window → the clock in the bar turns → Ctrl+A,
Ctrl+C in Settings' search field and Ctrl+V in Files' search field (text arrives) → Super+L, the
accessibility menu: high contrast (black ground) and large text (more text pixels) take effect at once and
high contrast is still on after `system_reset`.
Run `usb` only (since 2026-12-10, OFFEN-PLAN 11.18; `other_apps`, after the list view of Files): the ten system apps
with no place in the bar or the grid step (`editor`, `pdf`, `doc`, `sheet`, `terminal`, `remote`, `camera`,
`images`, `media`, `disks`) each open by a person's way – the start button (the caret is in the start surface's
search field), Super+Space to the Latin layout, the app's launcher id typed, Enter opens the first hit (apps come
first, their id counts, `platform/ultar-desktop/src/model/search.rs`); its window must appear and the start surface
be gone, then it is closed. One pass is enough: the way is the same on every screen. The other runs skip it.
A window counts here from 5 % of the work area changed (not 15 %): an empty window of the dark theme has the
desktop's ground as its body (PDF reader without a document, remote without a device), only frame, tools and
text differ – 10–13 % at 1280x800 in CI run 48660376716, where the step failed on that. Nothing opened differs by
about 0, the start surface by about half. Before closing, Escape gives an open system question its safe answer
(the camera asks for its permission; keys go to the question and it blocks every later click).
Run `bt` (as `usb` with a 1024x768 firmware screen and `BT_USB=1`: the scripted USB Bluetooth controller
`tools/kern-test/bt-usb.py` behind `usb-redir` on the xHCI, as a controller passed through to the machine) goes
from the unlock and the start menu to Settings › Bluetooth: the search switch is found on the screen and clicked,
the page lists the controller's four devices by name (read off the screen) and the controller's log
(`PREFIX-bt.log`) has the service's LE scan, inquiry and remote name commands.
`VMWARE-INPUT-E2E: ALLES OK`. After a failed run (or `LOGS=1`) the log service's directory is read from the
data partition of the run's disk layer (`PREFIX-log/`; with `ULOG=` as text) – records of the last seconds
before QEMU is stopped may be missing (`--fsync batch`).

### Where it last ran

All runs are QEMU on the build computer. The run `usb-xga` of `vmware-input-e2e` is unsteady (2026-12-05: once
red with "high contrast did not survive a restart", twice green – OFFEN-PLAN 1.1b). The start of the VMware image
in VMware Workstation was not repeated after the kernel's installer was removed (OFFEN-PLAN 3.7d).

## Open

* OFFEN-PLAN 1.1b – `vmware-input-e2e`, run `usb-xga`, is unsteady.
* OFFEN-PLAN 3.7d – start of the VMware image in VMware Workstation after S4 not run.
* OFFEN-PLAN B3 – installation test in VMware on the Windows PC (owner).
* OFFEN-PLAN 4.7b – xHCI interrupt switched off in the code.
* OFFEN-PLAN 2.5c – the browser with its WPE engine in the image and on the device (2.5b, Servo, removed on 2026-12-21).
* see OFFEN-PLAN 1.2a.
