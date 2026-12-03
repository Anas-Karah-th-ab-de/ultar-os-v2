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

## Open (not done yet)

- run-time bundle `/usr/lib/ultar/office` (own loader, glibc, xkbcommon, Vulkan loader, Mesa lavapipe) as a
  `tools/ultar-paketbau` recipe derived from `servo-laufzeit`
- cell profile (no network, documents only, memory limit), launcher entry, file associations on the desktop
- start on the Ultar-Kern through `platform/ultar-wayland` (`wl_shm`, software drawing first)
- our logo in the menu bar and the start window, Arabic and German texts (upstream has `en` and `ja`)
