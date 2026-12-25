# ultar-store – the Ultar Store

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (texts and questions that were cut off, branch `offen/w4-verbund`, Linux tests; installing and removing seen on a device) · 2026-12-24 (`store.search` for the helper, branch `offen/w3-helfer`, Linux) · 2026-12-24 (temporary files of the apps in the space dialog 2.6a, branch `offen/w3-verbund`, Linux tests) · 2026-12-23 (cancel in the launcher's part, branch `offen/prod-datei`, Linux tests) · 2026-12-21 (FN-11, branch `offen/fn11-apps`, Linux) / 2026-12-21 · checked against branch `offen/fn2-store` (base `main` 93c369e; free space before a download, the package of a cancelled installation, the service's sweep – Linux 2026-12-21) and `main` 1b79a82d · Evidence: Linux (unit, click, flow and real-bus tests with a launcher double, run 2026-12-10, also with `--features bus,online`; the question before a Store change against the real launcher in `ultar-launcher/tests/store_confirm.rs`, 2026-12-05); published sets on the release server 2026-12-02/03 (`portal-publish.md`); on a device: untested

## Purpose

The Store app (app id `store`, crate `apps/ultar-store`, lib + binary `ultar-store`): shows the signed
catalogue, installs, updates and removes apps through the launcher, offers the runtime components for apps of
other systems, and looks for app updates while its window is closed.
Boards: `design/boards/project/{Store,SurfaceStates,CompactStore,CompactStoreApp}.dc.html`.
Spec: DESKTOP-SPEC §7.2/§7.3 · clicks: docs/ui/CLICKS.md · rules: docs/APP-RULES.md.

## Structure

| Part | Where |
|---|---|
| Catalogue data (apps, permissions in plain words, categories, file types, sources) | `src/catalog.rs` |
| **Signed local catalogue**: `ultar-catalog-v1` = Ed25519 over `sha256(body)`, detached `.sig`, verified against `/etc/ultar/trusted-keys` (same key files as `.uap`); `CatalogSource` trait + file implementation + embedded image catalogue + stick discovery | `src/signature.rs` (strict Ed25519, owner-only key files, signer = verifying key), `src/source.rs` (single capped read: verified bytes = parsed bytes) |
| Search: name/description/file type, Arabic tolerant (`ultar_i18n::normalize_for_search`), ranked; `.xlsx` finds the office component | `src/search.rs` |
| Pure model: areas, app page, back-stack, operations (install/update/remove with progress), no-space flow, offline/error/loading surfaces | `src/state.rs`, `src/action.rs`, `src/update.rs` |
| System backend (bus `launcher.*`, files) + scripted backend for tests | `src/backend.rs`, `src/backend/{install,free}.rs`, `src/scripted.rs` |
| Not enough space: the launcher's list as lines per kind, freeing, the launcher's percent of an installation and how long it may take | `src/space.rs` (feature `bus`), `src/view/states.rs` |
| The Store's own loaded package files: removed after installing, swept at the start, offered when space is short | `src/pkgcache.rs` |
| **Runtime components** („Linux programs“, „Windows programs“, „Android apps“ as add-ons): catalogue `[[component]]` entries shown only when offered for this device; both files fetched into the person's Downloads area (resume, cancel), size and SHA-256 checked against the signed catalogue and the signed small file, then handed to the service `foreign` (`foreign.runtime_update`), which asks the administrator itself; state from `foreign.runtime_state`. Details, tests and what is untested: [ultar-foreign.md](ultar-foreign.md), „The components in the Ultar Store“ | `src/component.rs`, `src/component/{fetch,install,port}.rs`, `src/view/component.rs`; tests `tests/components.rs`, `component_install.rs`, `component_resume.rs`, `component_bus.rs` (feature `bus`) |
| Screens: desktop (Store board), phone (CompactStore/CompactStoreApp), all five SurfaceStates panels, every area page | `src/view/*` |
| Texts: `locales/{ar,en,de}.ftl` (Arabic first; the boards' strings verbatim), brand texts come from `ultar-brand` via `ultar-i18n` | `src/i18n.rs` |
| Window binary (compositor loop + backend worker thread; nothing blocks the UI) | `src/main.rs` (`--features gui`) |
| App manifest + icon | `ultar-app.toml`, `assets/icon.svg` |
| Launcher bus contract + policy + docs | `system/core/ultar-bus/src/messages/launcher.rs`, `rootfs/etc/ultar/bus-policy.toml`, [ultar-launcher.md](ultar-launcher.md) |

### Installation and packages

`store.install` → `launcher.install {package}` is the whole installation: the launcher unpacks the verified
payload into its program tree and the app runs from `/app` in its cell
([ultar-launcher.md](ultar-launcher.md) §6).

* Packages: payload = the app's own directory, `exec = "/app/<binary>"` (`tools/release/build-apps.sh`).
  `tools/release/check-staging.sh` installs and starts every staged package through the launcher code before
  it is published; `ci-release.sh` runs it.
* The Files app's id is `files` everywhere (image, manifest, catalogue).
* Packages of the catalogue of 2026-11-25 name programs under `/usr/lib/ultar/apps/<id>/` and are not startable.
* Package sets and system updates are uploaded, approved and signed through the portal:
  [portal-publish.md](portal-publish.md). `tools/release/pack-upload.sh` makes the ZIP.
* The Store binary is `required-features = ["gui"]`; the library and every test build on any host without bus
  or surface. `tools/check-layers.toml` allows apps to use `platform/ultar-surface`.

### Environment of the binary

| Variable | Meaning |
|---|---|
| `ULTAR_COMPOSITOR_SOCKET` | compositor socket (default `/run/ultar/ui/compositor`) |
| `ULTAR_BUS_SOCKET` | bus socket for `launcher.*` (cell-injected; unset → honest `no-launcher` errors) |
| `ULTAR_STORE_CATALOG` | directory with `ultar-catalog.toml` + `.sig` (stick/folder); unset → the image catalogue |
| `ULTAR_TRUSTED` | trusted-keys directory (default `/etc/ultar/trusted-keys`, same as `upkg`) |
| `ULTAR_STORE_DATA` | the app's data area (error reports) |
| `ULTAR_MEDIA_DIR` | where sticks are looked for (default `$ULTAR_AREAS/removable`: the drives as the cell shows them) |

The online source (`ULTAR_STORE_URL`, `ULTAR_STORE_OFFLINE`, cache): `docs/integration/release.md`, "Store server".

### The device check (`ultar-store --component-check`, since 2026-12-24)

`ultar-store --component-check [--as UID:GID] [component]` looks for runtime components without a window, with the code of
the page (`src/component/check.rs`): what the catalogues offer for this device, size and state, one line each; with a
component's id also fetch, hand-over to `foreign` and the end the service names. `--as` starts it again as the Store's own user, by which the bus
and the service know the Store. It answers no question: the administrator's password stays in the system dialog. Used by
`tools/foreign/geraet-bausteine.sh` ([ultar-foreign.md](ultar-foreign.md), OFFEN-PLAN 2.21 a); test `tests/components.rs`.

### Catalogue format (`ultar-catalog-v1`)

```toml
format_version = 1
generated = "YYYY-MM-DD"

[[app]]
id = "km-office"          # safe directory name (ultar_pkg::valid_id rules)
category = "office"       # store.category.<id> names it
icon = "office"           # IconId name (docs/ui/ICONS.md)
publisher = "KM Code Craft"
source = "ultar"          # ultar | linux | windows | android
version = "1.4.0"         # optional; None → `—` and no update claims
size_download = 123       # optional; None → `—`
file_types = [".docx"]    # searched directly (".xlsx finds Sheets")
requires = ["foreign.linux-programs"]   # ids of other entries (apps or runtime components)
package = "km-office.uap" # file next to the catalogue; the launcher verifies it again
[app.name]    ar = "…" en = "…" de = "…"   # de optional
[app.summary] …
[app.description] …
[[app.permissions]] id = "files"
[app.permissions.reason] ar = "…" en = "…"  # plain words, Arabic first
```

Signature: `<file>.sig` = `"<key-id>\n<base64 ed25519 signature>"` over
`ultar-catalog-v1\n<hex sha256(body)>\n`. Unsigned or unknown-signer
catalogues are refused (`store.error.unsigned` / `store.error.unknown-signer`)
— except the catalogue compiled into the signed system image. Package
signatures are verified **again** by the launcher through `ultar-pkg` at
install time; the catalogue signature never replaces the package gate.

A catalogue may carry `[news]` (`ar`, `en`, optional `de`; `ultar_catalog::Catalog::news`): the words of
whoever published this edition. The Updates page shows it above the list in the person's language. It
comes from the build's description in the portal (`docs/integration/portal-publish.md`).

### App updates while the window is closed (`ultar-store --service`)

The Store's manifest declares a background service (`[service]`, permission `background`).
The launcher starts it once after a sign-in – and right after an installation that brings
one – so nobody has to open the Store to learn about updates.
Since 2026-12-21 (UI-6, board *CompactUpdateNotice*) the notification "App updates available" has three
buttons: "Update" installs the waiting updates without the window (`Watcher::update_now`: the same set as
"Update all" – deliverable, no runtime component – each through `launcher.install` with the catalogue's
permissions, so the launcher verifies the package and asks in the system dialog where an update wants more
rights, as for the window; a running app keeps its version until it ends), then "Apps updated"; what failed is
announced again. "Later" puts the notification away, "Show" opens the Updates page (in front: the shell gives the
window the sign of that press, `shell.sign`). The notification "Apps
updated" keeps "Show" only. The phone shell shows a notification's buttons since then too
(`platform/ultar-mobile`, `notify.invoke`).

- **Check:** first 90 s after the start, then every 30 min and on a changed `updates.*`
  setting or connection; the signed catalogue is loaded at most every 6 h, from the same
  verified, cached source the window uses (`source::from_env`).
- **Notification** (`updates.notify`, default on): "App updates available: N" with the
  button **Show**, which opens the Updates page (`store://updates`). One notification per
  set of updates (`<data>/updates-notified` remembers the set), not one per check. Texts:
  `desk.note.apps.*` in the catalogues of the desktop and the phone shell.
- **Automatic updates** (`updates.auto_apps`, inside `updates.window.*`, `updates.metered`):
  installed through `launcher.install` like a click in the window; afterwards "Apps
  updated: N". **An app that runs is never updated by itself** – it follows when it was
  closed. Nothing happens while the Store window is open (the window does it).
- **Data:** an update replaces the app's program directory only. The app's data area, its
  user id and what the person allowed stay (launcher tests
  `an_update_keeps_the_data_the_user_id_and_the_grants`, `launchtest` step "own program").
  The notification and the Updates page say so.
- **Updating a running app by hand:** the running window keeps the version it was started
  from until it is closed (`ultar-launcher.md`, programs). A second update of the same app
  before that, or a storage that cannot rename a directory, answers
  `store.error.app-running` (launcher error 13).
- **The Store's own update:** the service ends after it; the launcher starts the new
  version (`restart = "always"`).

Logic: `src/watch.rs` (pure, tests `tests/watch.rs`), bus side: `src/service.rs`.

The same service answers the helper's `store.search` (OFFEN-PLAN 5.5a, `src/ask.rs`, contract
`ultar_bus::messages::store`): up to eight apps of the catalogue it has loaded that fit some words, found with the
window's own search, named in the person's language. It loads nothing for a question (`ERROR_NO_CATALOG` until the first
look, about 90 s after the sign-in) and has no call that installs, updates or removes. Bus policy: `app.store` registers
`store`, only `system.agentd` calls `store.search` (`tests/ask_bus.rs`).

## Behaviour and limits

### Clicks (`docs/ui/CLICKS.md`)

Every `store.*` action is implemented and registered `ok` in
`design/conformance/coverage.toml` with impl + test:

`store.area` · `store.search` · `store.search.clear` · `store.open` ·
`store.back` · `store.launch` · `store.install` · `store.retry` · `store.log` ·
`store.offline` · `store.free.item` · `store.free.cancel` · `store.free.go` ·
`store.more`

Actions beyond the boards (needed by DESKTOP-SPEC §7.3, documented here):
`store.update.all`, `store.remove`, `store.remove.confirm`,
`store.remove.cancel`, `store.cancel`, `store.category`, `store.file.install`,
`store.source.use`, `store.storage.open` (app page, only after an installation
that stopped for lack of free space). No click is dead: every clickable node is bound in the
`HitMap`, and `tests/clicks.rs` walks the map.

Behaviour notes:
- **Cards never install directly** (CLICKS `store.open`): the card/row opens
  the app page; Install/Update live there.
- **`store.back`** returns to the list the page was opened from with its query
  intact (same scroll model: the tree is rebuilt from the same state).
- **`store.install`**: Install → primary button turns into the progress ring
  with the running part and its percent as the label ("Downloading… N%", then
  "Installing… N%"; "Preparing…" until the first part begins, `view::running_label`),
  Cancel next to it → afterwards Open + Remove. The app's tile and row show the part with
  its percent in the status pill ("Installing…" while there is no number).
  Nothing extra is asked when the rights are only those shown on the page.
- **`store.remove`** asks first (keep data / delete data / cancel, one below the other: side
  by side they were wider than the question, and Cancel fell out of it); Escape and
  Enter take the safe way out.
- **Texts:** a paragraph breaks into lines (`view::muted`, `view::paragraph`), the summary on a card and
  names take one line and end in "…" (`view::one_line`). `TextSpec` alone cuts without a sign: a text of the
  Store with a size of its own uses one of these three.
- **One operation at a time:** the worker does one command after the other; while an installation, update or
  removal runs, the buttons that would start another one (Install, Update, Update all, a package file's Install,
  Remove) are shown disabled with the reason (`store.app.busy`, on the app page as a line; `Store::busy`,
  `view::bind_operation`), and the model ignores them. Cancel and Open stay.
- **`store.free.go`** frees the selected kinds through the launcher and tries the blocked
  install again; **`store.free.cancel`** cancels and frees nothing. With nothing to free the
  surface shows `store.storage.open` instead of `store.free.go`.
- **`store.log`** writes `store-error-report.txt` into `ULTAR_STORE_DATA` and
  reports the path; a failure is shown, not swallowed.
- **`store.retry`** reloads the catalogue (offline and error surfaces).
- **What the page says of a stick** (since 2026-12-23): "Catalogue signed and trusted" and the button only after the
  signature was checked against the device's keys (`find_sources`); otherwise "Signature check failed" with the reason
  and no button. Before, every folder with a `.sig` file was called trusted (nothing untrusted was ever loaded).
  The open page looks every 2 s whether a drive came or went (`src/sticks.rs`, since 2026-12-23).
- **A failed update** started on the updates page is said there too (since 2026-12-23; before, only on the app's page).
- **`store.offline`** opens Offline sources; `store.source.use` switches the
  active signed catalogue (USB stick / folder).

### Versions and going back (board *StoreVersions*, OFFEN-PLAN 2.13; UI-6, 2026-12-21)

The app page of an installed app asks the launcher for its versions (`Command::History` →
`launcher.history`, `src/backend/versions.rs`) and shows the card "Versions" (`src/view/versions.rs`): each
version once, newest first – installed, kept on this device (button "Go back to <version>", `store.rollback`) or
not kept. The model is `src/versions.rs` (`AppHistory::rows`, `PageAsks`: the questions of the page and the
open app's history; an answer for another page is dropped). "Go back to …" asks first ("Go back to <app>
<version>?", data and settings stay; Escape and Enter cancel); only "Go back" (`store.rollback.confirm`) sends
`launcher.rollback` (`OpKind::Rollback`), with the removal's long timeout: the launcher asks an administrator in
the system dialog every time the Store goes back (`launcher.confirm.rollback`) and returns only to the version it
kept (same signer, key not revoked, manifest checked again). Afterwards the installed list and the history are
read again. **The version the person left is not offered again** (since 2026-12-25): the question says that the app is
updated again only when a newer version comes, and before that the Store offered the left version at once and automatic
updates installed it the next night. `AppHistory::held` reads it from the launcher's history (the last line is a way
back), `Store::update_available` and the background service (`Desk::held`) leave out an update that is not newer. Rights: `launcher.history`, `launcher.rollback` for `app.store` in `rootfs/etc/ultar/bus-policy.toml`
and in `ultar-app.toml`. Not on a device yet.

### Sizes of installed apps

The Store uses the launcher's contract (`system/core/ultar-bus/src/messages/launcher.rs`,
[ultar-launcher.md](ultar-launcher.md)) unchanged. `launcher.list` (`AppStatus`) reports no last use.
   **Size of an installed app:** the Store shows what the launcher measured
   (`AppStatus::size_bytes`, `launcher.list` reply version 2: program and the
   app's own data; [ultar-launcher.md](ultar-launcher.md), "Size of an app"),
   worded as such ("measured, with your data"). Only when the launcher gives
   no number (it does not hold the app's program, or its walk hit a bound) an
   Installed row falls back to the **signed catalogue's `size_installed`** –
   when the catalogue describes exactly the installed version, worded as such
   ("catalogue figure, without your data"); otherwise the dash. The Store
   reads no folder of another app and has no right to. Tests:
   `tests/progress.rs` (precedence, wording), `src/service.rs` (the number is
   passed on).

### Not enough space

Contract and launcher: [ultar-launcher.md](ultar-launcher.md), "Room on the device". `launcher.install`
answers error 15 (`ERROR_NO_SPACE`) when the device
   has no room for the app (asked before unpacking, and when it runs full on the way); the Store
   opens the `NoSpace` surface (board panel 5) for it. The surface asks `launcher.free_items` and
   shows **what the launcher itself can free**, one line per kind with the sum of its items:
   leftovers of unfinished installations (`store.free.item.staging`) and old versions an update
   left (`store.free.item.old-updates`) – never data. The line "Temporary files"
   (`store.free.item.temp`, since 2026-12-24) is the sum of the cache folders of apps that do not run
   (`launcher.cache_items`, emptied with `launcher.cache_free`; `ultar-launcher.md`, "Room on the device");
   a launcher without these calls gives no such line. "Required" is the catalogue's
   `size_installed` plus the launcher's reserve (the dash without a catalogue figure), "Available"
   the launcher's number. "Free the space and continue" asks the launcher again, has exactly its
   items of the chosen kinds freed (`launcher.free`) and tries the installation again. When the
   launcher lists nothing and the Store holds no loaded package – the surface
   says so (`store.free.none`) and offers `store.storage.open` (Settings › Storage) instead of a
   button that frees nothing. Code: `src/space.rs`, `src/backend.rs` (`run_free_space`),
   `src/view/states.rs`; tests `tests/no_space.rs`, `tests/space_bus.rs` (real bus, shipped
   policy, launcher double). **Still open:** the board's three placeholder lines (trash, temporary
   files, old updates) are the model's state until the launcher's answer replaces them (a moment);
   nobody frees the trash from here. When the disk runs full while a package is
   **downloaded**, the app page says so (`store.error.disk-full`) and offers `store.storage.open`,
   as before. **Before a download** (OFFEN-PLAN 2.14, since 2026-12-21) the Store asks the launcher for the free bytes
   (`launcher.free_items`: `available`, `reserve`) when the catalogue entry names `size_installed`
   (`Command::Install.needs`); less than `size_installed` + reserve opens the `NoSpace` surface at once with both
   numbers, and nothing is loaded (`backend/install.rs` `room_before_download`). Without a figure, a launcher or an
   answer nothing is decided there – the launcher's own check stays. The download's own room (the Store's data
   folder) is not asked for; a full disk while loading stays `store.error.disk-full`.

   **The Store's own loaded package files (`src/pkgcache.rs`,
   `src/backend/{install,free}.rs`).** The online source loads a package into
   `<data>/catalog-cache/` before the launcher installs it.
   * After a **successful** installation the package file is removed – only when it lies in that
     folder (a package on a stick or in a folder of the person is not the Store's). After a failure
     it stays for the next try.
   * At the **start of the window** (on the worker, before the first command) `.uap` and `.part`
     files nobody touched for more than a day are removed.
   * **Not enough space** lists them as a line of their own after the launcher's
     (`store.free.item.store-packages`, with the sum of their bytes): every finished package
     except the one the blocked installation waits with, and unfinished downloads only when they
     are older than a day (a fresh `.part` may be a download of the background service that still
     runs). The line needs no launcher; when only it is chosen the launcher is not asked to free.
     The launcher comes first when both are chosen: if it fails, the folder is not touched.
   * Bounds: only regular files directly in the folder with the ending `.uap`/`.part`; a link or a
     sub-folder is neither followed nor removed; the cached catalogue stays; one pass looks at no
     more than 4096 names and takes no longer than 2 s (the rest stays for the next pass).
   * Tests: `src/pkgcache.rs` (age, links, bounds, the waiting package), `tests/install_backend.rs`
     (failure keeps the file, the start sweeps, the line without a launcher), `tests/space_bus.rs`
     (real bus: the line next to the launcher's, freeing, the file goes after the installation),
     `tests/parts.rs` (the line's text ar/en/de).
   * Since 2026-12-21: **Cancel** in the no-space surface (`Command::CancelOp`) removes the package the installation
     waited with at once – only from the Store's own folder (`backend/install.rs` `drop_blocked_package`;
     `tests/space_bus.rs` `a_cancelled_installation_that_waited_for_room_leaves_no_package`, with a file on a "stick"
     that stays). The background service sweeps at its start like the window (`service.rs`; no test of its own: it
     runs only on the bus).

### Install progress

The **download** of a package from the store server reports its percent
   (bytes written / the signed catalogue's `size_download`; once per percent) on the app page's
   button and on the status pill of the app's tile and rows. Without `size_download` no number is
   shown (never a guess). Cancel stops the download at the next block, removes the `.part` file
   and installs nothing. Then the **launcher's part** shows its own percent from the topic
   `launcher.progress` (check of the signature 0–50, unpacking 50–100;
   `src/space.rs::install_followed`, steps of other packages are ignored) – also for a package
   that is already on the device or on a stick. So the number runs twice, and **each part names
   itself**: the backend sends `StoreEvent::Phase` before a part's first number
   (`OpPhase::Download` with the first loaded share, `OpPhase::Unpack` before the launcher's
   part – which also takes the download's number back), and the label is
   `store.progress.loading` ("Downloading… N%") or `store.progress.installing`
   ("Installing… N%") on the app page's button and the pill of tile and row
   (`view::percent_label`; ar/en/de). A part without a number keeps the earlier texts; a runtime
   component's download and unpacking use the same two labels. Tests: `tests/parts.rs`,
   `tests/install_backend.rs`.

   **How long `launcher.install` may take.** The wait follows the work instead of a
   fixed 30 seconds (`space::InstallLimits`): every step of this package on `launcher.progress`
   starts the quiet time (30 s) again, so a large package takes as long as it reports, up to the
   hard limit (30 min). Without the answer and without a step for 30 s – or at the hard limit –
   the Store reports "unreachable" as before. The bus client knows one fixed time per call, so
   the call waits on a thread of its own (`store-install`, ends with the answer or at the hard
   limit) while the Store's worker follows the steps; the window never waits. `ultar-bus` is
   unchanged. Tests on a real bus: `tests/space_bus.rs` (progress outlasts the quiet time,
   silence ends it, endless steps stop at the hard limit). **Open:** a Store that may not follow
   the topic, or a launcher that publishes no steps, keeps the 30 s; the launcher's part cannot be cancelled. Since
   2026-12-21 the launcher reports its last part (moving the program into place, writing the state) every 5 s until
   it answers (`ultar-launcher.md`, "The last step"), so that part no longer looks like silence.

### Other limits

- **Phone chrome is the shell's.** `mobile.status` and `mobile.home` on the
   CompactStore/CompactStoreApp boards belong to the phone shell (like
   `win.*` belongs to the compositor) and stay `missing` in
   `design/conformance/coverage.toml`; every `store.*` action of the four
   boards is `ok`.
- **Account page is informational.** Sign-in and the account services belong
   to Settings (DESKTOP-SPEC §10); the Store page explains that and adds no
   duplicate controls. A future `store.account` bus contract can light it up.
- **System updates are the Updater's.** The Updates page separates system
   from app updates (§7.3) and states that the system slot switch is managed
   by the updater service (`update.*` contract); the Store does not duplicate
   A/B handling. App update history and version rollback (§7.3 "Verlauf,
   Zurückrollen"): the launcher's side is built (2026-12-21, `launcher.history`, `launcher.rollback`, the version
   before kept by the launcher – `ultar-launcher.md`), the Store's side is the card "Versions" (above).
- **Bus rights of `app.store`.** The policy gives `app.store` `launcher.list`, `start`,
   `install`, `uninstall`, `free_items`, `free` and the pseudo method `launcher.store` – **not**
   `launcher.admin` (OFFEN-PLAN 2.11, 2026-12-05). The launcher asks an administrator in the system
   dialog before it installs a new app, an update that wants more than the installed version, or
   removes an app for the Store (`ultar-launcher.md`, "The Store's changes"); a compromised Store
   process can no longer install or remove silently. An update without new rights is not asked about
   (same signer, never lower; otherwise every automatic update would bring a dialog). A "no" comes
   back as error 16 (`BackendError::Declined`, text `store.error.declined`): nothing changed. The Store
   waits for it: `launcher.install` gets `sysdialog::CALL_TIMEOUT_MS` + 10 s without a sign of life
   (`InstallLimits::quiet`, was 30 s), `launcher.uninstall` the same + 30 s (was 30 s). (`log.query`,
   which the Store never calls, was removed earlier.)
- **Search-field caret:** the window loop rebuilds the tree after every
   change and restores the focus to the search field, so typing works; the
   caret restarts at the end of the text (`TextField::set_text` behaviour),
   mid-string editing jumps to the end. A partial-rebuild path (or caret
   restore) is a small follow-up in `main.rs`.
- **Declared permissions are compared with the catalogue entry** (`src/backend/install.rs`,
    `excess_permissions`). The app page lists the permissions of the signed catalogue entry, and the person
    agrees to that list. `Command::Install` carries the entry's permission ids; the launcher's
    `InstallReply.declared` (read from the package manifest) may name none beyond them, granted or not. A
    package that declares more is refused: the launcher has registered it already, so the Store calls
    `launcher.uninstall` (data kept) at once and reports `store.error.permissions-exceed` (ar/en/de) and
    reloads the installed list. A base app the launcher keeps (`ERROR_PROTECTED`) stays installed, and the
    message says so (`store.error.permissions-exceed-kept`). Limits: the comparison happens after the
    launcher's registration, not before (there is a short time in which the package is registered with
    its rights, without being started by the Store); a file the person picks on the Install-file page has
    no catalogue entry and is not compared. `tests/catalogue_rights.rs` keeps the release catalogue
    (`tools/release/catalog/*.toml`) in step with the apps' manifests, so the Store does not refuse its own
    apps (the phone's entry shows `ui.client-header` since 05.12.2026).
- **Package digest (written for the stick/folder source; the online source takes only entries with `sha256`, see `release.md` – not checked again).** The catalogue names the `.uap`
    file but does not pin its sha256; the launcher's own signature check is the
    only guard on the package (it is sufficient against forgery, not against a
    different validly signed version on the stick).
- **Trusted-key override.** `ULTAR_TRUSTED` (tests, dev images) replaces
    `/etc/ultar/trusted-keys`; the cell manager must not pass it to the Store
    in production images.
- An entry of a catalogue that carries no package for it (the image catalogue without a server or a stick)
  shows "Not available from this source yet" instead of an Install button (`MainAction::Unavailable`); the
  "chosen at installation" hint and "update all" only count what the source can deliver.
- A background service of *another* app that runs during its update is renewed by the launcher (ended and started
  with the new version, 2026-12-21, `ultar-launcher.md`); the phone shell shows the update notification but has no
  button for it (`ultar-mobile` drops a notification's actions; no board shows one).
- Nothing of this was looked at on a device.

## Verification

`cargo test -p ultar-store` – no network, no bus, no files outside temp dirs (counts as recorded for the first
version; later files: `tests/progress.rs`, `tests/no_space.rs`, `tests/space_bus.rs`, `tests/install_backend.rs`,
`tests/parts.rs`, `tests/watch.rs`, `tests/catalogue_rights.rs`; the permission comparison: `tests/space_bus.rs`
`a_package_that_declares_more_than_its_catalogue_entry_is_refused_and_removed`, Linux 05.12.2026):

| Target | What |
|---|---|
| lib unit tests (26) | catalogue parse/validate, signature domain binding, sign/verify/tamper, search ranking + Arabic folding, error keys in all three languages, catalog key parity |
| `tests/logic.rs` (13) | the built-in catalogue (9 board components – no runtime component among them –, permissions, requirements), the release's component entries found by file type (`.deb`, `.exe`, `.msi`, `.apk`), search behaviour, surface transitions |
| `tests/transitions.rs` + `transitions2.rs` (18) | every action/event of the model: areas, back, install gating (requirement, package), no-space, free selection, cancel, update-all chain |
| `tests/clicks.rs` (19) | every board `store.*` driven through real pointer/key events on the headless tree |
| `tests/versions.rs` (8, 2026-12-21) | board *StoreVersions*: the card newest first with one way back, the question before anything is sent, cancel, confirm (installed version and history read again), a refused way back; two over a real bus with the launcher double under the shipped policy and the counter-check without the two rules (Linux 2026-12-21) |
| `tests/flow.rs` (8) | full command→backend→event loops: boot, offline boot, install success/refusal, no-space→free→continue, remove with data choice, search flow, log flow |
| `tests/screens.rs` (7) | every page × every state rendered headless in ar+en × dark+light, desktop 1280×800 and phone 360×800; board strings asserted verbatim; no unresolved keys |

Run on 2026-12-10 (Linux): `cargo test --locked -p ultar-store` 178 tests green (176 before; new:
`tests/transitions2.rs` `a_second_operation_never_takes_the_place_of_the_running_one` and `tests/clicks.rs`
`store_install_of_a_second_app_waits_with_its_reason_while_one_runs` – until then a second Install, Update or
Remove while one ran took its place: the first lost its progress, and Cancel on the second page stopped the
first's download). With the bus and the online source: `cargo test --locked -p ultar-store --features bus,online
--lib --test space_bus --test install_backend --test component_bus` 60 + 9 + 7 + 4 green. Since 2026-12-10 the CI
runs them: the step "Store window + launcher backend" of `.github/workflows/ci.yml` calls `cargo test --locked -p
ultar-store --features bus,online` (all targets; locally on `main` 1b79a82d, Linux: 207 tests green, the CI run itself
not yet seen); the revocation of a signing key
is tested in `ultar-catalog` (`sign::tests::revoked_key_is_no_longer_trusted`, run 2026-12-10).

`tools/design-conformance/run.sh` runs the store suites as part of the design
conformance run; `design/conformance/coverage.toml` names the proving test per
action.

`tools/release/check-staging.sh` installs and starts every staged package through the launcher code.

**On a device** (2026-12-24, package 9018, seen by the main session): loading with its percent (15 %), Cancel while
loading (afterwards "Install" again), the sizes (8.3 MB to load, 17.5 MB installed), installing and removing with the
system dialog, the card "Versions" (0.9.0 installed, or removed and not kept). Not seen on a device: the surface "not
enough space" and going back to a kept version.
Four findings of the same run, fixed on 2026-12-24 (Linux): the question before removing ran out of its dialog, the
button said "Loading the store…" while it prepared, a long description ended at the window's edge, card texts ended
without "…". `tests/layout.rs` draws every page, state and question in ar, en and de at 1280, 960 and 360 points with
long texts and audits it (`ultar_ui::audit`: nothing cut; every control inside the window and its question);
counter-check with the views of before: 178 findings, both tests red.
- 2026-12-21 (FN-11, branch `offen/fn11-apps`, Linux): the page of an app that is not installed shows the
  catalogue's download size (`size_download`) when it names no installed size (`tests/flow.rs`
  `the_app_page_shows_the_download_size_of_the_catalogue`; without a size the dash stays). The step of the CI with
  `--features bus,online` is green in run 50672914325 (`main` 8dbafcb, 2026-12-20).

- 2026-12-23 (OFFEN-PLAN 2.6a (3)): "Cancel" during the launcher's part reaches the launcher (`launcher.install_cancel`,
  `space::install_followed`). Before, the window showed the operation as cancelled and the app was installed all the
  same. `tests/space_bus.rs` `a_cancel_during_the_launchers_part_reaches_the_launcher` (Linux).

## Open

- see OFFEN-PLAN 2.6a – Store and launcher.
- see OFFEN-PLAN 2.6b – on the device: a full device (loading with per cent, cancel and sizes were seen on 2026-12-24).
- see OFFEN-PLAN 2.4 – large packages.
- see OFFEN-PLAN 2.13.
- see OFFEN-PLAN 2.14 – the phone shell's button on the update notification.
