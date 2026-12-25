# ultar-foreign – apps from other systems (Linux, Windows, Android)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-24 (prefix template, files of the person through the system's picker, folders end to end; branch `offen/w3-fremd`, evidence in Verification) · 2026-12-23 (sources behind the barrier, barrier with the local network, MSI and old icons, heap below 2 GiB, JIT rule; branch `offen/prod-fremd`: Linux tests; QEMU/KVM `foreign-e2e.sh` with the Linux area `FOREIGN: ALLES OK`, `fremd-kern.sh`, `schutztest`) · 2026-12-21 (JIT rule test: branch `offen/fn3-kern`, built) · 2026-12-21 (FN-11, branch `offen/fn11-apps`, Linux) / 2026-12-21 (Android component built and delivered: Actions run 50640540844 of 2026-12-20, checked in its log, branch `offen/fn2-store`) · 2026-12-10 · checked against `main` 66d11fd0 (branch `app-pruefung/helfer`; `uapp` against `main` 1b79a82d) · Evidence: Linux (2026-12-10: `ultar-foreign` 81 tests, `ultar-apps` 5, Files `tests/foreign.rs` 8, Settings `tests/foreign.rs` 7 green; root end to end not run then); QEMU (2026-12-10: `tools/kern-test/fremd-kern.sh` `FREMD-KERN: ALLES OK`, 37 of 37; `tools/kern-test/foreign-e2e.sh`: service, cells, Wine, check `android-art`, 2026-12-02; `foreign-app-kern.sh` in `ci.sh`, in CI red up to 6c58334 before the run: the area build stopped at „run as root“); device: none · 2026-12-15 (G2, `main` 3fe4984c7, KVM): area with Wine built (`make-linux-runtime.sh COMPONENTS=windows`), `linux-e2e.sh` FOREIGN-LINUX-E2E: ALLES OK, `windows-e2e.sh` FOREIGN-WINDOWS-E2E: ALLES OK (Notepad++ `.exe`, 7-Zip `.msi`), `fremd-kern.sh` FREMD-KERN: ALLES OK, `foreign-e2e.sh` (Linux area, `.deb`) FOREIGN: ALLES OK; Wine on the kernel stops as on 2026-11-28 (`int $0x80`, `kern-wine.md`); Android not built there (gitlab.com answers 403)

## Purpose

Plan and stages: `docs/FREMD-APPS.md`. This document describes what is built: Linux programs from a
`.deb` of the person, Windows programs from a `.exe`/`.msi` (Wine) and Android apps from an `.apk` (ART),
installed into a Linux area and run as apps of their own, each in its own cell.
Security comes before every function: nothing is installed without an administrator, nothing of a foreign
package runs outside a cell, and there is no unsafe mode.

## Structure

### Parts

| Part | Where | What it does |
|---|---|---|
| Linux area | `/data/ultar/foreign/linux`, built by `tools/foreign/make-linux-runtime.sh` | Ubuntu 26.04 "resolute" minbase (24.04 "noble" only when resolute cannot be reached): apt/dpkg, GTK 3 and 4, the Qt 6 Wayland plugin, Mesa (llvmpipe), Noto fonts with Arabic, CA certificates, locales ar_SY/en_US/de_DE and Ubuntu's language packs for Arabic and German (GTK takes the direction of its windows from the Arabic one), a replacement `xdg-utils` (fails with a message: no bus in the cells). Never systemd, udev, an SSH server, snapd, polkit (apt pins at priority -1); no set-id program (removed at build time and by a `DPkg::Post-Invoke` hook after every dpkg run); no device node. Output: the tree, an ext4 image with its SHA-256, the unsigned component in `OUT/component` for the Store (`tools/foreign/write-component.sh`; not from a test area), and with `ULTAR_PKG_KEY` a locally signed ultar-pkg component `foreign.linux-runtime-<version>-<arch>.uap` + `.tar.gz`. |
| Service | `system/core/ultar-foreign` (system core like the launcher, not `system/services`: it builds cells and needs the HAL crate `ultar-sys`, which `tools/check-layers.toml` allows the system core only), user 844, `rootfs/etc/ultar/services/foreign.toml` | Offers `foreign.*` on the bus (contract `system/core/ultar-bus/src/messages/foreign.rs`, texts `locales/foreign/{ar,en,de}.ftl`). Inspects files, installs `.deb` files after the administrator confirmed, registers each visible program with the launcher, changes and removes them. |
| Launcher profile `app.foreign` | `system/core/ultar-launcher` (`foreign.rs`, `profile.rs`, `plan.rs`) | Kind `compat-deb`: the app's cell has the Linux area read-only (nosuid, nodev) as its root, its own user, home and `/tmp`, the Wayland bridge read-only at `/.ultar`, no bus socket. |
| Android apps (stage P5) | component of the Linux area, built by `tools/foreign/make-android-runtime.sh` | Android Translation Layer (ATL) with ART (`art_standalone`), `bionic_translation`, wolfSSL (JNI) and OpenSL ES from pinned sources as `ultar-android-runtime_<version>_amd64.deb`, installed into the area; `/opt/ultar-android/bin/ultar-apk-run` starts an app. See "Android apps" below. |
| Bridge | `ultar-wayland` (stage P1, `/usr/lib/ultar/foreign`) | Started in the cell as `/.ultar/ultar-wayland -- <Exec>`; the only socket in `XDG_RUNTIME_DIR=/tmp/.run` is its `wayland-0`. Without the bridge the program starts without a display. |

### Flow of an installation

1. **Inspect** (`foreign.inspect`, Files): the file is opened below the person's areas or mounted drives only
   (`/data/ultar/areas`, `/run/ultar/media`), one path component at a time without following any link, only
   a plain file (a planted pipe or link is refused). Its head says what it is (`deb`, `exe`, `msi`, `apk`);
   only `deb` is installable in P2. The fields of a `.deb` are read by the area's own `dpkg-deb` in the
   **inspection cell** from a copy in the service's inbox; the copy is what is installed afterwards, whatever
   happens to the original.
2. **Confirm**: the system dialog asks for an administrator's password (`sysdialog.authenticate`), naming the
   file's own (unverified) name, that it comes from another system and was not checked by KM Code Craft,
   and what the app will get (network, folders). Cancelled or no answer: nothing is installed.
3. **Install**: `apt-get -o APT::Sandbox::User=root install` of the copy in the **installation cell**
   (no network; the cell is apt's sandbox, see
   below). A failed step leaves nothing: the package is purged again, registered apps are removed, the copy
   is deleted.
4. **Register**: the package's visible desktop entries (`Type=Application`, not hidden, not terminal-only)
   whose program resolves inside the area become apps `foreign.<source>-<package>` via
   `launcher.install_foreign`; icons are copied out of the area (hicolor, pixmaps, at most 1 MiB, no link
   leaves the area). Progress of every job: `foreign.progress`; list changes: `foreign.changed`.

**Later changes** (`foreign.set_choices`, Settings): granting more (network, the local network, a folder)
is confirmed by an administrator like an installation (`Outcome::Asking(job)`, text
`foreign.confirm.change`); taking back is immediate. **Removal** (`foreign.remove`): the launcher removes
the app (and its data unless kept), the icon goes, the package is purged when no other app uses it.

### The two cells of the service

Both: new mount, pid and network namespaces; the area as root (`pivot_root`, the old root detached);
`tmpfs` on `/run` and `/tmp`; own `/proc` with `sys`, `sysrq-trigger`, `irq`, `bus`, `fs` bound read-only;
in `/dev` only `null zero full random urandom`, each bound on its own (nodes the kernel lacks are left
out; never the kernel's device tree – a kernel that cannot bind a node builds no cell); the inbox
read-only at `/run/inbox`; no new privileges; stage 2 is pid 1 and ends with the parent. **Rights:** on
Linux the capability bounding set is cut before the identity switch; on the Ultar kernel it is not
(`PR_CAPBSET_DROP` takes the matching Ultar rights at once – `CAP_SETUID` would take `set_id` before the
switch): there every Ultar right is dropped after the switch, but `cell_chown` in the installation cell,
and the rest is checked. A cell that cannot be built does not start; its exit
code `140 + n` names the failed step (`cellrun::SetupStep`).

| Cell | Area | Identity | Capabilities (Linux) | Runs |
|---|---|---|---|---|
| inspection | read-only | nobody | none | `dpkg-deb --field` |
| loading (`sources.rs`) | as the installation cell, but **behind the barrier "internet only"** instead of without a network | the same | the same | `apt-get update`, `apt-get --download-only …`: nothing is unpacked, no script of a package runs |
| installation | writable, nosuid, nodev, **no network** | root of the cell; Ultar: right `cell_chown` only | bounding set CHOWN, DAC_OVERRIDE, FOWNER, FSETID (no set-id: apt does not switch to `_apt`) | `apt-get install/remove`, `dpkg --purge` |

### Who may do what (bus policy, `rootfs/etc/ultar/bus-policy.toml`)

| Identity | May |
|---|---|
| `system.camerad` | register `camera`, subscribe `foreign.changed`, call `launcher.list`, `foreign.cameras` – nothing else |
| `system.foreign` | register `foreign`, publish `foreign.progress`/`foreign.changed`, call `launcher.install_foreign`, `launcher.uninstall`, `sysdialog.authenticate`, `camera.prepare`; holds the right `launcher.foreign` (pseudo method: the launcher takes unsigned `app.foreign` manifests and uninstalls foreign apps from this identity only) – never `launcher.install`, `launcher.admin`, `launcher.grant` |
| `app.files` | `foreign.inspect`, `foreign.install`; subscribe `foreign.progress` |
| `app.settings` | `foreign.list`, `set_choices`, `remove`, `runtime_state`, `runtime_update`; subscribe `foreign.changed`, `foreign.progress` |
| `app.store` | `foreign.runtime_state`, `foreign.runtime_update`; subscribe `foreign.progress` – the runtime components come from the Store (below); nothing else of the service |
| everyone else | nothing (checked by `ultar-busd` `the_foreign_service_and_its_callers_get_exactly_their_part`) |

Rights of the service (`foreign.toml`, user 844): `mount` (the cells' views), `set_id` (nobody, root of
the cell) and `cell_chown` (handed to the installation cell alone: the kernel lets it give owners only on
the cell's own writable mounts, `docs/integration/zell-chown.md`), group `userfiles` (836) to read the
chosen file. The launcher checks independently: a foreign manifest gets
an id `foreign.*`, the fixed signer `sha256("ultar.launcher.install_foreign.v1")`, never replaces an app of
another profile, and store keys may not be named "foreign".

### The app's cell (launcher, profile `app.foreign`)

Strictly required (no `accept_missing`): own user ids, the cell, memory groups, the network namespace and
single device binds (`device-binds`: the probe bit that gives every cell its single-bind `/dev`, stage
P0). Without the network permission the cell has its own empty network namespace; **with** it the cell
gets its own namespace behind the kernel's barrier "internet only" (`Feature::NetGuard`,
`ultar_sys::ultar_net_guard`, `docs/integration/zell-netz.md`) – a kernel without the barrier (Linux)
refuses the start, there is no unsafe mode. An app the person also allowed the local network gets the
barrier's wider form (`cell::NetGuard::Lan`, `ultar_net_guard_lan`): printers and a NAS are reachable, the
device's own addresses, broadcast and multicast stay closed.

**Title bars.** Every `app.foreign` app gets the compositor right `ui.client-header` (declared by
`foreign::parse`, granted with the profile): programs that draw their own title bar (GTK 3 and 4 never
negotiate `xdg-decoration`) appear with one bar instead of two; a program that asks for server-side
decoration through `xdg-decoration` gets the compositor's (ultar-wayland passes the mode on; a decoration
object without a mode gets its first `configure` at the initial commit). This is safe because the system
dialogs carry the compositor's own mark, drawn outside any app surface – an app's title bar cannot
imitate it. Limits: memory
1024/4096 MiB, 256/1024 processes, `/tmp` 256 MiB, no kernel rights. Environment: `PATH`,
`XDG_RUNTIME_DIR=/tmp/.run`, `WAYLAND_DISPLAY=wayland-0`, `GDK_BACKEND`/`QT_QPA_PLATFORM`/
`SDL_VIDEODRIVER=wayland`, `MOZ_ENABLE_WAYLAND=1`, `LIBGL_ALWAYS_SOFTWARE=1`, `NO_AT_BRIDGE=1`, `LANG`/`LC_ALL`
from the person's language (`ar_SY`, `en_US`, `de_DE`), `USER`/`LOGNAME`.

**The app has a name** (since 2026-12-24). The Linux area knows no app, so `getpwuid` failed in its cells: `ssh` ends with
"No user exists for uid", and the X server of a cell, which lets its own user in by name, let nobody in. The cell lays
the area's `/etc/passwd` and `/etc/group` with one line for the app after them over the area's own (`cell/view.rs`,
`area_user_db`; name `app`, home `/data`); the Android area names every id itself and stays as it is. Wine names the
person's folders after the user: it gets `USER=wine`, the name it took while there was none, so `C:\users\wine` stays.

### In the system image

`tools/vm/make-vmware.sh` (and with it `tools/release/build-release.sh`) builds `ultar-foreign` and
`ultar-wayland`, puts the service into `SERVICES_UP` (`rootfs/etc/ultar/services/foreign.toml`: user
844, rights `mount`/`set_id`/`cell_chown`, group 836 to read the person's files) and the bridge at
`/usr/lib/ultar/foreign/ultar-wayland` (`[paths] foreign_bridge` of the launcher). The bridge finds the
system compositor at `/run/ultar/ui/compositor.sock` by default. The image carries **no** Linux area: the
person installs the component (below); until then Settings says "Not installed" and offers „Installieren“.

### The Linux area as a component („Der Linux-Bereich als Komponente“)

The area is about 0.7–1.2 GB (with Wine). That is more than the launcher takes as a package (256 MiB)
and ultar-pkg reads packages whole into memory – so a component is **two files side by side**:

| File | What | Limits |
|---|---|---|
| `foreign.linux-runtime-<version>[-windows]-<arch>.uap` | small, signed (ultar-pkg, kind `data`); manifest `[component]`: `archive`, `size`, `sha256`, `unpacked`, `components` | 4 MiB, read whole |
| `foreign.linux-runtime-<version>[-windows]-<arch>.tar.gz` | the tree (numeric owners; the insides of `proc`/`sys`/`dev`/`run`/`tmp` left out) | any size, streamed |

`tools/foreign/make-linux-runtime.sh` writes them unsigned to `OUT/component` for the release server to sign
(kind "components" in the portal, docs/integration/portal-publish.md) and signs them locally with
`ULTAR_PKG_KEY` (with `COMPONENTS=windows`:
„Windows-Programme“, the same id with Wine), and `tools/foreign/make-android-runtime.sh` makes
„Android-Apps“ the same way: the area with the Android runtime as
`foreign.linux-runtime-<area version>-android-<arch>.uap/.tar.gz`, whose signed manifest also says
`android = "<runtime version>"` (run on the GitHub runner on 2026-12-20, `deliver.yml` run 50640540844: component
`foreign.linux-runtime-26.04.20261220-android-amd64`, 930 MB archive, published as `foreign.android-apps` in
`store-20261220-152447`; the script's ART self-test said **FAILED** in that run and the component was packed anyway –
OFFEN-PLAN 2.18). The person gets a component from the Ultar Store (below) or
on a USB drive; the Store, or Settings → Apps from other systems → „Installieren“ (or
„Aktualisieren“), calls `foreign.runtime_update`, and the service
(`system/core/ultar-foreign/src/component.rs`, the choice in `component/choose.rs`):

1. looks below its sources (the person's areas first, then mounted drives; level by level, three levels,
   at most 8192 entries per source, no links followed – a full Linux disk no longer hides `Downloads`) for
   `foreign.linux-runtime-*.uap`, copies each into its inbox (opened without following links) and checks
   its signature against the device's **built-in keys** (`/etc/ultar/trusted-keys`); a component of an
   unknown publisher, another architecture or with an odd archive name is not taken, the newest valid
   one is;
   with `RuntimeUpdate::package` (the file name of one small file – the Store names the one it
   downloaded; a plain `foreign.linux-runtime-….uap`, anything else is `Invalid`) only that file is
   looked at, and naming it does not make it trusted;
2. refuses to replace an area that holds the person's programs (`Failure::Refused`; they would be
   gone) and does nothing for the same or an older version – except that a **named** component of the
   same version that brings a part the area lacks (Wine, the Android runtime) is installed, and a
   named component that lacks a part the area has is refused (`Failure::Refused`: that part would be
   gone); checks the free space (archive + tree);
3. asks an administrator in the system dialog (`foreign.confirm.runtime[.windows]`: version, signer);
4. copies the archive into the inbox while counting its SHA-256 – only a copy with the signed size and
   digest goes on (`Failure::Damaged` otherwise), and what is unpacked is that copy;
5. unpacks it in the **unpacking cell** (`cellrun::Mode::Unpack`): the new area `linux.new` is the only
   writable mount and the root of the cell, the archive read-only at `/run/inbox`, no `/proc`, no
   devices, no network, root of the cell with `cell_chown` alone (Linux: the four file capabilities); no
   program of the area runs – the service's own code unpacks (owners kept, device nodes, fifos and the
   insides of mounted places left out, set-id bits taken away, nothing outside the cell's root);
6. checks the new area (`usr/bin`, the package database, `etc/ultar-runtime` with the signed version,
   components and Android runtime version) and swaps: the old one becomes `linux.old`, the new one `linux`. Cells of running apps
   keep the old one; at the service's next start `linux.old` (and a left-over `linux.new`) is emptied in
   a cell (`Mode::Clear`) and removed.

`componenttest` (above) covers it without the bus: unknown key (with a higher version) not taken, the
tree in place with its owners, set-id gone, no device node, a damaged archive changes nothing, a newer
one replaces it and the old one is tidied.

`foreign.runtime_state` also says which parts the area has (`windows`, `android`).

#### The components in the Ultar Store

Programs from other systems are an add-on: the base system has the service and its surfaces, the
Linux area comes from the Store (`apps/ultar-store/src/component.rs`, `component/`).

**Catalogue.** A component is a `[[component]]` table of the signed catalogue (parser:
`system/core/ultar-catalog/src/component.rs`; older Stores ignore the table): the fields of an app entry
(`id`, `category`, `source` = `linux`/`windows`/`android`, names, `version`, `package` + `sha256` +
`size_download` for the small file) plus `arch` (`x86_64`/`aarch64`), `archive`, `size_archive`,
`sha256_archive` and `provides` (the parts of the area it has besides its own kind). Both file names
must be plain and begin with `foreign.linux-runtime-`; an incomplete or odd table makes the whole
catalogue damaged. The release's entries are `tools/release/catalog/foreign.linux-runtime.toml`,
`foreign.windows-runtime.toml`, `foreign.android-runtime.toml` (ids `foreign.linux-programs`,
`foreign.windows-programs`, `foreign.android-apps`; a test fills in the placeholders and parses them).
**How a component reaches the Store** (docs/integration/portal-publish.md, kind "components"): every area
build writes the unsigned component to `OUT/component` (`tools/foreign/write-component.sh`: manifest, payload,
archive, and this table filled in except the small file's size and digest; never from a test area built with
`TEST_EXTRA`/`TEST_PACKAGE`); `tools/release/pack-upload.sh components OUT/component` checks it and packs one
ZIP; it is uploaded in the portal and approved; the release server signs the `.uap` with the **store** key
(the top-level key of `/etc/ultar/trusted-keys` that both the Store and this service check against), puts
the table into the catalogue (replacing one of the same id and arch), signs the catalogue and switches the
store set (`tools/release/vps/publish-component.sh`). Publishing apps carries the components over. Checked in
a container with a fake area and a stand-in signer (`tools/release/component-e2e.sh`,
`tools/release/vps/test-portal-publish.sh`). Published over the portal on 2026-12-03; since the switch to the
GitHub delivery (`deliver.yml`, store set of 2026-12-12) the store server offers **no** component again – the first
apps delivery had no earlier release to carry them over from (OFFEN-PLAN 2.21a). Until a `components` delivery
runs the Store shows none. The Android branch of `deliver.yml` now builds the Linux area with Wine first and passes
it to `make-android-runtime.sh` (before 2026-12-15 it passed no area and could not build).

**Shown only when offered.** The Store lists a component with the apps (Discover, search, its
category, the app page) only when the loaded catalogue has the table **and** `arch` is this device's.
The catalogue built into the image has none.

**State.** From `foreign.runtime_state`: „Linux programs“ is installed when the area is, „Windows
programs“/„Android apps“ when the area has that part; the installed version is the area's. An update is
offered by the entry whose component keeps every part the area has (installing replaces the whole
area); an entry that would take a part away shows why instead of a button. Without the service nothing
is offered for installation. Components are never part of „update all“ or the automatic app updates
(a large download an administrator confirms), are not started and not removed from the Store.

**Installing** (`component/install.rs`, `fetch.rs`; worker thread):

1. nothing is fetched when the service does not answer;
2. the small file is streamed into the person's Downloads area (`$ULTAR_AREAS/downloads`, manifest
   permission `downloads:rw`) as `<name>.part` and becomes `<name>` only with the size and SHA-256 the
   signed catalogue pins;
3. its signature is checked against the device's trusted keys (`ultar-pkg`) and its signed manifest
   must pin the same archive (name, size, SHA-256) as the catalogue – otherwise both files are deleted
   and the archive is never fetched;
4. the archive is streamed the same way (at most the signed size, 8 GiB at most). A download that
   broke off keeps its `.part` and continues there (`Range` request; a server that cannot continue is
   read again from the start); a part or file that does not hash to the signed digest is deleted.
   Cancel stops the download and keeps the part;
5. `foreign.runtime_update { package }` – from here the job is the service's (steps above): it checks
   the signature again against the built-in keys, **asks the administrator in the system dialog** (the
   Store cannot answer or skip that) and unpacks. The Store shows the phase (download, hand-over,
   waiting for the administrator, unpacking) and the percent, and offers no Cancel after the hand-over;
6. the end is shown as it is – installed only after `runtime_state` says so; declined, busy, no
   confirmation (the files stay in Downloads for the next try), area kept (it holds programs or a part
   the component lacks), damaged, no space, not accepted, failed, connection lost (files removed).
   After a success the files are removed too: the service unpacked its own checked copy.

A catalogue on a stick or in a folder works the same way: the files are copied from next to the
catalogue instead of downloaded.

**Tested** (`cargo test -p ultar-store`, with `--features bus,online` too): entries only when offered
and for this processor; installed/update/blocked states; the clicks and phases on the page; the fetch
with real files and a really signed small file (good, wrong size both ways, changed byte, other digest
than pinned, unknown signer, small file and catalogue disagreeing, resume, restart, foreign part,
cancel, files already there); every end of the service; the Store's calls over a real bus under the
shipped policy against a service double (`tests/component_bus.rs`). **Not tested:** the real
`ultar-foreign` taking a Store download on a device (bus + Downloads area of a cell + system dialog),
a real store server (HTTPS, `Range`), and no component has been published.

**On a device** (OFFEN-PLAN 2.21 a): `sh tools/foreign/geraet-bausteine.sh [component]` as root asks the installed Store
itself, as the user it runs as (`ultar-store --component-check`): which components the catalogues offer, their size and
state – last line `GERAET-BAUSTEINE: ANGEBOT OK`. With the id of a component it fetches and hands it over as the page
does, waits for the end, checks the area the service left and removes nothing – last line `GERAET-BAUSTEINE: ALLES OK`.
The administrator's password in the system dialog is the one thing a hand has to do: no program may answer it.

## Behaviour and limits

### The surfaces (stage P3)

Every surface says plainly that a file from another system is **not checked**, and every permission
starts **off**, whatever the file suggests.

* **Files** (`apps/ultar-files/src/foreign.rs`, `view/foreign.rs`): opening, double-clicking or
  "Install" in the context menu of one `.deb`/`.exe`/`.msi`/`.apk` (also on the desktop icon) asks
  `foreign.inspect` and shows a sheet: warning bar "Not checked", kind, name, version, size and the
  publisher "as the file says, not checked"; what the app may use – internet (with a LAN switch only
  when internet is on), each folder on its own (documents, downloads, pictures, music, videos, desktop,
  home) – all off. "Install" sends `foreign.install` (`InstallFrom::File`, host path below
  `/data/ultar/areas` or `/run/ultar/media`); the service still asks for an administrator in the system
  dialog. The sheet follows `foreign.progress` (step, percent), ends with "Open"; closing it while
  running lets the job finish and says its end in a notice. Kinds the service cannot install yet
  (`NotYet`), a missing Linux area, a refused package and a missing service answer with their own text.
* **Settings › Apps from other systems** (area `foreign`, group apps; `update/foreign.rs`,
  `view/foreign.rs`): the Linux area (installed, version, size, "Update" → `foreign.runtime_update`),
  the list of apps with their source; the page of one app: warning "not checked", internet / LAN /
  each folder as switches (more asks the administrator – the page waits for the job, less applies at
  once), "Keep data" and "Remove" (confirmation dialog, `foreign.remove` with `keep_data`). Errors of
  the service are shown on the page.
* **Desktop grid** (`platform/ultar-desktop/src/view/apps.rs`): a foreign app's name says its system
  (`Mousepad · Linux`); "Details" and "Uninstall" open the Settings page (removal only through the
  service, never the launcher directly). **Mobile**: the grid carries the same source mark; the system
  dialog loads the `foreign` confirmation texts.
* **Store**: the publisher line of programs from other systems names the system
  (`KM Code Craft · Linux · verified`); the app page already showed "Source".
* **Bus policy**: unchanged from P2 – `app.files` calls `foreign.inspect`/`foreign.install` and
  subscribes `foreign.progress`; `app.settings` calls `foreign.list`/`set_choices`/`remove`/
  `runtime_state`/`runtime_update` and subscribes `foreign.changed`/`foreign.progress`. Nothing else.
* Texts: ar (first), en, de for every new key; digits 0–9; start/end layout; light and dark.

Tests: `apps/ultar-files/tests/foreign.rs` (7: nothing granted until clicked, LAN only with internet,
running job closed, `NotYet`, no service, context menu, desktop icon, pictures),
`apps/ultar-settings/tests/foreign.rs` (5: no service/area, more asks and less applies, removal keeps
data, area update, pictures), unit tests in Files, desktop, mobile and Store. Pictures:
`ULTAR_FILES_SHOTS=<dir>` / `ULTAR_SETTINGS_SHOTS=<dir>` (`files-foreign-{ready,choices,running,done,not-yet}-*`,
`settings-foreign-{,app-,remove-,empty-}{ar,en}-{dark,light}`).

### Windows programs (stage P4)

A `.exe` or `.msi` of the person becomes an app of its own that **installs itself in its own cell** on its
first start. Nothing of the file runs anywhere else, and the cell is the same `app.foreign` cell as a Linux
program's (the area read-only, own user and data, no network unless granted, no bus).

| Part | Where | What it does |
|---|---|---|
| Component „Windows programs“ | `make-linux-runtime.sh` with `COMPONENTS=windows` (amd64 only) | Ubuntu's own `wine`/`wine64` 10 and `fonts-wine` (checked by apt's signatures; no WineHQ repository – one key fewer to trust). Wine 10 of Ubuntu 26.04 runs 32-bit programs in WoW64 mode (`i386-windows` libraries, no 32-bit Linux libraries) and has the Wayland driver (`winewayland`). Plus the wrapper `/usr/lib/ultar/wine/ultar-wine-app`. `/etc/ultar-runtime` says `components=windows`. |
| Readers | `src/pe.rs`, `src/msi.rs`, `src/winread.rs` | What the file says about itself, read and never run: product, version, company (PE version resource; MSI `Property` table through the compound file and its string pool), the installer kind (NSIS mark after the image, Inno Setup in the version resource), a library is refused, the largest PNG icon. Every offset and count is checked, streams and resources are capped (32/16 MiB), chains follow at most as many steps as the file has sectors; fixed-seed fuzz tests (4000 damaged files each). |
| Service | `src/windows.rs` | `inspect`: the file's own name, version, publisher (`verified: false`); `installable` only with the component. `install`: the administrator confirms (`foreign.source.exe`/`.msi` in the question), the file is kept as the app's **own installer** `<root>/setup/<app id>/<safe name>` (`0755`/`0644`), the PNG icon in `icons/`, the app is registered as kind `compat-exe` whose program is the wrapper with `<kind> <file> <name>`. `remove`: the launcher removes the app and its data (the Wine prefix), the service its installer and icon; nothing is purged from the Linux area. |
| Launcher | `foreign.rs` `setup_dir`, `[paths] foreign_setup` | The directory named exactly like the foreign app (never a link) is bound **read-only** at `/.setup` in that app's cell; no manifest may start anything below `/.setup` or `/.ultar` directly. `compat-exe` gets the same cell as `compat-deb`. |
| Wrapper | `tools/foreign/wine/ultar-wine-app` (in the area) | In the cell, as the app: the Wine prefix in `$HOME/.wine` (Wayland as display; no download of Wine's .NET/HTML engines), **only drive `C:`** (Wine's `Z:` for `/` and every other drive link removed at every start), the installer (`msiexec /i … /qb`, NSIS `/S`, Inno Setup `/SILENT`; another installer with its own window; a program without installer is copied to `C:\Program Files`), the program it brought (first start-menu shortcut that is not an uninstaller or document, one matching the product first), remembered in `$HOME/.ultar-wine/program`, then started (`wine start /wait /unix <shortcut>`; the cell ends with it). |

Why the installer runs on the first start and not in the service: the service cannot enter an app's data
(`data_root` is the launcher's, `0700`) and must not – the only place where a Windows program may write is
its own cell. The person sees the installer's progress window through the bridge (MSI, Inno Setup) or the
program after a silent install (NSIS).

Wine as Ubuntu ships it, learned in the cells: its server is not in `PATH`
(`/usr/lib/x86_64-linux-gnu/wine/wineserver`, the wrapper finds it), it **breaks with `TMPDIR` set**
(`free(): invalid pointer` at its start – the cells set `TMPDIR=/tmp`, the wrapper unsets it), it finds
its libraries through `/proc/self/exe` (the cells bring their own `/proc`), NSIS installers give up
(code 2) when started through Wine's `\\?\unix\` path – they read themselves through their own path –
so the wrapper runs every installer from a drive of its own, `S:` = the read-only `/.setup`, removed again
after the installation; and a new prefix is about
**1.2 GB** (Wine copies its Windows libraries, 64 and 32 bit, into every prefix) – hence the template below.

**The prefix template** (`tools/foreign/wine/make-prefix.sh`, OFFEN-PLAN 2.19). While the area is built, Wine makes
one prefix as a user without a name (never root) at `/usr/lib/ultar/wine/prefix`; every file below `C:\windows`
that is the same as one of Wine's own libraries becomes a link to it. `ultar-wine-app` copies the template into the
app's data at the first start: about 370 MB instead of 1.2 GB, in seconds. What this does not loosen:
the area is read-only in the cell, so no app changes what another one sees; the copy is the app's own, with a
Windows machine id of its own (the template's would let programs of different cells recognise each other).
Microsoft's runtime libraries and the DirectX extras in `system32`/`syswow64` stay real files, because installers
overwrite them in place. A template whose Wine is not the area's (its `.update-timestamp` against `wine.inf`), or
none, means `wineboot -i` as before; there the result counts, not the exit code (until 2026-12-24 the Ultar kernel gave 1
with a whole prefix, `docs/integration/kern-wine.md`). A prefix that was broken off is made again, one that already holds a program is never deleted.

Security notes: Wine's `\\?\unix\` path reaches what the cell sees (the read-only area, its own data, its
`/tmp`), never the host – the cell is the boundary, the missing `Z:` is tidiness. The installer copy is
read-only in the cell (`/.setup`), and the data mount is `noexec` (Wine maps Windows programs by reading
them). No network without the person's permission (same rules as Linux programs).

### Files of the person (OFFEN-PLAN 9.6d)

A Linux program asks for a file as a native app does, without a granted folder: its "Open" and "Save as" show the
Files window with the system's frame, and it gets the one file the person chose.

```
 program ─ GTK, Qt, Firefox … ─ org.freedesktop.portal.FileChooser ─▶ bridge (ultar-wayland, `src/files`)
             on a session bus of this cell alone                        │ files channel (standard input,
                                                                        ▼  `ultar_bus::cellfiles`)
                              launcher (`cellfiles.rs`) ─ the hand-over of `launcher.pick`, `save_begin`, `save_end`
```

* **Launcher.** The window of a Linux or Windows program gets one connected socket as its standard input. An Android
  app's standard input carries the lines of its runtime (`@ultar …`); its socket comes ahead of them, as a descriptor with the
  first byte (`ULTAR_FILES_FD=arrives`, `ultar_bus::cellfiles::{send_ahead, arrived}`), and the runtime, whose file dialog is
  GTK's, asks the same portal. Who asks is the app that socket was made for, never something the app says. The answer is what `launcher.pick` gives a
  native app: one open file, no path, no folder, only while the app's window runs, refused outside the areas and for
  links, read-only on a drive. Saving proves the file by its descriptor as everywhere (`docs/integration/file-picker.md`).
  The cell still has no way to the system's bus; anything malformed on the channel ends it.
* **Bridge.** A bus at `$XDG_RUNTIME_DIR/bus` in the app's own runtime directory, with the program's own names and the
  portal's `OpenFile` and `SaveFile`; every other portal answers that it does not exist. `GTK_USE_PORTAL`,
  `GDK_DEBUG=portals` and `QT_QPA_PLATFORMTHEME=xdgdesktopportal` make the toolkits use it.
* **A path for the program.** The chosen file is copied to `~/.ultar-files/<n>/<name>` in the app's data. When the
  program has saved there and the copy has been quiet for 0.8 s (or the program ends), the content goes back whole
  through `save_begin`/`save_end`. A file that may only be read is read-only for the program too, so that it asks for
  another place. Content that could not be saved is kept in `~/Ultar-unsaved`. The copies go when the program ends.
* **Any size, without waiting** (since 2026-12-24). Copying and bringing back run on a thread of their own
  (`src/files/worker.rs`): the program's windows go on, and a copy still being made is broken off when the program ends.
  A file is never held in memory: the kernel copies it (`copy_file_range`), or it goes in pieces of 1 MiB. There is no upper size;
  a copy that would leave less than 256 MiB free on the disk is not begun, and the program hears that nothing was chosen.
* **Several files at once** (since 2026-12-24). A program that asks for more than one gets all the person marked, at most 64
  (`Purpose::Several`, `docs/integration/file-picker.md`): the portal's option `multiple`, a Windows dialog with
  `OFN_ALLOWMULTISELECT` or `FOS_ALLOWMULTISELECT`. Each is a copy of its own and is brought back on its own.
* **An answer waits for its program** (since 2026-12-24). Qt asks for the signals of a request only once it has heard of the
  request. An answer that was there at once (nobody could be asked) got lost, and the program waited for its dialog for
  ever; the bridge keeps it until the program listens, at most two seconds.
* **Not covered.** Folders. A program's list of recent files names the copy, which is gone at the next start. The channel of an
  Android app is tested with the bridge and a stand-in for the runtime; with the real runtime it has not run (3.1).

#### The file dialog of Windows programs (since 2026-12-24)

Wine knows no portal and draws its own dialog, which sees the app's `C:` alone. The Linux area therefore carries its own
`comdlg32.dll`, 64 and 32 bit (`tools/foreign/wine/pick/comdlg32.c`, about 650 lines of C, built by
`tools/foreign/wine/make-pick.sh` in the area with Ubuntu's mingw, which is removed again):

* `GetOpenFileName` and `GetSaveFileName` (both character sets) and the objects `FileOpenDialog` and `FileSaveDialog` ask
  through the Files window. Everything else – colours, fonts, printing, find and replace – is forwarded to Wine's own library, which
  lies beside it as `cdlgwine.dll`. `ultar-wine-app` puts both in the way of the program (`WINEDLLOVERRIDES`); no file of Wine is changed.
* The question goes to the bridge as a small file (`C:\ultar\ask\<name>.ask`, `src/files/slips.rs`), looked for four
  times a second and only for Windows programs; `C:\ultar` is the folder of the copies. What the person chose is a path
  like `C:\ultar\3\Mein Brief.txt`; a name the program's old character set does not know is given in its short form.
* It gives a program nothing it could not have asked for itself: the same questions, the same window, the
  same answer as for a Linux program. A question can only name a purpose and a suggested name.
* Without the channel, and for a dialog that chooses a **folder**, Wine's own dialog comes as before: no folder is ever handed
  over. Program parts inside a dialog (`lpfnHook`, own controls) are not shown.

### Android apps (stage P5)

**Runtime.** `tools/foreign/make-android-runtime.sh AREA [OUT]` builds in a build tree of its own (Ubuntu of
the area's release with the build dependencies, never in the area, never on the VPS) from these sources
(their licences; the commits are written to `OUT/SOURCES` and `/opt/ultar-android/SOURCES`):

| Source | Commit / tag | Licence |
|---|---|---|
| `android_translation_layer` (gitlab.com/android_translation_layer) | `b87f0455fda749b8138eba52dee45e0105861656` | GPL-3.0-or-later |
| `art_standalone` (ART, libcore, wolfSSL-JNI) | `381138f574985b593eaaa64ad5660cfc4040d4b4` | Apache-2.0, GPL-2.0 with classpath exception (libcore) |
| `bionic_translation` | `6253dec7f24a57a94039a088cb436d880e92e3be` | Apache-2.0 / BSD |
| `libopensles-standalone` | `c6982620c7dadeb90220b23c575b25eeffda765f` | Apache-2.0 |
| `wolfssl` (github.com/wolfSSL) | `v5.8.2-stable` (`decea12e223869c8f8f3ab5a53dc90b69f436eb2`) | GPL-3.0-or-later |

Everything installed by the five builds goes into one package `ultar-android-runtime` whose `Depends` are the
Ubuntu packages of the libraries it needs (from the programs' `NEEDED` entries); it is installed into a
copy of the area with the area's apt (set-id bits removed, no device node left, every program's libraries
resolve). `OUT/linux` is the area with the component (`/etc/ultar-runtime` gets `android=<version>`),
`OUT/linux-android-<version>-amd64.ext4` its image, with `ULTAR_PKG_KEY` a signed component
`foreign.android-runtime-<version>-amd64.uap`. A self-test lets ART run a program of its own in the area
(`OUT/hello.dex`, also used on the Ultar kernel). Since 2026-12-21 (owner's decision, OFFEN-PLAN 2.18) a red or
unbuilt self-test stops the script before the image, the component and any signature
(`tools/foreign/art-selftest.sh`, tested by `tools/foreign/test-art-selftest.sh` in the CI job "gate"; Linux, a real
run of the build script is still to come).

What the component never has: Google services or any Play store; real device identities (ATL answers fixed
values: the Android id `_totally_an_androidID`, manufacturer and model fixed, system properties
`unknown`; the area's `/etc/machine-id` is empty); location, microphone and WebView (`ultar-apk-run`
unsets ATL's switches `ATL_UGLY_ENABLE_LOCATION/MICROPHONE/WEBVIEW` and the debugger port
`JDWP_LISTEN`).

**Inspection** (pure Rust, `src/apk`, in the inspection cell as the internal program
`/.ultar-internal/apk-inspect`; the service re-checks the bounded line answer): ZIP (stored/deflate, no
ZIP64, no encryption; at most 100 000 entries, 16 MiB directory), the binary `AndroidManifest.xml`
(package, version name/code, min SDK, permissions, label, icon, the enabled launcher activity or alias),
`resources.arsc` (label per language, icon per density, references followed four deep), APK Signature
Scheme v3 then v2 (signing block, signature over the signed data with the signer's key: RSA PKCS#1 and
PSS, ECDSA P-256/P-384; the certificate's key must be the signing key; content digest over the entries,
the directory and the end record in 1 MiB chunks). The ZIP, manifest and resource readers are fuzz-tested
(no panic, bounded memory); the signature check is tested with files signed by a test signer
(`src/apk/testsign.rs`, feature `test-sign`, never in the service) and with changed bytes.
The dialog shows the signer as the SHA-256 of its certificate with its common name, **unverified** (an
Android certificate names nobody checked). Suggested: "internet only" when the app asks for `INTERNET`,
nothing else. The call log, SMS and body sensors are never granted; the answer lists those the app asks for
(`Inspected.not_granted`, texts `foreign.android.*`). Camera, microphone, location, contacts,
notifications and the phone are asked for while the app runs (`Inspected.asks`, see "Android permissions" below);
installing grants none of them.

**Refused** (`Inspected.refusal`, texts `foreign.refusal.*`; `foreign.install` ends `Failure::Damaged`
before anyone is asked): only ARM code ("needs an ARM processor"), other processors, unsigned, JAR signing
(v1) only, a signature that does not match, no start screen, the runtime not installed. An **update** must
come from one of the installed app's signers (else `Failure::SignerChanged`, before anyone is asked) and
must not be older (`Failure::Older`).

**Installation** (installation cell, internal program `/.ultar-internal/apk-place`, which reads the copy
again and must find the same package without refusal): the APK as
`/opt/ultar-android/apps/<package>/base.apk` (0644 root) and its x86-64 libraries (`lib/x86_64/*.so`, plain
names only, at most 512 files, 256 MiB each, 1 GiB together) in `…/<package>/lib`; the icon (largest
density, at most 256 KiB) next to the others; the app `foreign.apk-<name>` (kind `compat-apk`, same profile
and cell as a Linux program: area read-only as its root, own user, no bus, no network without the
permission) starting `/opt/ultar-android/bin/ultar-apk-run <package> <activity>` behind the Wayland bridge.
**Removal** deletes the package's directory in the area (internal program `apk-remove`) and the app with its
data.

**Start** (`ultar-apk-run`): the app's data (`ANDROID_APP_DATA_DIR`, ART's `ANDROID_DATA`) is
`$HOME/android` – writable, never executable; native code is never extracted there
(`ATL_SKIP_NATIVES_EXTRACTION=1`): its `lib` is a link to the read-only copy in the area.

**Pictures.** ATL decodes every Android `Bitmap` with GTK; gdk-pixbuf 2.44 of the area loads images through
glycin, which starts its loaders with `bwrap` – without the area's bwrap stand-in (above, `bwrap-shim.c`)
every picture stayed empty in the app's cell and the test app stopped with a `NullPointerException`.
`make-android-runtime.sh` refuses a Linux area without it.

**Checked** (`tools/foreign/android-e2e.sh`, 28.11.2026, Linux server, real cells, headless Weston as the
display): Gravity Defied (`org.happysanta.gd_29.apk` of ATL's test set, SHA-256 `0786257c…d675`, Java, APK
signature v2) – inspected (label, version, signer, "internet only" suggested), refused variants (ARM only,
one changed byte, JAR signing only, unsigned), cancel installs nothing, installed as `foreign.apk-gd` (uid
20000), its window shows the game (menu, track, pictures), an update by another signer and an older one are
refused, removal leaves nothing: `FOREIGN-ANDROID-E2E: ALLES OK`.

**Android permissions (02.12.2026).** An Android app asks for a permission while it runs; the person
answers in the system dialog and can change the answer under Settings › Apps from other systems.

| Class | Permissions | What happens |
|---|---|---|
| on request (`ANDROID_ON_REQUEST`) | camera, microphone, location, contacts, notifications, phone (state, number, starting calls) | asked in the system dialog (`sysdialog.permission`): "this time only" lasts until the app ends, "allow" is stored, "refuse" is stored and the app is not asked again until the person changes it |
| never (`ANDROID_NOT_GRANTED`) | call log, SMS, body sensors | refused without asking |
| everything else | – | as ATL answers it (the app's own storage: granted; unknown: refused) |

An app gets only what its manifest declares (`AppRecord.android.declared`, read at installation; an update
keeps the answers for what the new version still declares). **Nothing is granted for show:** of the six
words `camera`, `contacts`, `microphone`, `notifications` and `phone` are reachable by Android apps on this version (`ANDROID_AVAILABLE`;
`phone` is what the Android runtime knows of the device – without a SIM "no SIM, no number", as on a tablet;
`camera` since 02.12.2026: the camera service, see "Camera" below; `contacts` are the contacts of the
person in front, read only, from the contacts service). For the
one other word an asking app is answered `unavailable` (Android: refused), no dialog appears, and the settings
show the switch as "not available for Android apps in this version". Location
needs a provider of the system first – see "Camera, location, contacts" below for what exists,
what was built and what is missing.

The way from the cell to the system (the cell has no bus):

```
 app ─ ATL (android.atl.UltarSystem) ─ stdout "@ultar ask android.permission.X" ─▶ launcher (watcher of the cell)
        ▲                                                                              │ foreign.android_line {id, line}
        └──────────── stdin "granted" | "denied" | "unavailable" | "ok" | "error" ◀────┘        ▼
                                                                    ultar-foreign ─ sysdialog.permission / notify.post
```

* **ATL side** – `tools/foreign/android-ultar/` (`UltarSystem.java`, `apply.py`), applied by
  `make-android-runtime.sh` to the copy of ATL that is built and part of the component's pin:
  `PackageManager.checkPermission` asks `query`, `Activity.requestPermissions` asks `ask` for each
  permission on its own thread and calls `onRequestPermissionsResult`, `NotificationManager` sends
  `notify`/`cancel`. `ultar-apk-run` sets `ULTAR_ANDROID_LINES`; without it nothing is written and nothing
  is granted. A query never waits for an open question (the last answer counts, reused for 2 s).
* **Launcher** – only for the UI of an app `foreign.apk-…`: its standard input is a pipe, output lines that
  start with `@ultar ` are passed on instead of logged (at most 1024 printable ASCII bytes, one line at a
  time, each on a thread of its own so the output is still read), and only one lower-case word is written
  back. When the app ends the launcher sends `ended` (the app cannot: the word is refused from a cell).
* **Service** – `src/android.rs` reads the line strictly and decides (`verdict`); `service.rs` asks the
  person on a worker (one question per app at a time), stores the answer in the state and posts or
  withdraws the app's notifications (`notify.post` with the app's id, title and text as data; needs
  `notifications`). Bus policy: the launcher may call `foreign.android_line`, the settings
  `foreign.set_android`, the service `sysdialog.permission`, `notify.post`, `notify.dismiss`.

**Checked** (02.12.2026, Linux server, real cells, headless Weston; `tools/foreign/android-e2e.sh` with
`ANDROID_SDK=<dir>`, which builds the test app `tools/foreign/android-ultar/testapp` – without an SDK that
stage says SKIPPED): the runtime builds with the additions (`ANDROID-RUNTIME: OK`); Gravity Defied still
installs, shows its window and leaves (`FOREIGN-ANDROID-E2E: ALLES OK`); the test app declares
notifications, camera, SMS and the phone and asks for all four – the person is asked **twice**, for
notifications and the phone, the app gets `granted, denied, denied, granted`, `areNotificationsEnabled()` turns true and its notification
arrives at the notification service with the app's id, title and (Arabic) text; taken back with
`foreign.set_android` it is refused at the next start, no question, no notification
(`FOREIGN-ANDROID: permissions ok`). Unit tests: contract (`ultar-bus`), lines and verdicts
(`ultar-foreign`), the launcher's relay rules and its way back, the settings page (clicks, ar/en).
**Not checked:** the question on a real screen (the test answers for the system dialog), "this time
only", and anything of this on the Ultar kernel (there ART has run only with a test program, no app with a window – see Verification).
Every notification of an app carries "Open" (`open_app`, 2026-12-24): the shell opens the app, which also wakes it from the
light sleep; the app's own notification buttons are not passed on.

**Sound (02.12.2026).** Every app from another system (Linux, Windows through Wine, Android) plays
through the sound server; nothing of it reaches a sound card directly.

```
 app ─ ALSA "default" (/etc/asound.conf of the Linux area: plug → file "|/.ultar/ultar-sound play")
          └─ ultar-sound (in the cell, the app's user) ─ /.ultar-sound/sound.sock ─▶ ultar-audiod
                                                                                     (--streams app.foreign:profile)
```

* **Linux area** – `make-linux-runtime.sh` writes `/etc/asound.conf`: the default device converts to
  48 kHz stereo 16 bit and hands the PCM to `ultar-sound` through a pipe. An area built before this has
  no sound until it is built again.
* **`platform/ultar-sound`** – lies beside the Wayland bridge (`/usr/lib/ultar/foreign`, in the cell
  `/.ultar`): one play stream of class media, whole frames only; the sound server takes what it can play,
  so the app is held to the speed of the card. Without a sound server the PCM is thrown away at its own
  speed (the app does not race through its music). It never records.
* **Launcher** – `foreign_sound` (`/run/ultar/audio/app.foreign`) is bound read-only at `/.ultar-sound`
  in the cells of such apps: only this directory with its one socket, nothing else of the sound server.
* **Sound server** – `--streams app.foreign:profile` makes `app.foreign/sound.sock`; whoever connects must
  run as an installed app of the launcher profile `app.foreign` (the launcher's list, asked every 5 s; a
  removed app is no member). Rights from the bus policy rule `app.foreign`: `audio.play` only.

Checked on .12: `tools/foreign/sound-alsa-check.sh` – one second of 44.1 kHz mono through the area's ALSA
device arrives as 48 kHz stereo, class media (`SOUND-ALSA: OK`); `android-e2e.sh` – PCM written in the app's
real cell reaches the test's sound server as the app's own user (`FOREIGN-ANDROID: sound ok`). Unit tests:
`ultar-sound`, `ultar-audiod` (profile members), `ultar-launcher`.
**Not checked:** the real `ultar-audiod` with a card behind it (the tests stand in for it), a real app
(Spotify, WhatsApp), anything on the Ultar kernel. **Missing:** volume per app. Programs that speak
only PulseAudio: "PulseAudio" below.

**Microphone (02.12.2026).** An app from another system records only while the person allows exactly
this app – never by its profile.

```
 app ─ ALSA capture (asound.conf: plug → pcm_ultar, a device of the area) ◀─ /.ultar-sound/sound.sock ◀─ ultar-audiod
```

* **Who may:** Linux and Windows apps have the switch *Microphone* (`Choices.microphone`, settings;
  turning it on is confirmed by an administrator like every widening). An Android app asks while it
  runs (`RECORD_AUDIO` → the system dialog, word `microphone`, now in `ANDROID_AVAILABLE`); the person
  changes the answer in the settings. `foreign.microphones` lists the launcher ids of the allowed apps.
* **Who enforces:** `ultar-audiod`. The policy rule `app.foreign.mic` (`audio.capture`) says that such
  apps may record at all; on the profile's socket a connection gets the right only if the kernel's
  peer user id is one of the allowed apps (asked with the launcher's list, every 5 s). Taking the
  microphone back closes the running recording within that time. Without the rule: nobody.
* **In the cell:** nothing but the device. `pcm_ultar` (`tools/foreign/alsa-ultar/pcm_ultar.c`, built
  into the area against the area's own ALSA library; the build tools leave the area again) asks the
  sound server for a recording stream when the app starts recording and closes it when the app stops.
  A refused app hears silence at the speed of a microphone (as an Android app without the permission
  does); the sound server is asked again every second, so an answer given meanwhile takes effect
  without a restart. (A first attempt with ALSA's `file` device and a FIFO failed the check: that
  device has no clock, a program got a second of "recording" at once and almost all of it empty.)
* **Android:** ATL's `AudioRecord` reads the area's ALSA device, so it goes the same way. ATL's own
  switch for recording (`ATL_UGLY_ENABLE_MICROPHONE`) is set by `ultar-apk-run`; it decides nothing:
  `RECORD_AUDIO` is the person's answer (the system's lines) and the sound server lets exactly the
  allowed app record. (Until 02.12.2026 the switch was left off, so an Android app could be allowed
  the microphone and still recorded nothing.)

Checked: unit tests (`ultar-audiod`: allowed / not allowed / taken back while recording;
`ultar-foreign`, `ultar-bus`, settings), `sound-alsa-check.sh` (`SOUND-ALSA-MIC: OK`: `arecord`
records three seconds of 16 kHz mono through the area's device in three seconds – about one second
of silence while the stand-in sound server refuses, then exactly what it sent; nothing is asked for
before a program records). **Not checked:** a real microphone behind the real
`ultar-audiod`, a real app (WhatsApp voice message), the Ultar kernel (`timerfd` there).
Inside a freshly built area (Ubuntu 26.04, .12): the device is built there, the build tools are gone again,
`AREA=<tree> sound-alsa-check.sh` gives `SOUND-ALSA: OK` and `SOUND-ALSA-MIC: OK` with the area's own
`asound.conf` and ALSA library. For the Ultar kernel there is the check `area-sound` of `foreigntest`
(`tools/kern-test/foreign-e2e.sh` with `SOUND_BIN=` and an area with `alsa-utils`): on .12 in QEMU
`FOREIGN: area-sound ok` (played 120000 bytes; recorded 32000 samples in 2636 ms, all as given),
`FOREIGN: ALLES OK`. **Echo:** Android apps get the echo taken out (`ULTAR_MIC_ECHO=1`, `ultar-apk-run`); Linux and
Windows apps record plainly by default and have the device `ultarvoice` for calls. **Decided, not
missing:** no call class for such apps – priority that turns everybody else down stays with the
system's own telephony.

**Camera (02.12.2026, `ultar-camerad`).** An Android app gets the pictures of the system's camera only
while the person allows exactly this app. The cell stays as it is: no device node, no kernel right, no bus.

```
 app ─ android.hardware.Camera (ours, in ATL) ─ android.atl.UltarCamera ─▶ /.ultar-camera/camera.sock ◀─ ultar-camerad ◀─ /dev/ultar/kamera[-voll]
        │ line "camera" (and "cameras")                                                                       ▲ camera.prepare
        └────────▶ launcher ─ foreign.android_line ─▶ ultar-foreign ─────────────────────────────────────────┘
```

* **The service** (`system/services/ultar-camerad`, user 846, kernel right `camera` and nothing else,
  `rootfs/etc/ultar/services/camerad.toml`) is the one holder of the camera node for apps from other
  systems. It serves the pictures on a stream socket in a directory of its own
  (`/run/ultar/camera/app.foreign/camera.sock`, mode 0666: the file decides nothing), which the launcher
  binds read-only at `/.ultar-camera` into the cells of **Android apps only** (`launcher.toml`
  `foreign_camera`, `foreign::camera_dir`: ids `foreign.apk-…`; a Linux or Windows app does not even
  see the socket).
* **Who gets pictures:** the kernel says who connected (`SO_PEERCRED`; no word of the kernel: nobody).
  At **every** new connection the service asks afresh which apps are installed with which user id
  (`launcher.list`) and which of them the person allowed the camera (`foreign.cameras`: the stored yes,
  or "this time only" while that app runs – a stored refusal ends it); nothing is decided on an older
  list. No answer within 5 s, or one of the two services silent: refused. While somebody watches the
  list is asked again every 2 s and at once when `ultar-foreign` says that something changed
  (`foreign.changed`): **taking the camera back ends the running stream** (the app is told `denied`,
  not one more picture). If the two services stop answering, who watches is cut off after 10 s.
* **The camera is off unless somebody allowed watches:** the node is opened when the first allowed
  connection is admitted and closed with the last (opening starts the camera, closing stops it). A
  refused connection never opens it. Every start and end of a stream is in the log with the app
  (`camerad.stream_started`, `camerad.stream_ended`, `camerad.refused`).
* **One way in for everybody (OFFEN-PLAN 7.10):** the camera app (manifest `devices = ["camera"]`, socket
  `/run/ultar/camera/app.system`, `ULTAR_CAMERA`) and video calls (`ultar-calld`, `--allow-service 829:phone`)
  read the pictures here as well; nobody else holds the kernel right. A system app gets pictures only after the
  person allowed it in the system dialog (`sysdialog.permission`, asked at its `camera.prepare`; "always" is that
  person's answer and kept in `/data/ultar/camerad/people/<account>/apps`, "this time" until its last stream ends).
  **One size at a time, nobody is interrupted:** readers of the same size share the pictures; a reader of the
  other size is answered `busy`.
* **Protocol** (`src/proto.rs`): hello `"UCAM" 1 <mode> 0 0` (mode 0: the small picture, 320×240 on the
  Ultar kernel; 1: the full one, up to 1280×720), answer `"UCAM" 1 <status> 0 0` (0 ok, 1 denied, 2 busy,
  3 no camera, 4 failed; not 0: closed), then pictures `<length, u32 little endian> <JPEG>` at the pace
  of the camera (the camera's own JPEG with the Huffman tables put in, at most 4 MiB), the end
  `0 0 0 0 <status>`. A reader that falls behind loses pictures, never a part and never the newest. At
  most 8 connections, 2 per user; no hello within 2 s, anything that is not the protocol, or a word
  after the hello: closed without an answer.
* **Only while needed** (`docs/architecture/dienste-bei-bedarf.md`): `manual`,
  `wake = ["call:camera", "topic:account.removed"]` (a removed account's answers are deleted), `idle_stop = 30`. The one bus call `camera.prepare` is made by `ultar-foreign` when an app writes the
  line `camera` **and the person allows that app** (declared, available, yes) – a refused app can
  neither start the service nor learn from this line whether a camera exists. Answers of the line:
  `ready`, `none` (allowed, but no camera), `denied`, `unavailable` (no camera service). The line is a
  courtesy for starting the service; the service decides by itself. The line `cameras` answers
  `count 1` to an app whose manifest declares the camera while the kernel's node exists
  (`ultar-foreign --camera-node`, only looked at) – as on Android this needs no permission and says
  only that there is a camera. The service stays while a connection is open (`in_use`).
* **ATL side** (`tools/foreign/android-ultar`): `UltarCamera.java` (the stream; connects with
  `android.system.Os` – ART has no other Unix sockets; strict reader) and `Camera.java`, which
  **takes the place of ATL's empty `android.hardware.Camera`** (pinned ATL b87f0455: `open()` answered
  null). One camera, number 0, reported as facing away from the screen so that `open()` finds it;
  `Parameters` with exactly the two sizes; the preview as NV21 to `setPreviewCallback`,
  `setOneShotPreviewCallback`, `setPreviewCallbackWithBuffer` (decoded with ATL's `BitmapFactory`) and
  drawn into the `SurfaceHolder` of `setPreviewDisplay`; `takePicture` hands the camera's own JPEG in
  the full size (the third picture after the start, for the exposure; the preview stops, as on
  Android); `autoFocus` answers at once (fixed focus, as Android does for such cameras); taken back or
  camera gone: `ErrorCallback`. `PackageManager.hasSystemFeature("android.hardware.camera"[".any"])`
  follows the line `cameras`. Without the person's yes `Camera.open` throws what Android throws.
  **Not there:** `camera2`/CameraX (ATL has only an empty `CameraManager`; an app that uses only
  `camera2` finds no camera), `setPreviewTexture` (accepted, shows nothing), video recording
  (`MediaRecorder`), focus, flash, zoom, a second camera.
* **Group bound:** with the service's socket the bus broker is in 33 groups (34 with the contacts service's own user); the bound of the Ultar
  kernel and `ultar-sys` was raised from 32 to 48 (`kernel/ultar-kern/src/cred.rs`, `MAX_GROUPS`,
  `rechtetest`) – as it was raised from 16 to 32 before. **An image needs the new kernel with the new
  service files**, otherwise the broker does not start.

Checked here: unit tests of the service with real sockets and a scripted camera (allowed; not allowed
and the camera never opened; nothing decided on an old list; no answer is nobody; taken back while
streaming; in use by somebody else, same size shared, other size busy; no camera, camera failed,
camera pulled out; preview closed and the full picture asked for in the same moment; strict protocol;
limits, slow reader), the protocol's bytes, the node reader; a process test with the real
`ultar-camerad`, a real broker and stand-ins for launcher and `ultar-foreign` (a pipe as the camera):
refused, allowed and pictures arrive, it stays beyond its quiet time while somebody watches,
`foreign.changed` ends the stream, it leaves by itself with success; `ultar-foreign` (the lines, the
camera service called only for an allowed app, "this time only" in `foreign.cameras`); the launcher
(config key, the directory only for Android apps and never a link, the plan's command line);
`ultar-busd`/`ultar-init` against the shipped files; `tools/foreign/android-ultar/check.py` (apply.py
on a stand-in tree with the places as read in the pinned ATL, twice, and on a tree without them;
everything compiled as Java 8; `Camera` against the service's bytes over pipes: number of cameras and
feature, sizes, a red preview picture as NV21 82/240/90 drawn into the surface, the photo is the third
picture, in use, taken back → error 2, refused → exception). **Not checked – nothing of it ran:** a
real camera (the node of the Ultar kernel), the Ultar kernel at all (the raised group bound, peer
credentials of this socket, the service woken by `camera.prepare` through the real service manager),
a real cell with the bound directory (the Android end to end got the check `camera-dir`/`camera-write`,
it runs on the build server), the Java compiled against and running in the real ATL
(`android.system.Os` sockets in ART, `BitmapFactory` on a camera JPEG off the main thread, the preview
drawn into a real `SurfaceView`), and any real app.

**Location, contacts (02.12.2026) – bridge built; contacts available since the contacts service
exists (below), location still `unavailable`.** (The camera was the third of this block; its row and
paragraph below describe the state before the camera service.) The owner's
requirement: an Android app uses them when the person allows it, with real data of the system and the
system (not the app) enforcing the answer per app. What the system has today, looked up in the tree:

| | What the system has | What is missing for Android apps |
|---|---|---|
| Camera | The kernel nodes `/dev/ultar/kamera` (320×240) and `/dev/ultar/kamera-voll` (1280×720) of the Ultar kernel (`svcdev/kamera.rs`, first USB camera, one read = one JPEG, **one opener**, kernel right `camera`). Read directly by the camera app (`ULTAR_CAMERA`, set by the launcher) and by `ultar-call` during a video call. No node on a Linux base, **no camera service**. | A camera service that owns the node, shares the one opener between the camera app, calls and others, shows "in use", and serves the pictures on a socket to exactly the allowed apps. An app's cell has no device nodes and no kernel rights and must not get them. |
| Location | Trait `Gnss` in `ultar-hal` (only the mock implements it); the setting `privacy.location` (needs the capability `gnss`); on the Samsung A30 only, the service `gnss` (vendor HAL in a chroot, root) writes `/run/ultar/gnss.nmea` while the old phone surface keeps `/run/ultar/gnss.want` fresh, and that surface reads it. No receiver and no location source on a PC, **no location service on the bus**. | A location service: one owner of the receiver (HAL `Gnss`), switched by `privacy.location`, answering "the newest fix" to the services allowed by the bus policy. The A30's file is a private arrangement of a root surface on a device where Android apps do not run (ARM-only code is refused; the Android runtime is x86-64). |
| Contacts | **The contacts service `ultar-contactsd`** (`docs/integration/ultar-contactsd.md`): the contacts of the person in front, one checked file per person, edited in the phone app. (The old phone surface `platform/ultar-shell` still keeps its own `/data/ultar/contacts.toml` as root; nothing reads it here.) | Nothing for reading. An app cannot write contacts (decided: no write line). |

So `location` is not in `ANDROID_AVAILABLE`: with its provider missing, an asking app is still told
`unavailable`, nobody is asked, and no data – real or made up – leaves the system. `camera` and
`contacts` are in the list since their providers exist (the camera service above, the contacts
service in the next paragraphs). What was built on this side of the providers:

* **Location and contacts over the line** (the data is tiny, and the launcher already knows whose cell
  wrote a line – stronger than a peer credential): `location` answers
  `fix <lat> <lon> <height m> <accuracy m or -> <speed m/s> <course> <unix ms>`, `none`, `denied` or
  `unavailable`; `contacts <offset>` answers `list <next offset or end> <name hex> <number hex> …` (pages
  that fit one line, at most 2000 contacts, names cut to 96 bytes, control characters removed, a contact
  without a number left out), `denied`, `unavailable` or – when the contacts cannot be read right now –
  `error`. **Read only:** there is no line that writes a
  contact (`WRITE_CONTACTS` shares the word but gives nothing more).
* **Who enforces:** `ultar-foreign` (`src/devices.rs`), for every single line: the app must declare the
  word in its manifest, the word must be available, and the person's answer must be yes (stored, or "this
  time only" while the app runs). A data line never asks the person; taking the answer back in the
  settings refuses the very next line. A position that is implausible, from the future or older than 30 s
  is answered `none`.
* **Provider interfaces:** `devices::LocationSource` (`fix() -> Option<Fix>`) and
  `devices::ContactsSource` (`contacts(offset) -> Option<ContactsPart>`: a part of the list from `offset`
  on and the count of all; `None`: cannot be read now), held by the service in `Devices`. **Location: none
  on this version.** Whoever builds the location service implements the trait with a
  bus call, adds exactly that call to the bus policy for `foreign`, sets it in the service and
  only then adds the word to `ANDROID_AVAILABLE` – the way contacts went:
* **Contacts – the provider (02.12.2026):** `src/contacts.rs` `BusContacts` asks the contacts service
  with `contacts.list` (the one call of that service in the policy rule `system.foreign`; no call that
  writes), set when the service starts (it reads over the service's own bus connection). One call per
  line of an app, and only after the decision that this app may read – a refused, undeclared or undecided
  app never causes a reading. The list is the one of the **person in front**; with nobody in front, a
  damaged store or no answer within 3 s the app gets `error` (its runtime then throws
  `SecurityException`, as without the permission) – never an empty list, which an app could take for "the
  person has no contacts". The question: `sysdialog::Permission::Contacts` ("Allow “app” to use your
  contacts?", texts ar/en/de in the desktop and the phone dialog), `android::dialog_permission("contacts")`.
  The contacts service sleeps when unused; the first line of an app wakes it (the line waits for it).
* **Way back:** the launcher writes one *plain line* into the cell instead of one word
  (`android_answer_ok`: at most 1024 bytes of `a–z 0–9 space . -`, starting with a letter; anything else
  becomes `error`). Texts stay hex, so nothing an answer carries can end a line or steer a terminal.
* **ATL side:** `UltarDevices.java` (pure Java: reads the two answers strictly, hands on nothing it did
  not understand), `UltarContacts.java` (answers a query on `com.android.contacts` with a `MatrixCursor`:
  `_id`/`contact_id`, `display_name`, `data1`, …; a selection other than `<id column> = <number or ?>`
  gives no rows rather than wrong ones; without the person's yes it throws `SecurityException` as Android
  does). `apply.py` wires `LocationManager.getLastKnownLocation` and `ContentResolver.query` **only
  where ATL has exactly these places and the classes they need**; otherwise it prints `NOT WIRED: …` and
  builds as before. Only the last known position is wired – no `requestLocationUpdates`, no `camera`.
* **Camera:** built since – see "Camera" above. `foreign.cameras` lists the launcher ids of the Android
  apps the person allowed the camera (stored yes, or "this time only" while the app runs); only
  `system.camerad` may call it.
* **Location, wiring fixed (02.12.2026):** the first build with the real ATL printed
  `NOT WIRED: location (… 0 places for 'public void setAltitude(double')` – ATL's `Location` has no
  setters for height, speed, course and time. `apply.py` now uses ATL's own constructor with all seven
  values (read in the pinned sources; accuracy unknown becomes 0, Android's "none"). The position
  stays `unavailable` – only the wiring changed.

Checked: unit tests – contract and the plain line (`ultar-bus`), lines, verdicts and the answers against
test providers: allowed / not declared / refused / taken back / "this time only" / stale or implausible
position / pages of contacts / a store that cannot be read / the camera list (`ultar-foreign`,
`src/devices_tests.rs`), the way back (`ultar-launcher`); **contacts through the real service**
(`ultar-foreign/tests/android_contacts.rs`: the real `ultar-foreign` behind the real broker, lines as the
launcher sends them, stand-ins for the dialog and the contacts service): nothing decided → `denied` and
no question; `ask` → the person sees the contacts question with the app's name → `granted` → exactly the
person's 120 contacts over several lines, one reading per line; an app that did not declare contacts and
an app the person refused get nothing and cause no reading; taken back in the settings → the next line
`denied`; "this time only" ends with the app; nobody in front or a damaged store → `error`. The real
contacts service with exactly this service's rights (list only): `ultar-contactsd/tests/process.rs`; `tools/foreign/android-ultar/check.py` (the three Java files compile as Java 8
against stand-ins for the five Android classes they use, and read the answer lines as specified);
`apply.py` against a stand-in tree (wired, not wired, twice). **Not checked:** the Java against the real
ATL sources (they were not at hand: the patch places are written from Android's public API – the first
`make-android-runtime.sh` with them must be read by a person, and its pin changes), any of it in a
running app: **no contact has reached a real Android app yet** (not WhatsApp, not the test app – its
manifest does not ask for contacts, so `android-e2e.sh` neither proves nor changes anything here), and
`ultar-foreign` and `ultar-contactsd` were not run together in one system (each was run against a
stand-in for the other). No real position exists to hand out.

**On the test machine (Beelink, Ultar kernel, built-in sound card, 02.12.2026):** the installed sound
server was replaced for the check by this one with two more sockets (no cell, no installed app: the
area's `aplay`/`arecord`, ALSA library, `asound.conf`, `pcm_ultar` and `ultar-sound`, started as two
app user ids). Playing: the stream was accepted and the tone was heard at the device. Recording: seven
seconds arrived in time and are the card's input (noise of an open input, peak 11 – not the silence of
a refused app). **Found there:** with a recording running at the same time, five seconds of tone took
15.5 s to be taken (alone: 3.8 s) – playing while recording is too slow on the built-in card. The
sound server's own logic keeps its speed beside a recorder (test
`playing_keeps_its_speed_while_somebody_records`), and the kernel's sound node never waits; the machine
ran a kernel older than `main` at that time. To be measured again there with `main` installed: if it
stays, it is the card's driver or the kernel's timers under several short sleepers. Not checked there: a cell, an installed app, who is
let in (the installed system is older than this work).

**PulseAudio (02.12.2026).** A program that speaks only PulseAudio (Firefox, many Electron and SDL
programs, Wine when it finds a PulseAudio) gets a daemon of its own, in its own cell, as itself. The
daemon is an ordinary program of the app: it has the cell's one socket and nothing more, so who may
play and who may record is decided by the sound server exactly as for ALSA.

```
 app ─ libpulse ─ $XDG_RUNTIME_DIR/pulse/native ─ pulseaudio (started by the app's first connection)
        ├─ module-alsa-sink   device ultarout (pcm_ultar, playing)  ─▶ /.ultar-sound/sound.sock ─▶ ultar-audiod
        └─ module-alsa-source device ultarin  (pcm_ultar, recording) ◀─ /.ultar-sound/sound.sock ◀─ ultar-audiod
```

* **The daemon** – Ubuntu's `pulseaudio` (17 in 26.04, universe; it needs no systemd, bus, udev or
  rtkit when it is told not to look for them). `pipewire-pulse` was not taken: it needs PipeWire and a
  session manager beside it. Nothing starts it but libpulse itself (`autospawn`, which Ubuntu turns
  off by default): `tools/foreign/pulse-ultar/client.conf` → `/etc/pulse/client.conf.d/50-ultar.conf`,
  `daemon.conf` → `/etc/pulse/daemon.conf.d/50-ultar.conf`, `ultar.pa` → `/etc/pulse/ultar.pa` (the
  only script: the two ALSA devices, the unix socket, closing unused devices; no detection, no network,
  no bus, no saved state, no shared memory). Its socket and pid file lie in `XDG_RUNTIME_DIR`
  (`/tmp/.run`, the app's private `/tmp`), its cookie in the app's data (`~/.config/pulse`). It ends ten
  seconds after the app's last connection and with the cell. The launcher starts and sets nothing.
* **Playing** – `pcm_ultar` is now also a playing device with a clock (`pcm.ultarout`): what the
  daemon writes waits in the device's buffer and goes to the sound server as fast as that reads; the
  socket is kept small (`SO_SNDBUF`), so the position the daemon sees is what was taken. Without a sound
  server the sound is thrown away in time and asked for again every second. The stream exists from the
  first sound until two seconds after the last (`module-suspend-on-idle`).
* **Recording** – `pcm.ultarin` is `pcm_ultar` with `ask_after_ms 200`: PulseAudio opens its
  recording device for a moment when it starts (and when it ends), although nobody records; the
  device asks the sound server only after it has run 200 ms, so the microphone is not asked for then
  (in one run of the check 5 ms were already enough). The price: the first 0.2 s of every recording
  through PulseAudio are silence. The stream is closed the moment the last recording program stops.
  `ULTAR_MIC_ECHO=1` (Android apps) reaches the device through the daemon's environment.
* **Plain ALSA stays as it was** (`default` → the pipe to `ultar-sound`, recording → `pcm_ultar`). The
  package's ALSA hook (`/etc/alsa/conf.d/99-pulse.conf`) is put aside with `dpkg-divert`: with it every
  ALSA program started the daemon. The area's default playing device was **not** moved to the clocked
  device: that needs the area and kernel checks, which were not run for this work.
* **What changes for apps that worked before:** a program that prefers PulseAudio when it finds one
  (Wine, SDL, GStreamer) now plays through the daemon and `pcm.ultarout` instead of the pipe.

Checked (in a container, Ubuntu 24.04, PulseAudio 16.1, ALSA 1.2.11; stand-in sound server that takes
sound at the speed of a card): `tools/foreign/sound-alsa-check.sh` –
`SOUND-ALSA-CLOCKED: OK` (one second played on `ultarout` takes one second and arrives sample for
sample) and `SOUND-PULSE: OK`: as a user id nobody knows, with only `HOME` and `XDG_RUNTIME_DIR` set,
a plain ALSA program starts no daemon; `paplay` starts one by itself, two seconds arrive sample for
sample in two seconds as a play stream of class media; nothing asks for the microphone meanwhile;
`parecord` gets what the stand-in records (after the 0.2 s) and the recording stream is closed when
it stops. The same with `AREA=/` on that container after it was set up as `make-linux-runtime.sh`
sets up the area (its `/etc/asound.conf`, the device in `/usr/lib/ultar/alsa`, the files in
`/etc/pulse`, the diversion, an empty `/etc/machine-id`). Both safeguards were seen to matter: without
the diversion and without `ask_after_ms` the check fails.
**Not checked:** `make-linux-runtime.sh` itself with these changes (only `sh -n`; the package set of
26.04 was read from the archive's index, not installed), a real area and a real cell (read-only root,
the cell's `/dev`), the real `ultar-audiod`, the Ultar kernel (non-blocking `send` and `SO_SNDBUF` on
its unix sockets, `timerfd`), any real app (Firefox, Wine, an Android app), playing and recording at
the same time, how much larger the area gets (`pulseaudio` brings `libasound2-plugins` and with it
FFmpeg's libraries). **Known:** when the daemon ends it opens its playing device once more for a
moment (a play stream of about 0.1 s of silence); sound is up to about 0.1 s later than the daemon
believes (what the socket and the device's buffer hold).

**What ATL cannot do (yet).** ATL implements a part of the Android API on GTK: many apps stop at an
unimplemented class or method; no Google services (by design); no WebView, location or microphone (off
here); no GPU – OpenGL ES runs on Mesa's software renderer only, 3D games are slow; no other app's activities
or content providers, no background services that outlive the window, no notifications into the system yet;
ARM-only apps are refused (no translation of ARM code). ART runs without a compiled boot image: the cache in
the app's data is never executable (`noexec`), so ART falls back to its interpreter and JIT – the first start
takes some seconds longer. Shipping a precompiled boot image in the read-only area would remove that.

### Known limits

* Camera: `camera2` is not there; no run on a device with a camera yet (see "Not checked" under "Camera").

* Installing from the area's sources (`InstallFrom::Archive`) and updating the packages of an area
  (`runtime_update` without a component, or where the area holds the person's programs) need the barrier: on
  Linux they answer `Failure::Network`. On the Ultar kernel (since 2026-12-23) the packages are loaded in the
  loading cell and installed in a second one without any network, so a package's script never reaches the net.
  The check runs against an archive of its own; Ubuntu's own servers were not asked.
* Components are not published: the release (`tools/release/build-apps.sh`,
  `vps/publish-store.sh`) must build them, fill the `[[component]]` entries, sign the catalogue and put
  both files next to it – until then the Store shows no component. The Store's side (above) is built
  and tested without a server or a device; the end to end on a device is still to be done.
* „Android-Apps“ as a two-file component: built and delivered 2026-12-20 (above), but with a failed ART self-test;
  not installed on a device yet. A person who wants Windows programs **and** Android apps needs one component with both (the
  Android runtime built on the area with Wine); the catalogue entry says so with `provides`.
* The catalogue built into the image (`apps/ultar-store/assets/ultar-catalog.toml`) no longer lists
  „Linux programs“, „Windows programs“, „Android apps“ (02.12.2026): they exist only as `[[component]]`
  tables of a signed catalogue. The installation's choices (`apps.install_selection`) name the real
  ids (`foreign.linux-programs` …), so a chosen one is marked once a catalogue offers it. It lists no app
  without a package any more.
* The release key must be in `/etc/ultar/trusted-keys` of the image for a published component (the
  test uses its own key).
* Linux hosts: without a seccomp filter a cell can create a user namespace (all app cells, not only these;
  reported by the end to end). On the Ultar kernel the argument rules of `app` refuse it.
* Windows: a prefix that was made before the template existed (about 1.2 GB) stays as it is; a program with several
  start-menu entries becomes one app (the main one); installers that need the network (web installers) fail without
  the network permission; the installer copy stays as the app's own (repair/reinstall) until removal.
* P3: on the phone a foreign app is removed in Settings (the grid has
  no menu); "Install" of a file the person picks is offered by Files, not by the Store (the Store shows
  the source of its own catalogue entries).

## Verification

### Tests

| Test | Command | Last line |
|---|---|---|
| unit and contract | `cargo test -p ultar-foreign -p ultar-launcher -p ultar-bus -p ultar-busd` | `test result: ok` |
| Linux end to end (root) | `tools/foreign/linux-e2e.sh [OUT]` | `FOREIGN-LINUX-E2E: ALLES OK` |
| area | `TEST_PACKAGE=mousepad tools/foreign/make-linux-runtime.sh OUT` | `LINUX-RUNTIME: OK` |
| Android runtime | `tools/foreign/make-android-runtime.sh AREA OUT` | `ANDROID-RUNTIME: OK` |
| Android end to end (root) | `tools/foreign/android-e2e.sh [OUT]` | `FOREIGN-ANDROID-E2E: ALLES OK` |
| Ultar kernel (QEMU) | `AREA=OUT tools/kern-test/foreign-e2e.sh` | `FOREIGN: ALLES OK` or `FOREIGN: FEHLENDE KERN-FUNKTIONEN: …` |
| kernel features alone (QEMU) | `tools/kern-test/fremd-kern.sh` | `FREMD-KERN: ALLES OK` |
| GTK window (QEMU, picture) | `AREA=OUT tools/kern-test/foreign-gtk-kern.sh` | `FOREIGN-GTK: SHOT …` |
| the component „Linux-Programme“ (root; Linux or the Ultar kernel) | `componenttest --helper ultar-foreign` (example of `ultar-foreign`) | `COMPONENT: ALLES OK` |
| real GTK 4, Qt 6 and X11 programs on the real bridge and compositor (root; part of `linux-e2e.sh`, `EXTRA`) | `ULTAR_LINUX_AREA=OUT/linux cargo test -p ultar-wayland --test programs --test x11` | `LINUX-GTK4`, `LINUX-QT6`, `X11-WINDOW`, `X11-CLIPBOARD`: `ALLES OK` |
| Notepad, its file dialog and every other way Windows programs ask for files (root; part of `windows-e2e.sh`) | `ULTAR_WINE_AREA=OUT/linux cargo test -p ultar-wayland --test wine` | `WINE-WAYLAND`, `WINE-FILES`, `WINE-PICK`: `ALLES OK` |
| a window used at the screen, Ultar kernel (QEMU: typed into, a menu, made smaller and larger, closed) | `HAND=1 AREA=OUT [FILE=<.deb, .msi, .exe>] [X11=1] tools/kern-test/foreign-app-kern.sh` | `FOREIGN-FENSTER: ALLES OK` |
| the attack of `launchtest` as an app from another system (QEMU, OFFEN-PLAN 7.22 a) | `ATTACK=1 AREA=OUT tools/kern-test/foreign-app-kern.sh` | `FOREIGN-ANGRIFF: ALLES OK` |
| an Android app on the Ultar kernel (QEMU; „Android runtime on the Ultar kernel“) | `tools/kern-test/android-kern.sh [OUT]` | `ANDROID-KERN: ALLES OK` |
| through the surfaces a person uses, Ultar kernel (QEMU): a `.deb` opened in Files, declined and confirmed in the system dialog, opened; its page in Settings, a folder allowed, removed | `PARTS=fremd AREA=OUT tools/kern-test/apps-funktion.sh` (in `ci.sh` as `APPS-FUNKTION (fremd)`, with KVM) | `APPS-FUNKTION: ALLES OK` |
| installed programs on a device (root, nobody typing; also a step of the row above): each started, has a window, stays, stopped | `sh tools/foreign/geraet-fremd.sh [app …]` | `GERAET-FREMD: ALLES OK (…)` |
| the way a person gets a program, Ultar kernel (QEMU, picture) | `AREA=OUT tools/kern-test/foreign-app-kern.sh` (in `ci.sh`, `FOREIGN_APP=0` skips; there the area comes as `AREA_TAR` from `vorbau.sh fremdbereich`; without either it builds the area itself, which needs `mmdebstrap` and root – not root, it runs the area build, the copy and `mke2fs` through `sudo -n`; the CI job installs `mmdebstrap`) | `FOREIGN-APP-KERN: ALLES OK` |

The Linux end to end uses the shipped bus policy, the real launcher (in-process, real cells) and the
service binary: callers without a rule and files outside the areas are refused, "cancelled" installs
nothing, mousepad is installed and registered, its cell is checked from inside (own uid, area read-only,
host hidden, no bus, only harmless devices, only `lo`, no capabilities, `NoNewPrivs`, a set-id copy runs as
the app, private `/tmp`), more permissions ask again and network without the barrier refuses the start, a
hostile package (set-id file, `/proc/sys` write, write outside, mount, icon link out, entry pointing out)
stays in the installation cell, and removal leaves the area's package set as before.

Run on 2026-12-10 (Linux, without root): `cargo test --locked -p ultar-foreign` 81 green (library 79,
`android_contacts` 2); `ultar-files` `tests/foreign.rs` 8 (new: `the_menu_of_a_package_just_clicked_offers_install` –
until then the context menu of a package selected by a click kept the selection of the last build and lacked
"Install", "Extract" and "Show contents"); `ultar-settings` `tests/foreign.rs` 7. QEMU on the same day: `fremd-kern.sh` with an image of the kernel at
`main` 66d11fd0 → `FREMD-KERN: ALLES OK` (37 lines `ok`, none `FEHLER`). Not run then: the root end to end
scripts, the area build, `foreign-e2e.sh` and `foreign-app-kern.sh` (install, start and removal on the kernel). The service's handling of the calls has its own tests since 2026-12-21 (`tests/dispatch.rs`). `uapp` (v1, `system/core/ultar-apps`): a policy file that is not
valid TOML or cannot be read counts as strict since 2026-12-10 (`allow_foreign = false`, `wine_isolate = true`;
before, it fell back to the open default); test `policy_and_ids`, red with the old loading. `uapp --allow-foreign`
("admin only") is refused since 2026-12-10 for every caller but root (effective user id 0, as for starting cells in
`ultar-zellen`) before the file is touched; without it only the policy applies. `unique_id` ends at `name-9999` with
an error instead of an `unwrap`. Test `only_root_may_pass_over_the_policy` (red without the check); `cargo test
--locked -p ultar-apps` 5 green (Linux, `main` 1b79a82d).

2026-12-24 (branch `offen/w3-fremd`; Linux, real cells on server1): `tools/foreign/windows-e2e.sh` `FOREIGN-WINDOWS-E2E: ALLES OK`
with the template (Notepad++ 397 MB, 7-Zip 386 MB of data with program; the linked library cannot be written) and
`WINE-WAYLAND: ALLES OK`: Notepad on the real bridge and compositor (window, larger window, typed text, question when closing).
On the Ultar kernel (QEMU/KVM) `cmd`, 7-Zip and the installer of Notepad++ run, without a window: `docs/integration/kern-wine.md`, 2026-12-24.
Before that day no Windows program had a window on a device: Wine's Wayland driver ends without `wp_viewporter`, which the
bridge did not offer, and the end-to-end test showed the windows through X11 only. `tools/foreign/linux-e2e.sh`
`FOREIGN-LINUX-E2E: ALLES OK` with the folders.  `sh tools/foreign/test-wine-prefix.sh` (template
and first start with stand-ins for Wine, CI job "gate"); `cargo test -p ultar-wayland --test files` (the bus and the portal by
hand, saving in place and by renaming, read-only, lost saves, garbage); `cargo test -p ultar-launcher --test handover_cell`
(the channel against the real hand-over). `foreign_e2e.rs` grants "Documents", reads and writes there, finds every other
folder hidden and nothing executable, and takes it back.

### The Ultar kernel (QEMU)

With stage P0 every cell feature is there: mount, pid and network namespaces, the barrier, single-file
binds, read-only binds, remount nosuid/nodev, tmpfs, proc, `pivot_root`, `PR_SET_PDEATHSIG`,
`PR_SET_NO_NEW_PRIVS`, nobody, `cell_chown` in the installation cell (EPERM outside), and Ubuntu 26.04's
own programs (`dpkg-deb`, `apt-get`, glibc, ld.so). Both service cells run; the package fields are read.
For dpkg the integration added to the kernel: rename of an empty directory, `link`/`linkat` as a copy of a
regular file, symbolic links and their rename on a disk by a cell holding `CELL_CHOWN` (only on its own
writable mounts; an app's own links in its data: `zell-chown.md`, "Links of an app"), ext4 `unlink` that removes a link as a link, fast links never freed as block pointers,
`ENOTEMPTY` for `rmdir` of a directory with entries.

The kernel gaps that stopped `apt-get install` of a `.deb` are closed (`foreign-e2e.sh` → `FOREIGN: ALLES OK`
up to `package-install`; `fremd-kern.sh` → `FREMD-KERN: ALLES OK` checks each one alone):

| Gap | Cause | Fix (kernel) |
|---|---|---|
| dpkg: "package metadata contained directory '…/control'" (seen as an empty listing of `dir/`) | `rmdir` of a regular file succeeded, so dpkg took every file for a directory | `rmdir` of a non-directory `ENOTDIR`, `unlink` of a directory `EISDIR`, `unlinkat(AT_REMOVEDIR)`, `rmdir "."` `EINVAL` |
| `dpkg-deb --control`: `Illegal instruction`; perl (debconf): page fault at `0x5555555687c0` | `execve` kept the caller's signal handlers: the new image jumped to the old program's handler address | `execve` resets caught handlers to the default (ignored stay ignored, flags/masks cleared) and drops `clear_child_tid` |
| syscalls 436, 277, 26, 81 | not implemented | `close_range` (with `CLOSE_RANGE_CLOEXEC`), `sync_file_range`, `msync` (file mappings are copies: nothing to write back), `fchdir` (`fdcalls.rs`) |
| apt: "Can not write log (Is /dev/pts mounted?)" | no pseudo-terminals | `/dev/ptmx` and `/dev/pts/N` (`pty.rs`): line discipline (canonical lines, echo, `ICRNL`, `ONLCR`, `^C`/`^\`/`^Z` to the foreground group), termios and window size (`SIGWINCH`), `TIOCGPTN`/`TIOCSPTLCK`/`TIOCGPTPEER`, controlling terminal; at most 256 |

Security of the terminals: the table is global, but a slave opens only for the user that opened its master
(or a holder of `FILE_ADMIN`); `/dev/pts/N` reports that owner and mode 0620. A cell gets terminals through
`ultar_sys::cell::mount_ptys`: on Linux a devpts instance of its own (`newinstance`, `nosuid,noexec`), on the
Ultar kernel binds of `/dev/ptmx` and `/dev/pts` – an app sees the numbers of other terminals but cannot open
them (own uid). The foreign service's cells and the launcher's app cells mount them; the end to end checks that
an app cell sees no device beyond `null zero full random urandom tty ptmx`.

GTK on the Ultar kernel (`tools/kern-test/foreign-gtk-kern.sh`, mousepad with the area as its root behind
ultar-wayland): the window shows (`FOREIGN-GTK: SHOT … colours=453`). GTK's image loader glycin starts its
loaders through `bwrap`, which needs user namespaces (refused inside a cell, on purpose). The area ships
`bubblewrap 99:0.11-ultar1` from `tools/foreign/bwrap-shim.c` instead (pinned like the xdg-utils
replacement): it reads bwrap's options, keeps `--chdir`, `--setenv`/`--unsetenv`/`--clearenv`, `--argv0`,
`--die-with-parent`, `--new-session`, `--block-fd`, `--args` and the seccomp filters it is handed
(`--seccomp`, `--add-seccomp-fd`: put on the program right before it starts, as bwrap does – on Linux
glycin's own syscall filter still holds; a kernel without seccomp, the Ultar kernel, skips them), closes the
descriptors meant for the sandbox (`--file`, `--bind-data`, `--info-fd` …) and runs the program in place.
This weakens nothing: the program
already runs in the app's cell (own uid, read-only area, no bus, no capabilities, `NoNewPrivs`), which is the
sandbox bwrap would have built, and the shim cannot grant more than the cell has.

Known approximations: the byte count of a partial terminal write after `ONLCR` is approximate; record locks (`fcntl`)
have no effect. (File mappings with `MAP_SHARED` were copies until 2026-11-28, see `kern-wine.md`.)

### The way a person gets a program, on the Ultar kernel (`foreign-app-kern.sh`)

`tools/kern-test/foreign-app-kern.sh` boots the Ultar kernel in QEMU with the static binaries and the
area on the data disk (mousepad **not** in it) and runs `foreignapp` (example of `ultar-launcher`): the
bus with the shipped policy, the launcher, a system dialog that answers "authorized" (and counts the
questions), the compositor on the screen (`/run/ultar/ui/compositor.sock`, the app rights file of the
launcher) and the real service `ultar-foreign`. Then:

1. `componenttest` – the component „Linux-Programme“ as below, on this kernel (unpacking cell, owners,
   set-id bits, swap, tidy);
2. **Files** installs `mousepad.deb` through `foreign.install` (the dialog was asked);
3. the launcher has the app: profile `app.foreign`, own uid (≥ 20000), its line in the compositor's
   rights file with `ui.client-header` (one title bar, the app's own);
4. it is started **through the launcher** (`launcher.start`, as from the app grid): its cell runs
   `mousepad` behind `ultar-wayland`; the QEMU driver takes the screenshot (`SHOT=…png`);
5. the stop ends the cell (its cgroup is empty), `foreign.remove` (keep no data) takes it off the
   launcher, the service's list, its data and the area (`usr/bin/mousepad` gone).

The service counts the bytes of the area once (a walk over ~1 GB is slow on a small device) and again
after anything that changes the area.

### Windows: tests

| Test | Command | Last line |
|---|---|---|
| readers, service, launcher | `cargo test -p ultar-foreign -p ultar-launcher -p ultar-bus` | `test result: ok` |
| Windows end to end (root, real cells) | `tools/foreign/windows-e2e.sh [OUT]` | `FOREIGN-WINDOWS-E2E: ALLES OK` |
| the installation from the area's sources behind the barrier (QEMU) | part of `foreign-e2e.sh` (`foreign-quelle.sh` makes a small archive, `foreigntest --sources`; `QUELLEN=0` skips) | `FOREIGN: sources-… ok` |
| Wine on the Ultar kernel (QEMU) | `AREA=OUT DEB= MEM=2700 tools/kern-test/foreign-e2e.sh` | `FOREIGN: windows-programs ok`, `FOREIGN: ALLES OK` (since 2026-12-24, `docs/integration/kern-wine.md`) |

The end to end builds the area with `COMPONENTS=windows` and, for the test only, `TEST_EXTRA="xvfb
x11-apps"` (an X server inside the cell for a screenshot – the real display is the bridge), downloads
Notepad++ 8.7.1 (NSIS) and 7-Zip 24.09 (MSI) from their official pages (SHA-256 printed and pinnable with
`NPP_SHA256`/`SEVENZIP_SHA256`), and checks for each: described from its own data, "cancelled" installs
nothing, confirmed: registered with its own installer, first start installs it in the cell (own uid, only
`lo`, installer read-only, drives only `c:`, `Z:` refused, a host file unreadable through `\\?\unix\`), its
window shows (screenshot with content, `OUT/shots/*.png`), removal through Settings leaves no data, installer
or icon and the area's packages unchanged.

### The Ultar kernel and Wine (QEMU, 28.11.2026)

Superseded: the table below is the finding of 28.11.2026. What the kernel offers now and how far Wine gets is in
`docs/integration/kern-wine.md`; since 2026-12-15 `cmd`, `msiexec` and 32-bit installers run there.

`AREA=<area with COMPONENTS=windows> DEB= tools/kern-test/foreign-e2e.sh` also runs `windows-programs`
(foreigntest: the area as root in a private mount namespace with its own `/proc`, `/tmp` and device nodes –
no cell, since the kernel has no network namespace). Result: `wine --version` runs (`wine-10.0`), the new
prefix does not: `wineboot -i` ends with `err:virtual:virtual_alloc_first_teb wine: failed to map the shared
user data: c0000018` (`STATUS_CONFLICTING_ADDRESSES`), nothing of the prefix is made.

| Missing for Wine | Seen | Why Wine needs it |
|---|---|---|
| `mmap` at a chosen address: hints are ignored (`MAP_FIXED_NOREPLACE` included, the kernel places at its own next address), `MAP_FIXED` only in 4–256 MiB and from 16 TiB | run | Windows' fixed addresses: `KUSER_SHARED_DATA` at `0x7ffe0000`, the reserved low 1 MiB, the lower 4 GiB of 32-bit programs, image bases (`0x140000000`, `0x180000000`) |
| `waitid` (247) | run (`noch nicht umgesetzt: 247`) | waiting for the started `wineserver`/children |
| `arch_prctl(ARCH_SET_GS)` (only `SET_FS`/`GET_FS`) | code | Windows x64 code finds its TEB through `%gs` |
| `sigaltstack` (131) answers 0 and does nothing | code | Wine handles signals (exceptions of Windows code) on its own signal stack |
| 32-bit programs: a user code selector `0x23` (the kernel has 32-bit code at `0x1b`) and `modify_ldt` (154) | code | WoW64 switches to 32-bit code and gives it its `%fs` TEB through an LDT entry |

"code" means read in the kernel's sources and not yet reached by the run (it stops at the first
mapping). Until these exist, Windows programs run on the Linux kernel only (like apps with network without
the barrier of stage P0).

### Android runtime on the Ultar kernel (QEMU)

**ART runs on the Ultar kernel with a capped heap (QEMU, since 2026-12-02):** `FOREIGN: android-art ok`
(QEMU/KVM on .12, `hello.dex`, `dalvikvm -Xms4m -Xmx64m`, JIT on). What changed:

* **Android asks for 4 GB of usable memory** (decision of 2026-12-24, can be changed by the owner; OFFEN-PLAN 3.22). With less
  an app gets the small heap below, and the person is told instead of seeing a window vanish (`src/memory.rs`): the dialogs
  that install the component and an app say it (`foreign.confirm.*.small`), and an app that ended after its runtime had
  printed `java.lang.OutOfMemoryError` gets a notification that names the reason. The launcher sees that line in the
  app's output and ends its reports with `ended memory` instead of `ended` (`ultar-launcher/src/relay.rs`), only for an app
  that ended by itself. On a device with enough memory the notification names the limit of 256 MB. Checked with the
  real service on the real broker (`tests/android_memory.rs`), not with ART.
* `ultar-apk-run` starts ATL with `-X -Xmx64m` when `uname -r` names the Ultar kernel and `/proc/ultar_low_mb` is below
  1024: a machine with less than 4 GiB of usable memory; otherwise ART's usual 256 MiB. It writes the size into the
  app's log. ART reserves its heap twice below 2 GiB plus 64 MiB that never move: in the 252 MiB a small machine has
  there 128 MiB did not fit (`main_mem_map_2` failed), 64 MiB does. **On a machine with less than 4 GiB this stays a
  small heap – large apps will run out of memory there** – also with KPTI, where the kernel leaves a program all of that
  room (`kern-wine.md`, "Room below 4 GiB"): the number the kernel gives stays small there, for Android asks for 4 GiB.
  `fremdtest` reserves what ART reserves (`heap_below_2g`) in all three runs of `fremd-kern.sh` (1 GiB, 6 GiB, 2 GiB with KPTI).
* Kernel, `sys_mprotect` (owner's decision: speed, with rules): a **read-only** mapping of a memory object
  the process made **itself** with `memfd_create` may become executable (a JIT's code heap). Never writable
  and executable at once, never an object that came from another process, never a file, the framebuffer or
  a GPU buffer, never a copy of a `noexec` file; noted in the kernel log once per process
  (`[speicher] … eigener Speicher wird ausführbar (JIT)`). **Not confirmed that ART's JIT takes this way:**
  the line did not appear in the run that passed, and that run also set `HOME` and made `dalvik-cache`
  (the earlier small-heap run had stopped at `create code heap: Permission denied`). Since 2026-12-21 the rule
  has a test of its own in `schutztest` (in `ci.sh`): own memfd mapped read-only becomes `RX` and its code runs,
  `RWX` is `EACCES`, the child that inherited the object gets `EACCES` (QEMU/KVM 2026-12-23, `SCHUTZTEST: ALLES OK`).
* The check's whole run ended before its verdict line (time limit while `package-install` worked on the
  large Android area); every line up to `package-fields` was `ok`.

**An app with a window, in one command** (since 2026-12-24, OFFEN-PLAN 3.1): `tools/kern-test/android-kern.sh [OUT]`
builds what is missing – Linux area, Android runtime from its pinned sources (gitlab.com and github.com, about an hour, 25 GB),
the test app, the kernel – and runs both steps on the Ultar kernel in QEMU: ART's own program in the cell, then an
`.apk` read, confirmed, installed, started and used at the screen (`foreign-fenster.py`). On GitHub:
`gh workflow run android-kern.yml` (by hand only). `STELLVERTRETER=1 LINUX_AREA=<area> ANDROID_SDK=<sdk>` runs everything but
Android itself, for machines that do not reach the sources: a real `.apk`, and in place of the runtime a script that asks the
system for a permission as ATL does and starts the area's GTK 4 editor.

Not run on the Ultar kernel: ATL itself, and so any Android app with a window of its own.

The three notes above are those of the run of 2026-12-02. `docs/OFFEN-PLAN.md` lists ART with the JIT's code
area as running in QEMU (check `android-art`); whether a later run confirmed the JIT's way and reached the
verdict line was not checked for this document. A real app (`.apk` with a window) has not run on the Ultar
kernel; on Linux `tools/foreign/android-e2e.sh` installs and starts test apps.

## Open

- see OFFEN-PLAN 3.1 – Android: a real app on the Ultar kernel.
- see OFFEN-PLAN 2.1a – publishing (components are not published).
- see OFFEN-PLAN 9.6d – the picker for apps of other systems.
- see OFFEN-PLAN 2.18.
- see OFFEN-PLAN 2.19.
- see OFFEN-PLAN 2.20.
- see OFFEN-PLAN 3.22.

## History

- 2026-11-28: Linux programs (P2), Windows programs (P4), Android apps (P5) built; on the Ultar kernel ART did
  not start (missing: `readlink` of `/proc/self/exe` through a proc mounted in the area, `/proc/<pid>/maps`,
  mappings below 4 GB, a program that aborts did not end; these came with kernel stage K2).
- 2026-12-02: two further causes found and closed – no room below 2 GiB for ART's heap (now `-Xmx64m` on the
  Ultar kernel) and the JIT's code heap (`sys_mprotect`: a read-only mapping of the process's own `memfd`
  object may become executable). Since then `FOREIGN: android-art ok`.
- 2026-12-17: G1 (Laborabbild, Store online): the Store's component was „not accepted“ – the walk began with the
  mounted drives and went deep first, a mounted Ubuntu disk used up the 8192 entries before `Downloads`; now in
  the order of the sources, level by level, a limit per source (test `a_full_drive_does_not_hide_the_downloads`).
  Google's Chrome package is built with GNU `ar` (member name `debian-binary/`) and was „not a package“ in
  Files; both spellings count now (`detect.rs`).
- 2026-12-18: G1: the Linux component still left only `linux.new/run` – the copy of the archive in the inbox was
  0600 (`OpenOptions::mode(0o644)` is cut by the service's umask 077), and the unpacking cell's root, not its
  owner, could not open it; copies in the inbox are now set to 0644 (test
  `a_copy_in_the_inbox_is_readable_by_the_cell_whatever_the_umask`).
- 2026-12-24/25 (branch `offen/w4-fremd`): several files at once, any size, the file dialog of Windows programs, the files
  channel of Android apps, X11 programs, the app's name in the Linux area; the attack as an app from another system (7.22 a);
  the window used at the screen and the Android run on the Ultar kernel as one command; the device check of the
  components (2.21 a).
- 2026-12-21 (FN-11, branch `offen/fn11-apps`): own tests of the distribution of calls (`tests/dispatch.rs`, the real
  service behind the real broker without root: `list`, `microphones`, `remove` of an unknown app, `runtime_state`,
  `UnknownMethod`, `BadPayload`, a caller without the right; OFFEN-PLAN 11.17).
