# ultar-disks – the drives app (app id `disks`, "Datenträger")

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (window tests with a stand-in service; date of the last run not recorded)

## Purpose

One card for the device's own storage and one for each drive: the name, how full it is (bar and
"x free of y"), and for a removable drive "Eject" and "Format…". A disk built into the computer
(another system's partition, the kernel's read-only mounts) is shown as "read-only" and has no
buttons.

## Structure

- Crate `apps/ultar-disks`: `src/port.rs` (`Drives`, `BusDrives`, `Fake`), `src/app.rs` (the window),
  `src/i18n.rs`.
- Everything is the drive service's (`ultar-volumed`): `volumes.state` (list), `volumes.usage`,
  `volumes.eject`, `volumes.format`. The service decides what may be formatted; the app cannot widen
  that.
- Manifest without file areas and network; bus rule `app.disks` in `rootfs/etc/ultar/bus-policy.toml`
  (call `volumes.usage`, `volumes.eject`, `volumes.format`; subscribe `volumes.state`), asserted in
  `system/core/ultar-busd/src/policy_tests.rs`.
- In `tools/release/apps.list` (`ultar-disks`, profile `system`).

## Behaviour and limits

- "Format…" asks first: Cancel · Format only · Erase completely (red); the text names the honest
  limit on flash drives (`docs/integration/volumes-format.md`).
- Design: no gold (nothing here is the one main action), the erase in red, buttons in rows that
  wrap on a phone (the German answers did not fit one line).
- On the Ultar kernel the kernel mounts drives itself, read-only: eject and format are refused by
  the service there.
- Not there: partitioning, built-in disks (administrator), SMART/health, progress of a running
  format, naming the new file system.

## Verification

- `cargo test -p ultar-disks` (`tests/window.rs`, 3 tests): format only after the question and never
  for a built-in disk, eject and what it says, every button inside the window on a phone (ar, de)
  and wide, the window without a service. Pictures: `ULTAR_DISKS_SHOTS=<dir>`.
- Not run: against the real service, on the Ultar kernel, on a device.

## Open

- see OFFEN-PLAN 9.9c – what the app has and what is missing (built-in disks, partitioning).
- see OFFEN-PLAN 9.9d – evidence on the device (waits for writable drives on the Ultar kernel, 9.10c/d).
- see OFFEN-PLAN 9.13.
