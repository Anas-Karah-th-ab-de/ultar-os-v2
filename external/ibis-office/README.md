# Ultar Office (external/ibis-office)

The office suite of the desktop edition: **ibisOffice** by ibis inc. (https://github.com/ibisjp/ibis-office), built from the
pinned upstream commit (`upstream.env`) with the patch files in `patches/`. It is a foreign engine like `external/servo-host`,
not an Ultar app (docs/APP-RULES.md §13): own UI toolkit (GPUI), dynamically linked, runs in a cell.

The phone keeps `apps/ultar-office` (static, no GPU needed); `udoc` stays the helper's tool for documents.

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
| an archive may expand to 2 GiB at most | S3 |
| `url` 2.5.9 | S6 (RUSTSEC-2026-0592) |

## Build

    external/ibis-office/build.sh /var/tmp/ultar-office      # on a build server, never on the VPS

Needs the stable Rust upstream asks for (newer than 1.97.0: `RUST_TOOLCHAIN=1.98.1`), clang, pkg-config and the headers of
xkbcommon, wayland, fontconfig, freetype, xcb and vulkan.

## How it is shown and drawn

- **Windows:** `patches/forks/gpui-pre-linux` adds a client of the Ultar compositor to upstream's GPUI fork
  (`src/linux/ultar`): it speaks the compositor's own protocol through `platform/ultar-surface` (copied into the
  build tree), without Wayland, X11 or the bridge of the foreign apps. It is chosen when the launcher's
  `ULTAR_COMPOSITOR` is set. A frame is drawn into a texture and handed over as a pixel buffer.
- **Drawing:** Vulkan of the system's own graphics package (`/pkg/grafik-laufzeit`, `tools/ultar-paketbau`).
- **Linked in from this repository:** `ultar-surface`, `ultar-hal-gfx`, `ultar-hal`, `ultar-profile`. They become part
  of an AGPL-3.0 program: wherever the binary is offered, their source is offered under terms the AGPL accepts.

## Open (not done yet)

- link against `/pkg/grafik-laufzeit` (a `tools/ultar-paketbau` recipe with `uses`), `/pkg/grafik-laufzeit` in the
  launcher's `system_view`; the first test of drawing through our Vulkan on the Ultar-Kern
- Wayland/X11 code of the fork is still compiled in (upstream's UI crate turns both on): the libraries it links
  (xkbcommon …) must go or come with the package
- file dialogs through the system's file picker (`filepick` on the bus) instead of the desktop portal; opening links
- the helper's reach (`office.*` on the bus, area "documents" in `ultar-agentd`)
- `tools/release/apps.list` and the payload hook of `build-apps.sh`; file associations on the desktop
- our logo in the menu bar and the start window; the Arabic words (`i18n/`, 10 661 lines) and German

## Helper

The local helper (`ultar-agentd`) reads the person's documents through this app and changes them after the person
confirmed in the system dialog (`docs/integration/ultar-agentd.md`, Nachtrag 03.12.2026). Nothing has to be set up:
the app's package brings the door with it.

- `host/src/agent_main.rs` → `ultar-office-agent`, the manifest's `[service]` program. It connects to the bus as
  `app.office-suite`, offers the service `office` (`ultar_bus::messages::office`: `office.tools`, `office.read`,
  `office.change`) and handles one call at a time. Only the helper may call it (bus policy).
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
- It does not stay: after 120 s without a call it gives its name back and ends (`restart = "never"`); the helper asks
  the launcher to start it again (`launcher.start`, role `Service`). The launcher has no start on a bus call for app
  services yet, so it also starts it once after each sign-in.
- Texts: `host/locales/{ar,en,de}.ftl`, `app.office-suite.tool.<name>` - one line per tool of the selection that
  `office.tools` returns.

Tests: `cargo test -p ultar-office-suite` (`tests/agent.rs` with the stand-in `tests/helpers/fake_office.rs`),
`cargo test -p ultar-agentd --test office` (real bus, real helper, real `ultar-office-agent`, stand-in program).

**Not checked:** anything against the real ibisOffice (it is not built here): the conversation, the tool names and the
shape of the answers are read from the source of 0.8.10, and whether `ibisOffice --mcp` starts in the cell without a
display is unknown. Not checked on a device or under the real launcher either. The release packer
(`tools/release/build-apps.sh`) ships one program per app and must also put `ultar-office-agent` into the package.
