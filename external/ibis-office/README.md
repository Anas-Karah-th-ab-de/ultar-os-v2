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
