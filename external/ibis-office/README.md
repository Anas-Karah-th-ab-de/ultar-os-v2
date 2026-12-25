# Ultar Office (external/ibis-office)

The office suite of the desktop edition: **ibisOffice** by ibis inc. (https://github.com/ibisjp/ibis-office), built from the
pinned upstream commit (`upstream.env`) with the patch files in `patches/`. It is a foreign engine like `external/servo-host`,
not an Ultar app (docs/referenz/APP-REGELN.md §13): own UI toolkit (GPUI), dynamically linked, runs in a cell.

Since 2026-12-17 it is part of the desktop image (`tools/vm/make-vmware.sh OFFICE_STAGING`, signed with the system
key and installed at every start like the system apps) and replaces the small apps doc and sheet there; the phone
keeps `apps/ultar-doc`, `apps/ultar-sheet` (`apps/ultar-office`: static, no GPU needed); `udoc` stays the helper's
tool for documents. The PDF reader stays on both (ibisOffice opens no PDF).

## Licence and name

- ibisOffice is AGPL-3.0-only with an additional term (AGPL §7(b), upstream `NOTICE`, `docs/TRADEMARK.md`): a derivative
  shows **"Powered by ibisOffice"** with the link in its About screen, bears its own product name and keeps the copyright
  notices. Our patch changes the product name only; the attribution and the notices stay.
- Our changes are the patch files here; they are published with this repository and offered wherever the binary is.
- Without the attribution the product needs upstream's commercial licence (`COMMERCIAL-LICENSE.md`).

## What the patch changes (`patches/0001-distributor-build.patch`)

| Change | Why (claude/IBIS-OFFICE-PRUEFUNG.md) |
|---|---|
| `IBIS_DIST_NAME`: product name in menus and texts | TRADEMARK: a derivative bears its own name |
| `IBIS_DIST_OFFLINE`: no update check, no font download, `IMAGE(address)` shows #BLOCKED! | S1, S2, S4 |
| `IBIS_DIST_MIRROR` with `patches/forks/gpui-pre` (layout direction) and `gpui-component` (submenu arrow): right-to-left windows while the words are Arabic | Arabic is read from the right |
| `IBIS_DIST_MENU_SYMBOLS`: a symbol before each name of the menu bar, no access letter in parentheses after Arabic words (`ملف`, not `ملف(F)`); Alt+letter still works | the menus as an Arabic office shows them |
| offline build: Help and Settings have no update, update-log or font-download entries; the start page does not show the request for reports with a link to upstream's issues; the logo in the menu row is the mark's letters alone | cannot be opened without network; readable at 22 px |
| an archive may expand to 2 GiB at most | S3 |
| `url` 2.5.9 | S6 (RUSTSEC-2026-0592) |

## Build

    external/ibis-office/build.sh /var/tmp/ultar-office      # on a build server, never on the VPS

Needs a stable Rust newer than 1.97.0 (`RUST_TOOLCHAIN=1.98.1`), clang and pkg-config. The result,
`src/target/release/ibisOffice`, needs four libraries only: the C library, its maths library, its loader and
`libgcc_s`.

The runtime it is started with is built from upstream sources by `tools/ultar-paketbau`
(`pakete/grafik-laufzeit`: C library, loader, Vulkan loader; `pakete/buero-laufzeit`: Mesa's software Vulkan
driver). `libgcc_s` is the compiler's own runtime library and comes, like the compiler, from the build machine.

## Where it is built

`tools/release/office-teile.sh <laufzeit|office|env> <work> <out>` makes the parts outside the workspace: the runtime
(`ultar-paketbau`, as root), its licence texts from the pinned archives (`<out>/pkg/lizenzen`), and ibisOffice
(`build.sh`, upstream's licence texts beside it in `<out>/src`); `env` prints the variables below. The delivery runs it
in its job `office` with a cache (docs/archiv/integration/delivery.md); `tools/release/build-release.sh` needs it for a
desktop release. `build.sh` brings the lock file's entries of our linked-in crates up to the workspace's version
(they move with every release; until 2026-12-17 the build stopped at `cargo fetch --locked`).

## The store package (`host/`, `pick/`)

`tools/release/build-apps.sh` packs it when `ULTAR_OFFICE_BIN` names the built program (`host/prepare-payload.sh`;
`ULTAR_OFFICE_RUNTIME` names the two runtime packages, their licence texts lie next to them in `lizenzen`):

| In the package | What |
|---|---|
| `/app/ultar-office-suite` | the starter (`exec`): turns the launcher's `files://` address (`ULTAR_OPEN_URI`) into a path below the areas, starts the program through the package's loader; refuses anything that is not such an address – then it ends with its own code and posts a notification that says why (`desk.office-suite.error.*`, catalogs of `platform/ultar-desktop`); without a bus only the line on standard error is left |
| `/app/ultar-office-pick` | the file window ("Open", "Save as"), an `ultar-ui` program limited to the granted areas |
| `/app/ultar-office-agent` | the helper's door (`office.*` on the bus, see "Helper") |
| `/app/assets/libexec/ibisOffice` | the office suite |
| `/app/assets/runtime/lib`, `icd/lvp.json` | loader, C library, Vulkan loader, Mesa's software driver – everything the program loads; nothing outside `/app` is used |
| `/app/assets/licenses` | upstream's licence texts, the runtime's, and where the source is |

The cell: no network (`network = "none"`, and the build never asks for it), the person's areas, no graphics device –
the program draws on the processor (lavapipe) and hands the finished picture to the compositor.

`pruefung/nachweis.sh <work dir>` proves a built package on a builder: every library comes from the package, the
windows at a compositor through the starter, the file window, the helper's door with the real program, `IMAGE()`
makes no connection, and `tools/release/check-staging.sh` (install and start through the launcher's code).
`host/tests/real_office.rs` (the helper's door with the real program) is ignored by a plain `cargo test` – it says
"ignored" and why, not "ok"; it runs with `-- --include-ignored` and `ULTAR_OFFICE_BIN`, `ULTAR_OFFICE_DOC` set, and
fails when they are missing. `nachweis.sh` runs it that way and wants "1 passed".

## How it is shown and drawn

- **Windows:** `patches/forks/gpui-pre-linux` adds a client of the Ultar compositor to upstream's GPUI fork
  (`src/linux/ultar`): it speaks the compositor's own protocol through `platform/ultar-surface` (copied into the
  build tree), without Wayland, X11 or the bridge of the foreign apps; upstream's Wayland and X11 code is not
  compiled. It is chosen when the launcher's `ULTAR_COMPOSITOR` is set. A frame is drawn into a texture and handed
  over as a pixel buffer.
- **Pointer:** the shape GPUI asks for (text, hand, resize …) is passed to the compositor (`SetCursorShape`)
  where the launcher says it knows the request (`ULTAR_POINTER_SHAPES`).
- **File dialogs:** the fork starts `/app/ultar-office-pick` and takes the path it prints.
- **Drawing:** Vulkan in software, Mesa built by `tools/ultar-paketbau`.
- **Linked in from this repository:** `ultar-surface`, `ultar-hal-gfx`, `ultar-hal`, `ultar-profile`. They become part
  of an AGPL-3.0 program: wherever the binary is offered, their source is offered under terms the AGPL accepts.

## Continue on another device (OFFEN-PLAN 6.4)

The program itself tells nobody what it shows. Two of our programs beside it do, without a change to it
(`ultar_pick::opened`):

- the starter, for the document a start opens (`host/src/main.rs`, before the office takes the process over);
- the file window, for the document the person opens or names to save (`pick/src/shown.rs`).

Each tells the device mesh the name and the address (`mesh.set_activity`) and offers the file to the launcher
(`launcher.file_offer`; "Save as" names the place, the office makes the file). Nobody hears when the office closes a
document: the mesh believes the word only of a window whose title names the file (`docs/archiv/integration/ultar-mesh.md`,
"The window in front decides"). What goes is the file as it was last saved – unsaved changes and the place in the
document stay here. A document the person took from a place the office does not have (a copy for reading only) is not
offered. In the other direction a document of the phone's `doc` or `sheet` opens here in the office at its beginning.

## Known limits

- Drawing is in software: an app's cell has no graphics device. Large documents scroll slower than with a GPU.
- Arabic: the words are Arabic (`i18n/ar`, 10 661 lines) and the windows run from right to left
  (`IBIS_DIST_MIRROR`, `patches/forks/gpui-pre`: menus, toolbars, panels, status bar; a document's own view, the
  rulers, the sheet's tabs, the zoom slider and text fields keep their direction). Checked on pictures of the windows and
  menus, the settings dialog and the side panes (`pruefung/tour.sh`); dragging (splitters) was not tried.
  German words (`i18n/de`) the same way, laid out from the left. They follow the system's rules for texts
  (`docs/ENTWICKLUNG.md`: „du“, „Verwalter“), checked by `pick/tests/texts.rs`.
- Links in a document are not opened (the app has no network and starts no other app): the address is put on the
  clipboard and a notification says so.
- On the Ultar kernel it runs in QEMU (`tools/kern-test/office-kern.sh`: the program answers, the window with a
  document is on the screen); not yet run on a device (Beelink).
- The package ships Arabic and Latin fonts; other scripts (e.g. Japanese) need fonts of the system.

## Helper

The local helper (`ultar-agentd`) reads the person's documents through this app and changes them after the person
confirmed in the system dialog (`docs/archiv/integration/ultar-agentd.md`, Nachtrag 03.12.2026). Nothing has to be set up:
the app's package brings the door with it.

- `host/src/agent_main.rs` → `ultar-office-agent`, the manifest's `[service]` program. It connects to the bus as
  `app.office-suite`, offers the service `office` (`ultar_bus::messages::office`: `office.tools`, `office.describe`,
  `office.read`, `office.change`) and handles one call at a time. Only the helper may call it (bus policy).
- One call is one run of `/app/assets/libexec/ibisOffice --mcp [--read-only] --allow-dir <area>…` (`ULTAR_OFFICE_PROGRAM`
  names another program; one `--allow-dir` per real sub-folder of `$ULTAR_AREAS`). The arguments are a list, never a
  shell line; `office.read` always runs with `--read-only`; `--http` is never used. The run ends after at most 60 s
  (the program is killed), an answer line is read up to 1 MiB, a result is at most 256 KiB.
- **Not the one-shot `--call`.** ibisOffice 0.8.10 keeps no document between runs, and its document tools take the
  `document_id` that `app_open_document` gave in the same run (`docs/mcp.md` of the upstream says so). So the door talks
  to the program's own server on standard input and output, one JSON line per message: open the document at `place`,
  run the tool, and - for `office.change` - save over the same file (`app_save_document`, `overwrite: true`), then close
  the input. `place`, and a tool's own `path` argument, are `files://<area>/<path>` addresses (`path_of`); any other
  path is refused.
- It does not stay (`restart = "never"`): the helper asks the launcher to start it when a call finds nobody; after
  120 s without a call it gives its name back and ends. The launcher knows `[service] start = "on-call"` (no start
  with the session); the package does not set it yet, so that a system from before 04.12.2026 still installs it.
- `office.describe` (since 2026-12-25, `host/src/describe.rs`) answers with what the program says of its own tools
  (`tools/list`): whether a tool changes, whether it needs a document, and the JSON Schema of its arguments without
  `document_id`. That run gets no `--allow-dir`, so it reaches no file; the list is asked once and kept. The helper checks a
  call against it before the person is asked.
- Right before a change is saved over a document, a copy of the document goes to the app's data (`backups`, the newest
  20 are kept) – also of a file `app_save_document`/`app_export_document` writes over. A call the program refuses leaves
  no copy (until 2026-12-24 every try left one).

Tests: `cargo test -p ultar-office-suite` (`tests/agent.rs` with the stand-in `tests/helpers/fake_office.rs`;
`tests/refusal.rs`: a refused start posts its reason on a real bus, also without a bus it ends at once, the shell's
catalogs have the texts in ar/en/de – 22 passed, 1 ignored, Linux, 2026-12-10; the shell showing the notification
was not run),
`cargo test -p ultar-agentd --test office` (real bus, real helper, real `ultar-office-agent`, stand-in program).

**Against the real ibisOffice:** `tests/real_office.rs` (see above; the conversation, the tool names and the shape of the
answers) and the runs on the device (server3, 2026-12-24: the helper read .docx, .xlsx and .pdf through the packaged
app in its cell). The release packer
(`tools/release/build-apps.sh`) ships one program per app and must also put `ultar-office-agent` into the package.
