# ultar-launcher – every app as its own user in its own cell

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-25 (one person at a time, `src/people/`; branch `offen/w4-personen`, Linux tests) · 2026-12-24 (`launcher.file_used` 11.24 c; branch `offen/w4-ayo`, Linux tests) · 2026-12-24 (peak memory of an installation 2.4; branch `offen/w4-verbund`, Linux tests, QEMU) · 2026-12-24 (further windows of a running app, files channel of foreign cells; branch `offen/w3-fremd`, Linux tests) · 2026-12-24 (cache folders 2.6a, an address for a running app 6.13, turns in `jobs` 6.5a; branch `offen/w3-verbund`, Linux tests; 6.1a QEMU) · 2026-12-23 (`ULTAR_ZONE`, languages of packs, operator lines; branch `offen/prod-apps2`, Linux) · 2026-12-23 (`pick_place`, `install_cancel`, picker frame, branch `offen/prod-datei`, Linux tests) · 2026-12-23 (shared file areas, manifest bus lists, branch `offen/prod-apps`: QEMU/KVM `apps-funktion.sh`, Linux tests) · 2026-12-22 (the file broker `src/places/`, branch `offen/ui10-bereiche`, Linux: `tests/places.rs` and unit tests in the cloud container) · 2026-12-21 · checked against branch `offen/fn2-store` (base `main` 93c369e: version before an update and rollback, the last step of an installation, renewed services – Linux, 2026-12-21; revoked keys on the Ultar kernel; the folder of a received file against 1b79a82d, the rest against 66d11fd0) · Evidence: device (Beelink, image `634cfaa4`, 2026-12-05: `tests/jobs.rs` 10 of 10 one after another, 3 of 10 in parallel; `tests/handover.rs` 10 of 16); QEMU (`tools/kern-test/launcher-e2e.sh`, `LAUNCHER: ALLES OK`; `tools/kern-test/apps-e2e.sh`, all 15 system apps, `APPS: ALLES OK`, TCG, 2026-12-10; revoked keys at installation and start, `APPTEST: WIDERRUF OK`, TCG, 2026-12-11); Linux (the Store's changes, `tests/store_confirm.rs`, 2026-12-05)

## Purpose

The launcher installs, starts and stops apps. Every app runs as its own user in its own cell (namespaces, memory
group, no kernel rights) with exactly the permissions its signed manifest declares, its profile allows and the
person granted. The launcher is also the one service that reaches the person's file areas: it hands single open
files to apps and to the device mesh, runs computing jobs of paired devices in short-lived cells, and can hold the
cell of a program nobody looks at. Rules: `docs/APP-RULES.md` §1.2 / §3; history of the plan: `docs/PLAN.md` §3.7.

## Structure

| Where | What |
|---|---|
| `system/core/ultar-launcher` (lib + bins `ultar-launcher`, `ulaunch`; test helper `ultar-launcher-testapp`; example `launchtest`) | the launcher, in **system core** because it needs the HAL crate `ultar-sys`. Modules: `manifest.rs`, `profile.rs`, `perm.rs`, `store.rs`, `install.rs`, `programs.rs`, `plan.rs`, `spawn.rs`, `cell/`, `instances.rs`, `service.rs`, `handover.rs` (+ `handover/`: `answer.rs`, `pick.rs`, `receive.rs`, `save.rs`, `tests.rs`), `areas.rs`, `jobs.rs`, `sleep/`, `follow.rs`, `size.rs`, `space.rs`, `free.rs`, `progress.rs`, `clean.rs`, `defaults.rs`, `open.rs`, `foreign.rs`, `rightsfile.rs`, `people/` |
| `system/hal/ultar-sys` | module `cell`: `unshare` (namespace flags only), private mounts, tmpfs, read-only/no-exec binds, proc, devtmpfs, `pivot_root`, detach, `send_signal`, `reap_any`; the device nodes a cell may see. `rustix` feature `mount` |
| `system/core/ultar-bus` | contracts `messages::launcher` (calls below, error codes), `launcher_files.rs` (open files), `launcher_space.rs` (room on the device) |
| `system/core/ultar-pkg` | `verify_manifest_bytes` (the **signed** manifest bytes); `permissions` may be the `[permissions]` table of the app rules (packing/signing such manifests failed before) |
| `platform/ultar-compositor` | `app_rights::AppRights`: the launcher's file for app uids (`--app-rights FILE --app-uids FIRST-LAST --app-rights-owner UID`), re-read when it changed at every `Hello` |
| `rootfs/etc/ultar/launcher.toml`, `services/launcher.toml` | configuration; service file (user 805; rights `mount`, `set_id`, `file_admin` (bounded by the id window since SA-8: `id_window_files`, SECURITY-AUDIT V-06), `manage_groups`, `kill_any`, `camera`, each justified; `memory.max = 64M`) |
| `rootfs/etc/ultar/ids.toml`, `bus-policy.toml` | user `launcher = 805`, `[ranges] apps = "20000-49999"`; the rules of `system.launcher` and of its callers |
| `tools/kern-test/launcher-e2e.sh`, `ci.sh` | QEMU run on the Ultar kernel, verdict `LAUNCHER: ALLES OK` |

### What every app gets

| | How | Where |
|---|---|---|
| identity | **id + signer key** (review L-1): store ids are `<publisher>.<app>` with the publisher = name of the store key's file (`acme.ed25519` → `acme.*`, and = the manifest's `publisher` if given), system ids have no publisher part – no store package can name a system app; a known id (installed, or uninstalled with uid/data kept) only goes to a package of the **same signer**, never in a lower version (semver order; `PackageError::{Publisher, Signer, Downgrade}`) | `install.rs` |
| own user and group id | from `uid_first..uid_last` (20000–49999), allocated at installation, **kept for ever** together with the signer: uninstall marks the entry, a reinstall by the same signer gets the same id, the counter only grows – never given to another app | `store.rs` (state file `apps.state` v2 with the signer, atomic, strict parser, fuzzed) |
| own data directory | `<data_root>/<app>`, `0700`, owner = app uid, checked (no link, no foreign owner); removed at uninstall unless `keep_data` | `datadir.rs` |
| own memory group | `<group_root>/apps/<app>`: `memory.max`, `pids.max` from the manifest's `[limits]`, filled and capped by the profile; stage 1 moves itself in before anything else | `plan.rs` (via `ultar_init::groups`) |
| cell | mount + pid namespaces (+ net without the `network` permission, + ipc where the kernel has it); a 1 MiB tmpfs root holding only mount points; `system_view` read-only (nosuid, nodev); data dir at `/data` (rw, **noexec**); private `/tmp` (tmpfs **nosuid,nodev,noexec**, `0700`, owned by the app, size from the profile; every tmpfs of the cell is noexec – review L-2; the Ultar kernel enforces it for `execve` and executable `mmap`, `zelltest`); own `/proc`; `/dev`: only `null zero full random urandom` bound (Linux) or the kernel's device tree (Ultar: raw devices need `raw_device`); `shares` read-only (socket dirs, e.g. the compositor); `pivot_root`, old root detached, root remounted read-only | `cell/view.rs` |
| user database | only a native app granted `network` (Tor in the browser asks who it is): the cell's own `/etc/passwd` and `/etc/group` (`root`, `nobody`, `app` with its ids, mode 0644); jobs and apps from other systems get no `/etc`. Mount points of the cell root are made `0755` whatever the umask (the launcher runs with 077; a 0700 `/etc` hid the files – CI/QEMU 10.12.2026, `apps-e2e.sh` with `APPS_ONLY=browser`, ALLES OK) | `cell/view.rs`, `CellPlan::user_db` |
| identity and rights | `setgroups([])`, gid, uid (read back); `RLIMIT_NPROC` = `pids`, no core dumps, umask 077 (007 for an app with file areas), `no_new_privs`; **all** Ultar kernel rights dropped (profile allows none; read back); Linux: uid ≠ 0 clears capabilities | `cell/stage.rs` |
| permissions | exactly what the signed manifest declares ∩ what the profile may grant ∩ what was granted | `perm.rs`, `profile.rs` |

Profiles (decided by **who signed the package**, never by the app): key in `system_keys` → `app.system` (all
permissions grantable, granted at installation; memory ≤ 4 GiB, pids ≤ 1024); key in `store_keys` →
`app.standard` (only `network`, `background`; nothing granted without the user; memory ≤ 1 GiB, pids ≤ 256).
Kernel rights: none for both (manifest `kernel = [...]` is refused at installation). A manifest that declares
more than its profile allows is refused at installation.

Image keys (20.12.2026, DEMO-1): a release image signs its own system apps with a key made for that build
(`tools/vm/make-vmware.sh`, `/usr/lib/ultar/image-keys`). It counts only for a package lying directly in
`image_apps` (`/usr/lib/ultar/apps`, read-only and covered by the image's verity signature), as `app.system`;
`system_keys` keeps the real system key, the anchor for system apps from the store. Before, the build key replaced
it and the store's system apps (Ultar Office, Store, Settings …) were refused as "signature invalid" on G1
(0.9.9). Store updates of a built-in app are allowed (the build key is not in `system_keys`, L-1); the image's
own older package is then refused at the next start (signer differs), which keeps the newer one.

Enforced permissions: `network` (cell without own network namespace), `background` (the `[service]` program
starts only with it), `ui.shell | ui.input-method | ui.lock-screen | ui.capture | ui.overlay | ui.system-dialog |
ui.client-header`
(compositor, §5). `[permissions] bus`: the apps' bus socket and a bus identity `app.<id>` (§8); `files`: the
user's file areas for system apps (§8).

### Bus API (`ultar_bus::messages::launcher`, service `launcher`)

| Call | Who (shipped policy) | Reply |
|---|---|---|
| `list {}` | shell, admin | reply version 2: `apps: [{app, uid, profile, version, instances: [{role, state, pid, restarts, last_exit}], size_bytes}]` (≤ 256); `size_bytes`: see "Size of an app" |
| `start {app, role: Ui\|Service, activation_token, uri, new_window}` (version 2) | shell, admin | `{state, pid, already, opened}` – single instance per app and role; replies after `READY` (≤ 10 s). Version-1 callers (`StartV1`, no `uri`/`new_window`) get the version-1 reply `{state, pid, already}` |
| `stop {app, role}` | shell, admin | `{state}` – `SIGTERM`, after `stop_grace_ms` `SIGKILL` (ends the cell) |
| `permissions {app}` | shell, admin | `{declared: [{name, granted}], bus, files}` |
| `grant / revoke {app, permission}` | shell, admin | `{granted, stopped}` – revoking stops the app's running instances |
| `install {package}` | admin (+ `launcher.admin`); store (+ `launcher.store`, asks first – "The Store's changes") | `{app, uid, profile, declared}` – verifies the `.uap` signature itself |
| `uninstall {app, keep_data}` | admin (+ `launcher.admin`); store (+ `launcher.store`, asks first) | `{stopped}` |
| `free_items {}` | store (+ `launcher.store`), admin (+ `launcher.admin`) | `{items: [{kind: Staging\|OldVersion, app, bytes}], available, reserve}` (≤ 256) – see "Room on the device" |
| `free {items: [{kind, app}]}` | store (+ `launcher.store`), admin (+ `launcher.admin`) | `{freed, removed}` – exactly the named items |
| `cache_items {}` / `cache_free {apps}` | store (+ `launcher.store`), admin (+ `launcher.admin`) | `{items: [{app, bytes}]}` (≤ 256) / `{freed, removed}` – the cache folders of apps that do not run |
| `history {app}` | whom the policy names (shipped: the Store) | `{entries: [{at, kind: Installed\|Updated\|RolledBack\|Removed, version}], rollback}` (≤ 32, oldest first) – see "The version before an update" |
| `rollback {app}` | admin (+ `launcher.admin`); store (+ `launcher.store`, **always** asks first) | `{app, version}` – back to the kept version before the last update |
| `take_opening {}` · topic `launcher.opening {app}` | app.settings, app.browser | `{uri, activation_token}` – the address that waits for the calling app while it runs, once, at most 30 s old |
| topic `launcher.file_used {app, uri, name, gone}` | system.shell alone hears it | an app got a file of the person's areas ("Files that apps opened" below) |
| `resolve {uri}` | shell, files, admin | `{app: Option<id>}` – the default app for the URI (below); the caller starts it |
| `job_run {job, program, args}` / `job_stop {job}` | mesh (+ `launcher.jobs`) | `{end: Exited\|Killed\|TimedOut\|Stopped, code, output}` / `{stopped}` – a computing job of a paired device in a short-lived cell of its own; an error means it did not run ("Computing jobs" below) |
| `candidates {kind}` | settings, shell, admin | `{apps: [id]}` – the installed apps that declare the kind (≤ 256), the choices of `apps.default.*` |
| `pick`, `picked`, `save_begin` / `save_end`, `file_offer`, `file_offer_arm`, `file_discard`, `file_send`, `file_receive` / `file_keep`, `file_ticket`, `pick_ticket` | see "Handing over one open file" | contract `launcher_files.rs`; who may call and what each descriptor is: [ultar-bus.md](ultar-bus.md) ("Who uses it"), [file-picker.md](file-picker.md) |

States: `Starting Running Stopping Backoff Stopped Crashed Failed`. Ends: `Code(n)`, `Signal(n)`, `Setup(n)`.
Windows are never restarted (a crash is `Crashed`); a `[service]` follows `restart = never|on-failure|always`,
back-off 200 ms·2ⁿ ≤ 30 s; 5 failures **or runs shorter than 10 s** (also with code 0, review L-6) within 60 s
→ `Failed` (until started on request). Errors
`Service(code)`: 1 unknown app, 2 not declared, 3 not grantable, 4 package refused, 5 platform, 6 limit,
7 start failed, 8 shutting down, 9 storage, 10 not granted, 11 invalid, 12 no open (second window, or a URI without `[open] running`, for a
running instance), 13 busy (being uninstalled / cell did not end; `rollback`: the app runs). `rollback` without a
kept version, or with one that no longer fits, is 4 (`launcher.error.no_previous`). `list` shows every app (`MAX_APPS` = the store's 4096, review L-10).

### An address for an app that runs (6.13 b, 2026-12-24, `src/openings.rs`)

An app whose manifest says `[open] running = true` (Settings, the browser) gets an address also while it runs: `start` with a
URI, or with the wish for another window, keeps it, publishes `launcher.opening` with the app's id – never the address – and answers `already`, `opened`;
the app fetches it with `take_opening` (its own identity decides which one), opens the page and brings its window to
the front with the action's token. The browser (2.7) opens a tab for a link; its profile – history, cookies, passwords – belongs
to one process, so it never gets a second one. Without that line the answer stays 12 (cannot open). Tests `tests/opening.rs`,
`ultar-settings/tests/mesh.rs`, `ultar-web/tests/clicks.rs`, `ultar-busd` `policy_launcher_tests.rs`; from another device
`ultar-mesh/tests/real_launcher` (what is handed over opens also in an app that runs there; before, it ended as "failed" at the
sender).

### Files that apps opened (11.24 c, 2026-12-24, `src/handover/used.rs`, `src/openings.rs` `say_used`)

The launcher says on `launcher.file_used` which file an app got: it was started with it, or the person chose it in the
picker to open, to edit or to save into. The shell's "Recent" shows it beside its own openings. The launcher knows place
and name itself, no app reports anything. A document an app saved by name in an area it has itself is said too (since
2026-12-25; found on the device: "Recent" stayed empty): the app shows it to the launcher anyway (`launcher.file_offer`,
"continue on another device"), and it counts where the app may write (`Launcher::writable_places`) – a player that may only
look goes through whole folders on its own. Only an app that opens files by its manifest (`[open] schemes` has `files`)
counts, so an attachment chosen in the browser is no opened file; Files itself, a folder, a file that is not there and a
file on a drive are not said. A new file that "save as" made and that was discarded again is said once more with
`gone`: the shell forgets it. Tests `tests/file_used.rs`, `ultar-busd` `only_the_shell_hears_which_files_are_opened`.

### Compositor rights – a file, not a bus lookup

**File, not a bus lookup.** The compositor already identifies clients by kernel uid (`SO_PEERCRED`) and keeps
per-uid limits; with one uid per app those limits are now per app (N7/K9 closed by construction). For `ui.*`
rights the launcher writes `compositor_rights` (`/run/ultar/launcher/compositor-apps.toml`, `uid = "names"`,
atomic, `0644`, owner 805) after every install/uninstall/grant/revoke; the compositor (`--app-rights … --app-uids
20000-49999 --app-rights-owner 805`) re-reads it when its stamp (dev, inode, size, mtime) changed, at each
`Hello`. Trusted only if a regular file of that owner, not group/other writable, ≤ 256 KiB, every line valid and
every uid in the range – otherwise no app has any right (fail closed). The static rights file wins for its own
uids. Why not a bus lookup: no round trip and no dependency of the compositor on the bus/launcher at every
connect, no failure mode where the compositor waits on a hung launcher; rights change only at grant/revoke,
and a revoke stops the app (a connected client keeps the rights of its `Hello`).

### Bus identity per app

* An app whose
  signed manifest declares `[permissions] bus` gets `app_bus` (`/run/ultar/appbus`, the socket only) bound
  read-only in its cell and `ULTAR_BUS_SOCKET`; the launcher writes `bus_apps` (`/run/ultar/launcher/bus-apps.toml`,
  `uid = "app.<id>"`, `0644`, owner 805) after every install/uninstall/grant/revoke; `ultar-busd --listen-apps
  … --app-map … --app-map-owner 805 --app-uids 20000-49999` names each peer by its kernel uid (`SO_PEERCRED`)
  and re-reads the map when it changed (`ultar-busd/src/apps.rs`: ids outside the range, `system.*`/`app.shared`
  names, a foreign or writable file → nobody). The policy then applies per app id (`app.settings`, `app.files`,
  `app.store`, `app.phone`, `app.km-code-craft.appbuilder`, plus `app.*`); an app without declarations has
  neither the socket nor a line.
* **One place for an app's bus rights** (OFFEN-PLAN 2.7, 2026-12-24): the manifest's `bus` list. Its entries say what
  the app does with a name (`src/busnames.rs`: a call, `fd:` a call with an open file, `hears:`, `tells:`, `offers:`;
  at most 256), and `tools/bus-regeln.py` makes the rules of the system's own apps in `bus-policy.toml` from them
  (section `# >>> Rules of the apps`). A rule somebody wrote by hand for an app with a manifest is taken over with
  `--uebernehmen`. The test `tests/app_manifests.rs` `an_app_may_do_on_the_bus_exactly_what_its_manifest_declares`
  reads both files itself and compares them (2026-12-23: editor, PDF reader, documents and media declared nothing and
  had no bus at all – "Open", "Save as", printing and signing did nothing). An update asks an administrator when its
  list holds more than the installed one; an entry without a kind (manifests before 2026-12-24) covers every use of
  its name. Limit: an app of another publisher gets the rule `app.*` and no rule of its own, whatever it declares.

### Wiring

1. Image: `ultar-launcher`, `ulaunch` in `/usr/bin`; `/etc/ultar/launcher.toml`;
   `/etc/ultar/trusted-keys/system/` with KM Code Craft's key (store keys stay in `/etc/ultar/trusted-keys/`).
2. Installing is one call: `launcher.install {package}` (path readable by 805). The launcher verifies the
   signature, unpacks the payload into its own tree `[paths] programs_root/<id>` (`/data/ultar/programs`;
   only directories and regular files with relative paths, at most 8192 entries and 1 GiB, staged and swapped
   by rename – by copy where the kernel does not move a directory with entries –, the directory before kept
   until the state is written) and registers the app. The app's cell
   sees that directory read-only at `/app`; `exec = "/app/<program>"` names a program of the package, and a
   package without the program it names is refused (`launcher.error.program`). A program outside `/app`
   must lie in a `system_view` directory (apps that are part of the image). `launcher.uninstall` removes the
   program directory. Every native app gets the compositor's socket as `ULTAR_COMPOSITOR`
   (`[paths] compositor_socket`).
3. Shell: `launcher.start{app, Ui, activation_token}` with the compositor token of the click; `list` for the
   app list; permission dialogs → `grant`/`revoke`. Whoever starts something for a person without such a click
   (the helper, the remote control) takes `Start::signed`: the shell gives the token. Without one the app's
   window opens behind the one in use ([ultar-compositor.md](ultar-compositor.md)).
4. Running as user 805 needs the Ultar kernel's rights; on Linux (development) run it as root with
   `--allow-root` (launchtest does that) – the rights list is not enforced on Linux.

Logs: the apps' standard output and error go to the log service's output channel
`/run/ultar/log/launcher-out.sock` as `app-<id>` (`.` → `_`; ids ≤ 28 bytes so the name fits), bounded ring
while the log service is away (`ultar_init::output::Forwarder`); the launcher's own records
(`launcher.started|ended|installed|uninstalled|granted|revoked|refused|platform`) go to
`/run/ultar/log/launcher.sock` as `system.launcher`.

## Behaviour and limits

### How a start works

`ultar-launcher` never confines itself; it executes itself as a helper (no `unsafe`, no `pre_exec`):

1. **stage 1** `--cell …` (outside): blocks `SIGTERM/SIGUSR1/SIGCHLD` first, dies with the launcher
   (`PR_SET_PDEATHSIG`), writes its pid to `apps/<app>/cgroup.procs`, `unshare(NEWNS|NEWPID[|NEWNET][|NEWIPC])`,
   mounts private, starts stage 2, reports `CELL <pid>`, then passes signals on and reports the end
   (`EXIT n` / `SIGNAL n`; stage 2's code `128+n` is read as signal `n`, the shell's convention).
2. **stage 2** `--cell-init …` (pid 1 of the cell, dies with stage 1): builds the view, switches root, takes the
   app's ids, drops rights, then **stays pid 1** (as the app's user, without rights) and starts the app as pid 2:
   a pid 1 gets no default signal actions – an app must (its own `abort()`, `SIGTERM`). After `READY` it
   **closes the status pipe** (review L-9: the app cannot forge an end through its pid 1), passes signals on,
   reaps every child and ends with the app; the kernel ends the rest of the cell.
2a. **Signals** (review L-5): the launcher signals **only stage 1**, its own child, whose number cannot be reused
   before the launcher reaps it – and it reports the end (clearing the number) *before* it reaps. `SIGTERM` →
   stage 1 → stage 2 → app; `SIGUSR1` = end the cell → stage 1 `SIGKILL`s pid 1 (the whole cell). A stop
   escalates after `stop_grace_ms`: `SIGTERM`, then end the cell, then `SIGKILL` stage 1 and empty the memory
   group (`cgroup.kill`, else each member). A start that times out or was stopped meanwhile ends its cell the
   same way (review L-3).
2b. **Launcher restart** (review L-3): at start the launcher empties the memory group `apps/<app>` of every
   known app – cells of a previous run are found by their group, never by a remembered pid; on Linux stage 1
   and the cell already died with the launcher (`PDEATHSIG`). Restarts of services run on a thread of their
   own, so a slow start never holds up the stop steps of other instances.
3. Every failing step ends the stage with its own code before the app ran (`FAIL n`): 110 arguments, 111 group,
   112 namespaces, 113 mounts, 114 root switch, 115 ids, 116 rights, 117 spawn, 118 setup, 127 exec
   (`Exit::Setup(n)` in the contract).

Status pipe: number in `ULTAR_CELL_STATUS_FD`, lines `CELL`, `READY`, `FAIL`, `EXIT`, `SIGNAL` (first end wins;
a stage 1 that ends without a word is a lost helper, `Setup(117)`).
App environment (nothing else of the launcher's): `PATH=/usr/bin:/bin`, `HOME=/data`, `TMPDIR=/tmp`,
`XDG_CACHE_HOME=/data/.cache` (what the app can make again: the app makes the folder, the launcher may empty it
while the app does not run, `src/caches.rs`, `launcher.cache_items`/`cache_free`),
`ULTAR_APP_ID`, `ULTAR_APP_DEVICE_ID` (its per-app id from the installation secret, `src/ident.rs`,
docs/DEVICE-IDENTITY.md §12; left out without a usable secret) and `ULTAR_ACTIVATION_TOKEN` (window role,
first start only); the person's look (`src/look.rs`): `ULTAR_LANG` (`ar`, `en` or the tag of a language pack),
`ULTAR_THEME`, `ULTAR_ACCENT`, `ULTAR_FONT_SIZE`, `ULTAR_DATE_ORDER`, `ULTAR_ZONE` (`datetime.timezone.name`, e.g.
`Europe/Berlin`; read by `ultar_i18n::tz::session_offset`; never `TZ`, so a program that must hide its zone still
does) and `ULTAR_THEME_PACK`. They are those of the moment the app starts.

Platform (detected at start by `--probe`, never assumed; record `launcher.platform`): `ids` (root on Linux,
`set_id` on Ultar), `cell`, `net`, `groups`, file binds, Ultar rights. A missing `ids|cell|groups|net` refuses
the start (`ERROR_PLATFORM`, nothing runs; without ids not even the installation) unless the operator lists it
in `accept_missing` (shipped: empty).

### Installing a package piece by piece

The launcher does not read a package into memory as a whole. `src/install.rs` checks the signature and unpacks
through `ultar_pkg::open_stream_revoked` in pieces of 64 KiB; the largest package is `MAX_PACKAGE` = 1 GiB. The
service's memory group is 64 MiB (`rootfs/etc/ultar/services/launcher.toml`). Peak on Linux: 8.7 MiB for a package
of 72 MiB, the program itself included (`tests/large_package.rs`
`a_package_above_the_memory_group_needs_little_memory`, bound 32 MiB, measured in a process of its own by `VmHWM`).
On the Ultar kernel the group also pays for what the kernel holds of the file being read and written: packages of 80
and of 160 MiB go in with the same peak of 49.3 MiB of the 64, no request refused (QEMU/KVM 2026-12-24, second boot of
`tools/kern-test/launcher-e2e.sh`; the same day before the two kernel changes in `kernel-memory-groups.md`, "Written
files and the group's room", 82 MiB for the larger one – above the limit).

`ultar_pkg::verify*` (`upkg verify`) and, since 2026-12-24, `info` and `install_at` (`upkg install`, `ultar-cloud`)
read in pieces too: `install_at` unpacks like the launcher (only directories and regular files, `PayloadLimits::APP`)
into `data/ultar/apps/.new-<id>` and takes the files over only when the bytes read were the signed ones
(`ultar-pkg/src/place.rs`): a package that is damaged or was changed after its check leaves everything as it was, a
language or font pack keeps its old version, a file is replaced in one step, and a rooted payload never leaves the
root through a link. Peak 5.8 MiB for 64 MiB (`ultar-pkg` `tests/memory.rs`).

**What an app means by a path** (`src/callerpath.rs`, since 2026-12-23). The Store runs in a cell and names a
package as the cell shows it (`/data/…`, `/areas/removable/…`). For a caller that is an installed app in a cell the
launcher turns the name into the place on the host: only the caller's own data, the areas its manifest declares and
the drives; a link on the way, `..` or any other path is `11 invalid`. Until then every installation from the
Store in its cell was refused, because the path does not exist outside.

**The last step.** After the unpacking the launcher moves the program into place and writes its state; it reports
that part as a step of its own on `launcher.progress` (percent 100 again) and repeats it every 5 s until it answers
(`progress.rs` `Report::finishing`), so a follower such as the Store sees that the launcher is still at work (OFFEN-PLAN
2.6a (2); `tests/free_space.rs`, counter-check: without the step the test fails).

**Cancelled by the person** (`launcher.install_cancel { package }`, `src/cancel.rs`, 2026-12-23, OFFEN-PLAN 2.6a (3)):
the installation looks at its mark after the check of the package, after the question to an administrator and after the
unpacking; there nothing has changed yet, what was unpacked is removed, and the waiting `launcher.install` answers
`ERROR_DECLINED`. Once the program is being moved into place it is too late, and `install` answers that the app is
installed. Within one pass over the package nothing stops, so the end of a large package's pass is waited for. Callers:
those who may `install` (`tests/free_space.rs` `a_cancelled_installation_leaves_nothing_…`).

### A publisher's new key (`ultar_pkg::handover`, OFFEN-PLAN 2.7, 2026-12-24)

An app is its id and the key that signed it. The new key of a publisher counts as the same signer only with a hand-over
the **old key signed**, otherwise it is another app (decision of the session of 2026-12-24, the owner may change it).
`upkg-handover <publisher> <old private key file> <new public key file>` prints it; it goes into the image as
`/etc/ultar/trusted-keys/<publisher>.handover` beside the publisher's keys (several changes one after the other; the
launcher follows them up to 32 steps). It makes no key trusted: the new key must be a trusted key of that publisher like
every other, so a stolen old key gains nothing by signing one. It leads in one direction (the old key cannot update the
app again), it counts also when the old key is revoked by now (an app whose signer is revoked starts again with the
update of the new key), and `rollback` over the change needs it too. The app keeps its user id, data and grants. System
apps are not covered: their key changes with the verified image (`install.rs` `may_replace_system`). Tests:
`ultar-pkg` `handover.rs` (3), `tests/review_round2.rs` `a_new_key_takes_over_only_with_a_hand_over_of_the_old_one`,
`tests/rollback.rs` `the_way_back_leads_over_a_key_change_that_was_handed_over`.

### The version before an update (`src/previous.rs`, OFFEN-PLAN 2.13)

- **Kept:** after an update of an app with a program directory (not an app of another system, not the same version
  again) the launcher keeps the version before as `<programs_root>/.prev-<id>/` (`0700`): `record` (`ultar-previous 1`,
  version, profile, signer), `manifest.toml` (the verified manifest it stored), `program/` (the directory moved aside).
  The container is built as `.prevnew-<id>` and renamed into place, so manifest, record and program are always of one
  version. If the app runs, the container is made at the update without `program/`, and the directory the instance
  held moves in when its last instance ended (`programs::drop_old`, at start `programs::recover`); a container that
  never got its program goes at start. The next update replaces it; uninstalling removes it.
- **Back:** `rollback` only to that version, only when the app does not run, only when the kept signer is the installed
  version's signer (full identity; an entry of state format 2 by its short id) or handed over to it, and is not revoked now; the kept manifest
  is parsed and admitted by its profile again and must name the app and the record's version, and every program it
  names must be in `program/`. The swap is that of an installation (`programs::stage_tree`, `Staged::swap`); the app
  keeps its user id, data and – as far as the version before declares them – its grants. The version replaced is not
  kept (it comes back as an ordinary update). For the Store every rollback is asked about
  (`launcher.confirm.rollback`, ar/en/de); `install` refuses every downgrade as before.
- **Room:** the container is an `OldVersion` item of `free_items` / `free` (its bytes added to a held `.old-<id>`);
  freed, there is no way back.
- **History:** `<state_dir>/history/<id>`, one line `<seconds> <kind> <version>` per installation, update, rollback and
  removal, the last 32 (best effort: a history that cannot be written changes nothing else).
- Tests (Linux, 2026-12-21): `tests/rollback.rs` (4: back with data and user id, not while running, once only,
  update while running, freed, revoked key, changed record or manifest), `tests/store_confirm.rs`
  `the_store_goes_back_to_the_version_before_only_after_a_question`, `src/previous.rs` (4).
- Limits: a crash between moving the new program into place and writing the state leaves the state of the version
  before with the new program – as for every update; the container then belongs to the update before. The Store's app
  page shows it as the card "Versions" (`ultar-store.md`).

### Revoked keys (`src/revoked.rs`, B-06)

Before every installation and every start the launcher reads the revoked keys (`ultar_pkg::revoke`,
`server/ultar-signd/SIGNING.md` §5): the image's `<store_keys>/revoked.list` and the signed list in force
`<state_dir>/revoked.list`. First it takes over a newer signed list the Store published
(`<publish_root>/store/ultar-revoked.list` + `.sig`) – only if a system key that is not revoked signed it, its
serial is larger and it keeps every revocation; otherwise the list in force stays. A package signed by a revoked
key is refused (`launcher.error.revoked`), and so is the start (also the automatic restart) of an installed app
whose recorded signer is revoked; apps from other systems have no key and are not affected. A list in force that
no longer verifies refuses every installation and start (`launcher.error.revocation_list`, fail closed). Instances
already running are not stopped. Evidence: Linux, 2026-12-08 – `tests/review_attacks.rs`
`a_revoked_store_key_neither_installs_nor_starts` (a list signed with the store key is ignored; after the signed
list: store package refused, store app does not start, system app starts; an older list does not bring the key
back). Evidence: QEMU (Ultar kernel, TCG on the build container), 2026-12-11 – `tools/kern-test/apps-e2e.sh`
with `APPS_ONLY=terminal`, check `examples/appstest/widerruf.rs` of the driver `examples/appstest.rs` before the apps run: a second system key
signs the probe `widerruf-alt` (installed); a list `ultar-revoked 1`, serial 1, revoking that key and signed with
the run's system key (`ultar_pkg::revoke::list_body` / `sign_list_hex`) is put where the Store publishes it;
then the package `widerruf-neu` of the revoked key is refused (`ERROR_PACKAGE_REFUSED`, not recorded), the same
manifest signed with the system key installs, the launcher's `<state_dir>/revoked.list` verifies with serial 1
and the key, and `launcher.start` of `widerruf-alt` is refused with nothing running; the terminal (system key)
then starts with the list in force: `APPTEST: WIDERRUF OK installation-verweigert widerruf-neu start-verweigert
widerruf-alt liste-uebernommen serial=1 …`, `APPS: ALLES OK (1 apps: terminal)`. The bus carries only the code
4 for every package refusal; the controls around each call (same key accepted before the list, same manifest
accepted with the other key) are what tie the refusal to the revocation. Not run on the device; a store key
(`app.standard`) is revoked only in the Linux test.

### Size of an app and room on the device

**Size of an app** (`AppStatus::size_bytes`, `src/size.rs`; `ListReply` is version 2 –
every reader in the tree was rebuilt with it, a version-1 reader refuses the answer). The launcher
measures an installed app itself: the lengths of the regular files below its program directory
(`<programs_root>/<id>`), its data directory and what it published. Folders are opened relative to
their parent with "no links" (`O_NOFOLLOW`), links are never followed, the walk stays on the file
system it began in. Bounds per app: 20 000 entries, 100 ms, 32 levels; a bound that is hit or a
folder that cannot be read gives `None`, never a part. `None` too where the launcher holds no
program directory for the app (apps of other systems, no `programs_root`). Kept per app: while it
does not run until it is installed, removed or its last instance ended; for a running app and for
a walk without a number 30 s. One `list` measures for at most 150 ms (outside the launcher's lock,
but on the thread that answers requests); what it did not reach is `None` in that answer and
measured by a later one. Tests: `src/size_tests.rs`, `tests/size.rs`, contract
`ultar-bus/src/messages/launcher_tests.rs`. Not covered: the program of a system app in the image
(read-only, not the app's to free), the version before that a running app still holds (`.old-<id>`),
disk blocks instead of file lengths; untested on a device and on the Ultar kernel.

**Room on the device** (contract `ultar-bus/src/messages/launcher_space.rs`, launcher
`src/space.rs`, `src/free.rs`, `src/progress.rs`).

* **No room for an installation – error 15 (`ERROR_NO_SPACE`).** After the signature check and before
  a byte is unpacked, `install` compares the free bytes of the file system that holds
  `programs_root` (`statvfs`, what the launcher's user may write) with what the payload says it
  unpacks to (the length field at the end of its gzip stream, `StreamedPackage::unpacked_hint`; the
  compressed size if that is unreadable) plus a reserve (`install_reserve_mb` in `launcher.toml`,
  default 64). Too little: error 15, nothing unpacked. The figure is a hint and other writers use
  the device meanwhile, so a device that runs full **while** the payload is unpacked
  (`ultar_pkg::PayloadError::NoSpace` for `ENOSPC`/`EDQUOT`), moved in place or recorded gives the
  same error; the staging directory is removed, a version before comes back, nothing is half
  installed. A file system that does not answer `statvfs` does not stop an installation. The error
  carries no numbers (a bus error is a code); `free_items` names what is free and the reserve.
  `ulaunch` says "Not enough free space on the device; nothing was installed." (ar/en/de).
* **`cache_items` / `cache_free {apps}` (2.6a, 2026-12-24, `src/caches.rs`).** Every app hears
  `XDG_CACHE_HOME=/data/.cache`: what it keeps there it can make again. The app makes the folder; the
  launcher names it with its bytes and empties it only while no window and no service of the app runs –
  never anything beside it, never through a link, never on another file system. Calls of their own beside
  `free_items`, so that a Store and a launcher of different versions still understand each other. The
  Store shows their sum as "Temporary files". Tests `tests/caches.rs`, `ultar-store/tests/space_caches.rs`.
* **`free_items` / `free`.** Only what the launcher made itself in its program tree and no longer
  needs: `Staging` = a staging directory `.new-<id>` no installation works on; `OldVersion` = the
  version before an update `.old-<id>`, once no instance of the app runs **and** its current
  program is in place (a `.old-<id>` that is the only copy of a program is not offered – the next
  start puts it back). Never an app's data, a program in use or anything of the person. **Not
  offered, because the launcher has no such thing:** downloaded package files (the launcher reads a
  package where the caller put it; the Store's downloads lie in the Store's own data). An item is a kind and an app id, never a path: the id is
  checked like every app id, the name below `programs_root` is made by the launcher. Trees are
  opened folder by folder with `O_NOFOLLOW` and stay on their file system; a link is removed, never
  followed. `freed` is the sum of the lengths of the regular files removed. Bounds: listing looks
  at ≤ 16 384 entries of the root, lists ≤ 256 items and measures for ≤ 150 ms (an item it did not
  reach has `bytes: None`); `free` takes ≤ 256 items (more, or an invalid id: error 11, nothing
  freed) and removes ≤ 100 000 entries. Installations and these two calls exclude each other
  (`Launcher::programs`). Callers need `launcher.admin` or `launcher.store`, like `uninstall`.
* **Topic `launcher.progress {package, app, percent}`** (not retained): published while `install`
  reads the package – the signature check is percent 0–50, the unpacking 50–100, each by the bytes
  of the package read; at most once per percent and without waiting for the broker. `package` is
  the path the caller named, `app` is empty until the signature was verified. The answer of the
  call says how it ended. The call model is unchanged: `install` is still one call that answers at
  the end.

### The Store's changes (`src/confirm.rs`, OFFEN-PLAN 2.11)

`launcher.admin` is the administrator's tools' alone (`system.admin`, `ulaunch`). The Store holds the
narrower pseudo method `launcher.store`: `install`, `uninstall`, `free_items`, `free`. For a caller
with `launcher.store` and without `launcher.admin` the launcher asks an administrator in the system
dialog (`sysdialog.authenticate`, version 2, bound to the change – see below; the password goes from the
dialog to `auth.verify`) before

* it installs a **new** app or language pack (also one removed earlier with its data kept),
* it installs an **update that wants more** than the installed version (`confirm::widens`: a permission,
  a bus call, a file area or a kernel right more; the network or the local network where it had none;
  a background service where it had none – version, limits and opening details are no rights),
* it **removes** an app or language pack (with or without its data).

An update without new rights goes through without a question: the launcher takes it only from the same
signer and never in a lower version (`may_replace`), and the app keeps no more than it had – a question
for every update of every app (the Store's background service installs updates by itself) would come so
often that people confirm without reading. The package is verified first and stays open while the
question waits, so what is installed is what was asked about; the lock of the program tree is not held
meanwhile. Cancelled, not answered in time (55 s), or no dialog on the bus: error 16 (`ERROR_DECLINED`),
nothing installed or removed; an unknown app or a base app is answered without a question.

**What an app is called** (`src/names.rs`, since 2026-12-24; on a device the questions had named an app by its id alone):
its name first, its id in brackets behind it – “App Builder” (km-code-craft.appbuilder). The name comes from the signed
manifest, for a change of an installed app from the installed one: `[form] names` in the person's language, else in English, Arabic or
any other; an app from another system by its plain name, a language pack by the language's own name; a manifest without any by the
last part of the id. A name proves nothing – two apps may have the same – so the id is always there, and brackets,
quotation marks and invisible characters are taken out of a name (48 characters at most). The package tools write the names
(`tools/release/app-names.py`, `docs/APP-RULES.md` §3); a launcher before this date takes such a manifest too.

The question is bound to the change it asks about (version 2 of `sysdialog.authenticate`):
`Change::subject` makes an `ActionSubject` whose tool is the kind of change and at the same time the text
key (`launcher.confirm.install`, `.update`, `.uninstall`, `.uninstall.keep`, `.rollback`) and whose arguments are the
app's name, its id and the version; the dialog shows the text made from exactly that subject. `confirm::confirms` counts an answer
only when it is "authorised" **and** carries a grant for the digest of this very change, issued after the
question, at most a minute old and not used before (`ultar_bus::messages::sysdialog::grant::Ledger`, the
same check the helper `ultar-agentd` makes); an "authorised" without a fitting grant (an answer of
version 1, a grant for another app, version or kind) changes nothing. The question
waits on a thread of its own (`ultar-launcher-confirm`), at most two at once (more: error 13), so `start`,
`stop` and `list` go on. The texts are the catalog part `ultar-bus-launcher`
(`launcher.confirm.install|update|uninstall|uninstall.keep`, loaded by the desktop and the phone shell);
the dialog names the Store as the one asking. The log keeps `launcher.confirmed` / `launcher.declined`
with the caller, the app and the kind of change.

Version 2 of `sysdialog.authenticate` (bound to the action, subject and grant – a parallel branch)
changes only `confirm::ask`: the subject is made from `confirm::Change`, the grant is checked there.

### Default apps, autostart, downloads clean-up

**Default apps and autostart** (`apps.default.*`, `apps.autostart`; for the Settings wiring,
`docs/integration/settings-wiring.md`). The launcher reads these settings at start (`settings.get`)
and follows `settings.changed` on a bus connection of its own (`src/follow.rs`); without the bus the
schema's defaults stay and no autostart happens. `Kind` (`web mail calendar music video photos
documents`, `ultar_bus::messages::launcher`) names a kind of thing to open; `kind_of_uri` maps a URI
to its kind (the scheme for web/mail/calendar, the extension of a `file`/`files` URI for the four file
kinds). `resolve` takes the app stored for the URI's kind, keeps it only when it is **installed and its
manifest declares the URI's scheme** (`file` and `files` both mean "opens files"), else falls back to
the kind's system default (`browser mail calendar media media images documents`); an invalid setting
value (no app id) falls back too; `None` when no installed app declares the URI. It only resolves –
the caller starts the app with its activation token. `candidates` lists the installed apps whose
manifests declare one of the kind's schemes, which the Settings page offers as the choices of
`apps.default.<kind>`. The launcher also follows `session.state`: when someone signs in it starts each
app of `apps.autostart` (its window, `Ui`) **once** – only installed apps (a start refuses the rest),
nothing again while the session runs, a fresh start after the next sign-in once everyone signed out.
The launcher also follows the downloads clean-up (`storage.clean_downloads`, `.clean_downloads_days`,
`src/clean.rs`): it owns the person's file areas, so it – not the volume service, which handles
untrusted USB file systems and must not reach the areas – removes the person in front's regular files
older than N days in `areas_root/downloads` once a day (only that folder, never through a link, their
id from `account.users`). Bus policy: `system.launcher` gains `settings.get` and the topics
`settings.changed`, `session.state`, `account.users`; `app.files` gains `launcher.resolve`,
`app.settings` gains `launcher.candidates`.

### Opening a URI, revoking, prompts

**Opening a URI** (request of the desktop shell): `uri` is at most 2048 bytes, has no control character (Unicode
`Cc`: NUL, line feed, ESC, DEL, C1 …), starts with a lower-case scheme (RFC 3986 letters) that the manifest lists
in `[open] schemes = [...]` (≤ 16), and only a window (`Ui`) takes one – otherwise `11 invalid`, before anything
starts. A fresh instance gets it **as data** in `ULTAR_OPEN_URI` (never on the command line, never parsed or
followed by the launcher); `opened = true`.

**A running app** (OFFEN-PLAN 2.7). With `[open] multi_window = true` and `extra_process = true` (`files`, `editor`,
`terminal`, `media`; since 2026-12-24 also `doc`, `sheet`, `pdf`, `images`) a URI or `new_window` starts the app's program once more **in its running cell**; the answer says
`already` and `opened`. The launcher writes one line (token and URI) to the standard input of the cell's first process –
its own code, `cell/more.rs`, `stage.rs` –, which starts the program as another child: same user, view, rights, limits,
network and call filter, since it is the confined process itself that starts it. At most 8 further processes; the token
and URI of an earlier window are not passed on; a stop reaches all of them, and the instance ends with the last one. The
new process has the look and language of the first start. The key says that the app shares its data safely between
processes: `editor`, `doc` and `sheet` hold their recovery copies under a lock of their own process (`ultar-office` `slots.rs`; until
2026-12-24 a second workbook or document overwrote the copy of the first), the PDF reader reads its list of recent files anew before
it writes it, `images` keeps nothing. **Memory:** each window is a process with its own copy of everything, so each brings `memory_mb`
of the manifest to the app's group, up to the most of its profile; the room grows with the windows asked for and goes back when the
app has ended. For every other app a URI for a running instance is refused with `12`, and `new_window` reports the running
window (`already = true`, the shell raises it) unless it has `multi_window`, then also `12`.

**Revoke is fail-closed** (review L-4): a revoke first stops the app's instances, then stores; if the compositor's
file cannot be written it is **withdrawn** (absent = no app has a `ui.*` right) and the error reported; a grant
that cannot reach the compositor is taken back. Uninstall ends the cells and **waits** (bounded) until they are
gone before deleting the data (review L-7); no start of that app meanwhile.

Permission prompts are system dialogs of the shell (`Role::SystemDialog`): the shell shows the dialog and calls
`grant`/`revoke`. `ulaunch start` sends version 2 (with the URI given, for checks on the device: `ulaunch start images
files://media-pictures/a.png`) and prints `opened`. Command line: `ulaunch [--bus PATH] [--lang ar|en|de] list | start APP [URI] [--service]
[--token N] | stop APP [--service] | permissions APP | grant APP PERM | revoke APP PERM | install FILE.uap |
uninstall APP [--keep-data]` (messages ar/en/de; exit 0 / 1 refused / 2 usage).

### File areas of system apps

* **File areas – system apps** (`areas.rs`): `home documents downloads media-* desktop trash` of a system app's
  manifest are bound at `/areas/<name>` (rw noexec for `:rw`), `ULTAR_AREAS=/areas`, the app gets the group
  `userfiles` (`ids.toml`), the directories below `areas_root` are `2770` launcher:userfiles. What an app makes there belongs to the
  files group (set-group-id folder) and is `0660`/`2770` (umask 007 in the cell of an app with areas), so every app
  with the area works on it; at its start the launcher opens what older versions left closed (`areas::share`:
  folders and files with one name only, no link followed). Until 2026-12-23 each app's files were `0600`: a note
  the editor saved could not be copied in Files (QEMU, `apps-funktion.sh`). An app's own data stays `0700`. Open: store
  apps (need the user's choice per area). The drives area
  `removable` is the kernel's `/media` at `/areas/removable`: writable for `removable:rw`
  (`areas::drives_writable`, 21.12.2026, OFFEN-PLAN 9.9d; the kernel writes only removable drives,
  `kernel-fat-schreiben.md`), read-only otherwise.

### Handing over one open file (`src/handover.rs`, `src/handover/`)

The launcher reaches the person's file areas; the device mesh and apps without areas do not. The launcher opens
exactly one file and its answer carries the open descriptor – the receiver never gets a path, a folder or a wider
right:

- a file to read: `O_RDONLY`, a regular file of one of the person's areas, every folder on the way opened one name
  at a time without following a link;
- a file to edit: the same, `O_RDWR` – only for the file the person chose to edit;
- a file to send: opened the moment the person chose it and kept under a ticket that the sending service redeems
  once – no service names a place;
- a file to write: always one the launcher just made (`O_CREAT | O_EXCL`), write-only. A received file is a hidden
  part file in the downloads until its sender says it is whole; then it gets a free name – nothing is ever replaced –
  in the folder the person chose for received files (`folder` of `file_receive`, checked with `inbox_folders`,
  opened again one name at a time without following a link) or, when that folder is not there, in the downloads
  (`tests/handover.rs` `a_received_file_lies_in_the_folder_the_person_chose`, Linux, 2026-12-10).
- saving: `save_begin` gives a new hidden copy beside a file the person chose for the caller, `save_end` moves it
  onto the file – whole or not at all.

The choice itself is a Files window (`pick`, `pick_ticket`, `pick_place`, answered through `picked`) that the
compositor frames as the system's (`src/picker_frame.rs` writes `app-pickers.toml`). Contracts, callers and rules:
[file-picker.md](file-picker.md), [ultar-bus.md](ultar-bus.md), [ultar-mesh.md](ultar-mesh.md) ("Files through the
launcher"). The shared client helper is `platform/ultar-pick`.

### The file broker: separated areas and shares (`src/places/`, OFFEN-PLAN 9.5, decision B34)

The launcher is the one service with rights over the apps' user ids (`id_window`), so the file broker
("Dateivermittler" of `docs/DATEIEN-EXPLORER-PLAN.md`) lives here and not in a second service with the same
rights. Contract: `ultar_bus::messages::launcher` (`launcher_places.rs`). Nothing of another user id is ever bound
into a running cell; the broker gives out one listing or one open descriptor at a time, never a path or a folder.

| Call | Who (shipped policy, pseudo method) | What |
|---|---|---|
| `place_areas {}` | Files (`launcher.places`) | `{areas: [{app, kind: linux\|windows\|android\|app}], all_seconds}` – every installed Store app and app from another system; system apps are no separated area |
| `place_list {app, folders, all}` | Files (`launcher.places`) | `{items: [{name, kind, size, modified}]}` (≤ 5000, sorted) |
| `place_open {app, folders, name, all}` | Files (`launcher.places`) | `{name, size}` + one `O_RDONLY` descriptor (`pass_fd`) of a regular file |
| `place_unlock {}` / `place_lock {}` | Files (`launcher.places`) | `{seconds}` – "show all data": the system dialog asks an administrator (`launcher.confirm.places_all`, a grant for exactly that subject, as for the Store's changes); open for that caller for 600 s, or ended |
| `share_add {place, target}` | Files (`launcher.places` + `launcher.choice`) | `{id}` – `place` a `files://` file or folder of the person's areas (not the trash, not a drive), `target` `app:<id>` or `mesh:<device>`; a folder for an app from another system asks an administrator first (`launcher.confirm.share_folder`) |
| `share_list {}` / `share_remove {id}` | Files (`launcher.places`) | `{shares: [{id, place, folder, target, since}]}` / `{removed}` |
| `peer_list {device, path}` / `peer_ticket {device, path}` | the mesh (`launcher.files`) | what is shared with that device (the shared items by their shown names, below a shared folder its items) / a ticket for one shared file, redeemed with `file_send` |

Rules, each checked per access (`places/walk.rs`): the app's data directory is opened below `data_root` without
following a link and must belong to the app's user id (`core.owner`, the launcher's own id where ids cannot be
switched); every folder on the way and every listed or opened item must belong to that id too – an item of
another owner is neither listed nor opened; names are plain (no `/`, not `.`/`..`), at most 32 folders deep; without
`all` no hidden name is listed or walked through; a link is listed as a link and never followed or opened; a file
is opened `O_NONBLOCK` and must be a regular file. Each access is logged (`launcher.place.list`, `.open`, `.all`,
`.share`, `.unshare`, `.peer_list`, `.peer_open`: caller, area, all, given – never a file's name).

A share for an app is a **read-only copy** in `Freigegeben/` of the app's data (`places/copy.rs`): made with
`O_EXCL`/`mkdirat` below a folder opened without following a link, hidden items and links left out, at most 1000
files, 16 levels and 1 GiB (what does not fit is left out), files `0400`, folders `0500`, given to the app's id;
ending the share removes the copy at once (`places/shares.rs`). The table of shares is kept in
`state_dir/shares` (one line per share, written atomically, `0600`; a line that does not read is dropped). A share
for a paired device copies nothing: that device's mesh asks with `peer_list`/`peer_ticket` and gets only what is
shared with exactly its id. Read-and-write shares are not offered: a copy cannot write back, and binding the
person's folder into a running cell is what B34 rules out.

### One person at a time (`src/people/`, OFFEN-PLAN 1.6, decision record `architecture/adr-personen.md`)

`areas_root` and `data_root` hold the files and the app data of the **person in front**; everybody else's lie in
`[paths] people_root` (`/data/ultar/people/<uid>/{areas,appdata,grants,shares}`, `0700` of the launcher). Without
`people_root` nobody is told apart (tests, development).

| Call (`messages/launcher_people.rs`) | Who | What |
|---|---|---|
| `person_front {user, uid, owner}` → `Done · AppsRun · Unknown · Failed` | `system.sessiond` (pseudo method `launcher.session`) | ends what still runs, puts this person's entries in place, then lets apps start |
| `person_end {}` → `{ended, left}` | `system.sessiond` | every app gets `SIGTERM` and its usual time, then its cell and memory group are ended; no app starts any more |
| `person_none {}` → `Done · Unknown` | `system.sessiond` | this device has no account at all (the account service and the credential store both say so: a phone set up without one): nobody could sign in, so apps start without; `Unknown` once somebody signed in here |
| `person_remove {uid, name, data, heir}` → `Done · InFront · Failed` | `system.accountd` (`launcher.people`) | deletes the person's folder, or hands the files (never the app data) to the administrator `heir`: documents, folder "Files of <name>" |
| topic `launcher.person_wanted` | `system.sessiond` hears it | the launcher came back on the bus and asks who is in front |

* **Gate.** While nobody is in front, `start` answers error 17 (`ERROR_NOBODY`, `ulaunch`: "Nobody is signed in; no app
  starts without a person") and every call that opens, lists or names a file (`file_*`, `save_*`, `place_*`, `share_*`,
  `peer_*`, `cache_*`, `pick*`, `take_opening`) is refused the same way – whoever asks, root's `ulaunch` included, and from
  the first start of a new installation on (until 2026-12-25 apps started there before the first sign-in: found on the
  device). A mere lock changes nothing: the person is signed in, their apps go on and new ones start. A computing job of
  the mesh (`job_run`) is no app of anybody: it sees no area and no data and runs without a person.
* **Exchange** by `rename` of the entries, written down step by step in `people_root/state` (`journal.rs`: `front A` →
  `out A B` → `in B` → `front B`). `Launcher::open` finishes or takes back an interrupted one before anything else
  touches the folders. Files change hands only when a *different* person signs in.
* **With the person** change: the rights of the apps (`grants`: a person who never gave a right has what an installation
  gives), the shares, sizes, the time of the last clean-up. Forgotten when the person leaves: tickets and open files of
  the hand-over, waiting choices, addresses, picker frames, "show all data". An administrator's answer that comes after
  the change of persons counts for nobody (`era`).
* **Uninstalling** an app removes its data and rights in everybody's folder (`keep_data` keeps them everywhere).
* **Autostart and clean-up** wait until the settings in effect are the person's own (`settings.person`, said by the
  settings service after its last `settings.changed`).

### Computing jobs of the device mesh (`src/jobs.rs`)

`launcher.job_run` runs a program of the jobs folder (`[jobs] programs`) with a caller's arguments in a
cell built by the same two stages as an app's (`CellPlan`, `spawn`), with less in it: always a network
namespace of its own, the system view and the folder (read-only, `/app`), no area, no share, an empty
data directory it cannot enter, a user per place outside the apps' range (`uid_first` + place), every
kernel right dropped, memory group `cells/job-<place>` (`memory.max`, `pids.max`), a private `/tmp`.
`Feature::{Ids, Cell, Groups, Net}` are required strictly. The call answers when the group is empty
(time limit `seconds`, then the cell is ended); the standard output comes back (≤ 16 KiB), the error
output is dropped. A request is checked and given its place on the bus thread and runs on a thread of
its own (`ultar-launcher-job`; at most `max_running` ≤ 16). `shutdown` ends every job's cell; `open`
ends the cells of a previous run by their groups. Errors: 2 no `[jobs]` / not a program of the folder,
5 platform, 6 no free place, 7 cell not built, 8 shutting down, 11 invalid name or arguments, 13 the
group of the place does not empty. What the mesh does with it and what is not proven:
`ultar-mesh.md`, "Jobs in a cell".

Why a job did not start is in the records, not in the answer: `launcher.probe_failed` (`step`
`probe_start` with `errno`, or `probe_answer` with the helper's exit `code`) when the probe helper gave
no answer at the launcher's start – the kernel was not asked then, and every start that needs a cell
is refused with 5 (`Platform(cell)`); `launcher.job_ended` with `end = not-run` carries `step`
(`helper_start`/`watcher_start` with `errno`, `helper_lost`, or the stage's word: `cell_group`,
`cell_namespaces`, `cell_mounts`, `cell_root`, `cell_identity`, `cell_rights`, …). The stages do not
pass their `errno` on yet (the status line carries the step only).

### Background services and updates of running apps

- **Start:** once after a sign-in (`session.state`) the launcher starts the `[service]` of
  every installed app that declares one and holds `background`
  (`Launcher::sign_in_due`); after `launcher.install` it starts the service of that app when
  someone is signed in (`Launcher::service_due`). A system app holds `background` from its
  installation, a store app only once the person allowed it.
- **Update while the app runs:** the cell of a running instance holds the program
  directory, so it is renamed to `.old-<id>` (never copied away) and stays until the app's
  last instance ended (`programs::drop_old`, also cleaned at the next start of the
  launcher). The next start runs the new version. A further update while `.old-<id>` is
  still held, or where the directory cannot be renamed (`EXDEV`), is refused with `Busy`
  (13): a running app never loses its files.
- **Update and data:** `install` over an installed app keeps its data directory, its user
  id and its grants as far as still declared (`granted_after`).
- **The service of an updated app** (OFFEN-PLAN 2.14): when `launcher.install` updated an app whose service runs,
  the service is asked to end and started again at once with the installed version (`Launcher::renew_service`, the
  instance's `renew` mark; also with `restart = "never"`), except the caller's own app (the Store's service ends by
  itself after its own update). Before, it kept the version before until it ended. `tests/service_update.rs`.

### Light sleep (`src/sleep/`, decision record `architecture/adr-wecken-und-ruhe.md` §5)

The launcher can hold the cell of a program that is not looked at and let it go on when it is needed
(kernel: `cgroup.freeze`, `cgroup.events`, `ultar.wake`, event `ultar-group` – `kernel/ultar-kern/src/groups/freeze.rs`).

- **Switch:** `[sleep] enabled = false` in `/etc/ultar/launcher.toml` is what is shipped; `grace_s` (30, 5–3600)
  and `max_wakes_per_minute` (6, 1–60) are checked, unknown keys refuse the file, no table means off. Switched
  on by the owner after the test on the device.
- **Who:** only the window (role `ui`) of an app of profile `app.foreign` – the program the decision record
  names. System apps, store apps and every background service (`[service]`, permission `background`) are never
  held. Only an instance in state `Running` whose app is not being removed.
- **When (`sleep/decide.rs`, no files, no clock):** the cell must be *armed* – it showed a window and that window
  went away; a program that never showed one (still starting, started for the background) is left alone. Then
  `grace_s` without a window and without a hold (sound stream, transfer), and it is held. It goes on at once
  with: a window shown · a hold that begins · a request to the app (`launcher.start`/open of the running app,
  `stop`, the hard end, uninstall, revoke, shutdown – always **before** the request is passed on) · data on one
  of its connections. A request and a shown window disarm it again.
- **Throttle:** more than `max_wakes_per_minute` wake-ups by data within 60 s and the cell stays **awake** until
  its window was shown and went away again (`launcher.sleep.throttled` in the log). Awake costs power; held it
  would lose the call or message the data announces. A download therefore ends in "awake", never in a stall.
- **Files (`sleep/group.rs`):** only `<group of the instance>/cgroup.freeze|cgroup.events|ultar.wake` – the
  directory the launcher made for the start (`apps/<app>/ui`), never a path from a request or an event; files
  are opened, never created. A group without all three (Linux: no `ultar.wake`) is never held. A write that
  fails switches the sleep of that cell off for the run (`launcher.sleep.off`), the app sees nothing. A group
  a run before left held is let go at **every** start, also with the switch off; an instance that ends while
  held leaves its group free.
- **Wake by data:** a thread reads the kernel's device events (`ultar_sys::uevent`; `change`, subsystem
  `ultar-group`, `GROUP=<path>`) and sleeps until one arrives; the path only finds the instance among the
  launcher's own, and its own `ultar.wake` must say `1`. Where the event socket cannot be opened the timer
  looks at `ultar.wake` of the cells that sleep once a second. The grace time ends on the launcher's timer
  (`timer.rs`), nothing waits in a short loop.
- **The two reports (`src/sleep/reports.rs`, taken in `follow.rs`):** both are retained
  topics that carry the **whole** set of launcher app ids (`ultar_bus::messages::app_set`: sorted, each once,
  at most 64 ids of at most 64 bytes), sent only when the set changes. Only `system.launcher` may subscribe
  (`bus-policy.toml`, `ultar-busd` `policy_tests`): which app is looked at or plays is no other program's
  business. With the switch off (as shipped) the launcher does not even subscribe.
  1. `shell.windows { apps }` (`Seen::Windows`) – the apps with at least one window that is not minimised.
     Sender: the shell (`system.shell`; desktop `ports/bus.rs::shown_apps` + `app/desktop/link.rs`, phone
     `program/bus_map.rs::shown_apps`), from the compositor's window list (`WindowsChanged`), the window's app
     id mapped to the launcher's (`org.ultar.files` → `files`; an app from another system has its launcher id
     as app id – the Wayland bridge takes it from `ULTAR_APP_ID`). A window on another workspace counts as
     shown. The shell keeps the topic by hand (`ultar_bus::Kept`): sent on change and again to a restarted broker.
  2. `audio.streams { apps }` (`Seen::Sound`) – the apps with an open stream at the sound server, playing or
     recording. Sender: `ultar-audiod` (`engine/holders.rs`, `streams.rs`). An app with a socket of its own is
     named by that socket's app; an app from another system shares the socket `app.foreign`, and is named by its
     **own** launcher id: the kernel's peer user id of the connection, looked up in `launcher.list` (which the
     sound server asks for anyway). A system service is not named; a user id the launcher does not list names
     nobody.
  3. **The safe side:** no cell sleeps unless **both** reports were heard on the present broker connection.
     Without a valid `shell.windows` nothing sleeps; without a valid `audio.streams` every app counts as
     holding sound. `Launcher::sleep_forget` (every cell wakes, both must be heard again) runs when: the
     connection to the broker is lost or a new one (a restarted broker forgot what it retained), a report is no
     checked set or cannot be read, messages were lost, the follow loop ends. After a forget an app sleeps again
     only once its window was shown and went away again.
  4. **A sender that is gone (2026-12-24):** both topics end with their sender (`Topic::WITH_SENDER`,
     `ultar-bus.md`): when the shell or the sound server loses its connection the broker drops the value and tells the
     launcher (`BusError::SenderGone`). The launcher forgets that one report (`Launcher::sleep_lost`): without the
     windows every cell wakes and nothing sleeps until the new shell has said its set; without the streams every app
     counts as holding sound. On the phone only "home" minimises: an app left by opening another one still counts as
     shown and stays awake.
  5. `Seen::Transfer` (not required for sleeping): a promise of the network service that a transfer may finish
     (decision record §4) – nobody delivers it. An upload does not need it since 2026-12-24: a full connection that takes
     data again wakes the app (kernel, `groups/freeze.rs`), and so does an alarm of the program of 60 s or more.
- **Told to the settings (2026-12-24):** `launcher.rests` (`messages/launcher_sleep.rs`) answers whether the light sleep
  is on and, for each running app from another system, whether it is awake, asleep or throttled (kept awake because data
  woke it too often) and how often data or its own alarm woke it since its start. Only `app.settings` may call it. Contract for the page
  that shows it (OFFEN-PLAN 3.2 c).
- **A notification of an Android app** carries the button `open_app` ("Open"); the shell opens the app as a tap on its icon
  does, which wakes the cell, and tells the sender (`ultar-foreign.md`).
- **Before switching on:** `tools/kern-test/geraet-schlaf.sh` on the device compares power, wake-ups and processor time of
  the same apps awake and held (OFFEN-PLAN 3.2 f); power needs `/proc/ultar/energie` (root only; Meteor, Arrow and Lunar Lake).
- **Not built:** apps of the store (a held client of the broker and of the compositor was never tried).

### Limits

* **Processor time on the Ultar kernel** (2026-12-24): the background service of an app has `cpu.weight` 30 beside the 100 of
  its window, a computing job 50; no app has a `cpu.max`. (Corrected 2026-12-21: single-file binds exist on the Ultar kernel since stage
  P0 – the probe bit `PROBE_FILE_BIND` gives every cell a private `/dev` of single binds, `plan::dev_mode`; apps from
  other systems require it, QEMU 2026-12-15 `foreign-e2e.sh`. The whole `devtmpfs` is only the fallback of a kernel
  without them.) System call filter: on the Ultar kernel every app in a cell runs under the profile `app` since
  2026-12-05 (stage 2 sets it last in `confine`, `--syscalls app`; refused calls are `EPERM`;
  `kernel-isolation.md` "System call filter"; QEMU: `launcher-e2e.sh`, the test app reports `syscalls=app`).
  Apps outside a cell, the install cells of foreign packages (`jobs.rs`) and Linux hosts have none
  (OFFEN-PLAN 7.13).
* Linux without a cgroup2 memory controller (this machine): memory limit not testable here (refused unless
  `groups` accepted); `RLIMIT_NPROC` bounds processes per app uid there. The memory attack runs in QEMU only.
* `noexec` on the Ultar kernel is checked by `zelltest` (`zelltest-zelle.c` `cell_noexec`: no `execve`, no executable
  mapping, not through a bind) and `schutztest` (`mprotect` of a copy); an app's own try from `/data` runs on Linux only.
* Without a pid namespace (`accept_missing cell`, development only) ending a cell kills the app but not processes
  the app started.
* Key change without a hand-over (the old key is lost): the app of the new key is another app; an app id stays bound
  to its signer, also after uninstall.
* A stop in the instant while stage 2 starts the app (its signals briefly unblocked) is ignored by pid 1; the
  stop escalation then ends the cell.
* Exit codes 129–192 of an app read as signals (`128+n`, like a shell).
* A URI or second window for a running app with neither `extra_process` nor `running` is error `12` (the phone, the camera,
  drives, tasks, the manual, the remote view, the Store, the App Builder).
* Bus requests are answered one at a time (a start waits ≤ 10 s for its cell).
* Only `kind = "native"`; compat kinds (deb/exe/apk) keep their own runners (`cell.*` profiles not done).
* No per-app CPU weight, IO, GPU limits; `[limits] cpu` is accepted, not applied. Holding apps that are not
  looked at: built for the windows of apps from other systems, off as shipped (its two reports are
  delivered) – see "Light sleep" below.
* `ultar-pkg::install_at` (used by `uapp` and `ultar-cloud`, not by the launcher or the Store) still extracts
  native payloads to `/` (legacy). The Store's way is `launcher.install` only, which never writes outside
  `programs_root`.
* A system app updated from the Store has a higher version than its registration package in the image: the
  image's `app-<id>` registration step is then refused as a downgrade at every start (logged, harmless).
* The shell, lock screen, keyboard as own users with lines in the static rights file: not part of this work.
* CLI texts are tables in `src/msg.rs` (like `uinit`), not `locales/*.ftl`.
* No cache folder per app (`src/free.rs`); between the last step on `launcher.progress` and the answer of `install`
  the launcher reports nothing.

## Verification

Tests in the tree (not run again on 2026-12-05):

* unit (`src/**`): app ids, manifest (every rule's breach, sizes, fixed-seed fuzz 6000 inputs), profiles, permissions,
  store (round trip, 17 damaged files, fuzz 2000), uid allocation, data dirs (links, modes), atomic writes,
  config (shipped file fails closed; app range reserved in `ids.toml`, no fixed id in it, compositor uses the same
  range and owner), plan/status-line round trips, restart policy (back-off, crash loop) with injected time,
  rights file, platform decoding, error codes, messages ar/en/de.
* process (`tests/process.rs`, real helper and app processes): single instance, stop → `SIGTERM` reaches the app
  (`Signal(15)`), output to the log channel as `app-good` with token and identity (root: uid 20000, `cwd=/data`,
  read-only root, no rights), crash `Signal(6)`, exit code, service restart → `Failed` after 4 restarts,
  `background` needed, ids stable across reinstall/restart and never reused, data removed/kept, package checks
  (signature, profile, limits, kernel rights, not native, legacy manifest), grants → compositor file, revoke stops
  the app, fail closed (no ids / no group tree / tree without limit files).
* cell (`tests/cell.rs`, root): **malicious app** – other app's data (also via `..`), `kill` of the other app,
  `setuid(0)`, Ultar rights, `unshare`, `mount`, writes to `/usr` and `/`, a root `0600` socket in a shared dir
  and one outside the view, the host's loopback, fork bomb (stops at 14 of 64 with `pids = 16`) – all blocked,
  the victim runs on, its secret unchanged, limits in the group; network only with the permission.
* the Store's changes (`tests/store_confirm.rs`, `src/confirm.rs`): a stand-in system dialog; a new app,
  an update with a bus call more and a removal are asked about, a no leaves version and data as they were,
  a yes installs/removes; an update without new rights and the administrator's installation are not asked
  about; an unknown app is answered without a question. Linux, 2026-12-05.
* bus (`tests/bus.rs`): `ulaunch` as administrator and as shell; the shell cannot install/uninstall even with a
  policy line for `launcher.install` (no `launcher.admin`); a version-1 `start` is still answered; a version-2
  `start` with an undeclared URI is `11`.
* people (`tests/people.rs`, real cells as root; `tests/people_bus.rs`; `tests/people_kill.rs`; unit tests in
  `src/people/`): what one person's app wrote into its data and the documents is not there for the next and there again
  for the first, over a restart too; what lay there before belongs to the first administrator; rights and shares per
  person; removal for everybody; `SIGKILL` before each of the 14 changes on the disk and a crash at every step of the
  repair leave one person's things whole; before the first sign-in nothing starts, whoever asks, except on a device
  without any account. Linux, 2026-12-25; counter-checks in the decision record.
* opening (`tests/opening.rs`): the URI reaches a fresh app as `ULTAR_OPEN_URI` verbatim (quotes, `$(…)` stay
  data); undeclared/upper-case scheme, line feed, ESC, NUL, DEL, C1, empty, no scheme, 2049+ bytes, for a
  service, for an app without `[open]` – all `invalid` and nothing started; exactly 2048 bytes pass; running app:
  URI → `12`, `new_window` without `multi_window` → `already`, with it → `12`.
* compositor: `app_rights` (owner, mode, range, refused lines, change detection, static table wins), command line.
* space (`tests/free_space.rs`, `src/space.rs`, `src/progress.rs`, `src/programs.rs`, `ultar-pkg/tests/stream.rs`):
  no room → error 15 and nothing installed; only leftovers listed; only the named item removed, links not
  followed, a running app's version kept; a caller without `launcher.admin` refused. Not tested: `ENOSPC` inside
  the launcher's own run, `EDQUOT`.
* large packages (`tests/large_package.rs`, 5 tests; `a_package_above_64_mib_installs` with 72 MiB is `#[ignore]`
  and was run by hand).
* open files (`tests/handover.rs` 11 and `tests/handover_apps.rs` 7, shared setup `tests/handover_world/`; until 2026-12-05 one file with 16 tests) and jobs (`tests/jobs.rs`, 10 tests; `src/jobs_tests.rs`).
* light sleep: `src/sleep/tests.rs` (decision, files against a directory that looks like a group, configuration,
  the event's form) and `src/sleep/wired_tests.rs` (a launcher without processes: reports, timer turn, event,
  start/stop/hard end/shutdown/end of a held cell, who may sleep). The reports: `src/sleep/reports_tests.rs`
  (real broker, stand-ins for shell and sound server, the follow loop: reports reach the decision; nothing sleeps
  without `shell.windows`, nothing without `audio.streams`; lost broker and a list that is no set forget
  everything), `ultar-bus` (`app_set`, both messages, `Kept` in `tests/reconnect.rs`), `ultar-desktop`
  `tests/e2e_windows.rs` (real compositor and shell: open, focus, minimise, show, close), `ultar-audiod`
  `engine_streams_tests.rs` and `tests/streams_process.rs` (real process and bus). **Not tested:** on the Ultar kernel with a
  real cell (does stage 1 in the held group pass a signal on after the release, may user 805 open the event
  socket, how the Wayland bridge and the compositor take a held client), battery effect.
* Ultar kernel in QEMU (`tools/kern-test/launcher-e2e.sh`, via `ultar-init` with the shipped logd, bus and
  launcher definitions, `--groups`): `LAUNCHER: ALLES OK`; a step of `tools/kern-test/ci.sh`.
  The launcher runs as user 805 with its rights; app `good` reports `uid=20000 gid=20000 pid=2 rights=0 cwd=/data
  root_readonly=true token=5`; the malicious app's 17 attacks blocked (forks stopped at 13 with `pids.max=16`,
  memory hog ended by the kernel: `[mem] oom-end … group=/apps/evil reason=group-limit`; since 12.12.2026 also
  another app's environment and memory, the processes it can see, the person's files and autostart, and a
  service on the host's loopback – the same list `tools/angriffstest` runs as an ordinary program on Ubuntu;
  network namespaces are required as shipped, no longer accepted as missing); `apps/evil` has
  `memory.max=67108864 pids.max=16`; stop → `Signal(15)`; reinstall gets uid 20000 back, a new app 20003; every
  service exits 0 at shutdown.
* Every system app of the image through the launcher onto the screen, Ultar kernel in QEMU
  (`tools/kern-test/apps-e2e.sh`, driver `examples/appstest.rs`, host `tools/kern-test/apps-qemu.py`; own CI job
  `apps-kern`, in `ci.sh` as `APPS_E2E`): `ultar-init` with the shipped logd, bus, seat, compositor (without
  `--start-locked-in`: no lock screen in this run) and launcher definitions, `/run/ultar` as shipped; the 15
  manifests of `tools/vm/system-apps.sh` (the ones `make-vmware.sh` installs; programs in `/bin`) signed with a
  system key and installed over the bus (uids 20000–20014, `app.system`), then each started with
  `launcher.start` (role ui) as the shell does for a tile. Judged on the QEMU screen: a window whose changed box
  covers at least 10 % of the screen, with content (≥ 12 colours, ≥ 400 edges of text and symbols, not black,
  not another app's picture), still there 15 s later; the instance still running with the same process when it
  is stopped. 2026-12-10, TCG on the build container: `APPS: ALLES OK (15 apps …)`, every window after 3–5 s,
  no refused system call. Counter-probe: Disks with an unknown argument → `APPTEST: BEENDET disks
  state=crashed code=2`, its usage line from the log service, `APPS: FEHLER disks`. Not part of the run: the
  apps' own services (settingsd, volumed, mediad, camerad, screend, calld …) – the windows show their
  "service not running"/empty states; the shell's tile click itself (the gate `tools/vm/vmware-input-e2e.sh`
  clicks five of the apps and, since 2026-12-10 in its run `usb`, opens the other ten from the start surface's
  search – `vmware.md`, OFFEN-PLAN 11.18; green in CI since 2026-12-11, run 48672240331). Since 2026-12-11 the
  driver first checks the revoked keys (section "Revoked keys"; `APPTEST: WIDERRUF OK …`, required by the
  script).
* The apps used as a person uses them, same image and services plus the settings and the task service and an ext4
  data disk (`tools/kern-test/apps-funktion.sh`, host `apps-funktion.py`, driver `appstest --konsole`, probe
  `examples/appsprobe.rs`; in `ci.sh` after `apps-e2e.sh`): emulated USB keyboard and tablet, the screen read with
  tesseract, every claim checked in the files and processes from outside the cell. Parts: `funktion` (each app's
  work), `kaputt` (damaged files), `voll` (partition full while saving and copying), `absturz` (SIGSEGV and SIGKILL:
  no process, mount, group or window left, the app starts again), `speicher` (at rest, and 50 × open and close),
  `neustart` (second start over the same disk), `rechte` (each app's manifest with the probe as its program:
  areas, foreign places, network, bus calls, processes, user – against manifest and policy). Not in this run: WebKit's
  engine (the image has the reader engine only: no downloads), drives, camera, telephony, the mesh, a Store catalogue.
* Device (Beelink, image `634cfaa4`, 2026-12-05): `tests/jobs.rs` 10 of 10 with `--test-threads=1`, 3 of 10 in
  parallel (`StartFailed` / `Platform(Groups)`: the tests' launchers took each other's `cells/job-0` away on the
  machine's one tree; since 2026-12-24 they take turns there, and
  `two_jobs_run_at_once_each_in_a_cell_of_its_own` runs two cells of one launcher); `tests/handover.rs` 10 of 16 – two real findings (a
  second save refused; another inode after saving), four tests fail only because `symlink()` in `/tmp` gives
  `EPERM` there.
* The two findings (6.1a), Ultar kernel in QEMU, 2026-12-24: `fstat` answered by the name a file was opened under, so
  after `rename` a descriptor showed another file's inode and the launcher refused the second save. Static
  `handover_apps` on the kernel before the change: `an_app_saves_through_the_launcher_…` and
  `saving_into_a_file_handed_over_…` red as on the device; with `ofile/gone.rs` both green. The tests that need a
  link (6 of `handover`, 1 of `handover_apps`) break off there as „NICHT GEPRÜFT“ (`EPERM` in `/tmp`).

## Open

- see OFFEN-PLAN 6.1a – the corrected kernel has not run `tests/handover_apps.rs` on the device.
- see OFFEN-PLAN 6.1b and 3.13 – link checks did not run on the device (`symlink()` in `/tmp` gives `EPERM`).
- see OFFEN-PLAN 6.5a – `tests/jobs.rs` in parallel on the device with the turns (Linux: green).
- see OFFEN-PLAN 2.4 – large packages: peak memory on the device under `memory.max = 64M`
  (`tools/kern-test/geraet-paket.sh`, part of the device phase `geraet`).
- see OFFEN-PLAN 2.6b – store paths, the cache folders and the question untested on the device.
- see OFFEN-PLAN 3.2 – light sleep is shipped switched off; what is missing before it is switched on.
- see OFFEN-PLAN 9.2 – `launcher.pick`: Store apps, Ultar Office, the device.
- see OFFEN-PLAN 6.1c, 6.5b – launcher and mesh together as real services.
- see OFFEN-PLAN 2.7.
- see OFFEN-PLAN P3.4 – apps of a key revoked while they run keep running until they end.

## History

- First version against `ce287d2`: closed the compositor findings N7/K9 (all apps shared one uid); review rounds
  L-1 … L-10 are marked in the text.
- 2026-12-03: size of an app, room on the device, `launcher.progress`.
- 2026-12-04: computing jobs; the two reports for light sleep; network namespace and `PR_SET_PDEATHSIG` on the
  Ultar kernel (`docs/integration/zell-netz.md`).
- 2026-12-05: open files against tickets, `pick` for four apps, `save_begin` / `save_end`; packages are checked and
  unpacked piece by piece (before: whole in memory, 256 MiB).
- 2026-12-05: the Store's changes (OFFEN-PLAN 2.11): `launcher.store` instead of `launcher.admin`, the question in
  the system dialog before a new app, an update with new rights and a removal (`src/confirm.rs`, error 16).
- 2026-12-21: version before an update and `rollback`/`history` (2.13), the last step of an installation reported
  (2.6a), the service of an updated app renewed (2.14), single-file binds on the Ultar kernel corrected (2.7).
- 2026-12-12: the malicious test app tries six more things (another app's environment and memory, the processes it
  sees, the person's files, an autostart entry, the host's loopback); `launchtest` requires network namespaces as
  shipped. Found with it: the kernel reported a refused non-blocking `connect` in `poll` as writable only, so
  `connect_timeout` read it as connected (kernel fix `socket::error_hangup`, `docs/integration/kernel-tcp.md`).
