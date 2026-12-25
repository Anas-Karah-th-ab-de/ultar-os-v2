# ultar-disks – the drives app (app id `disks`, "Datenträger")

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-21 (UI-9, approved boards, branch `offen/ui9-dateien-tafeln`, Linux tests on the builder) · 2026-12-21 (FN-11, branch `offen/fn11-apps`, base `main` 93c369e; evidence of the new parts: Linux) / 2026-12-10 · checked against `main` 1b79a82d · Evidence: Linux (2026-12-10: 5 window tests with a stand-in service; mounting again with the real service on a loop device, as root)

## Purpose

One card for the device's own storage and one for each drive: the name, how full it is (bar and
"x free of y"), and for a removable drive "Eject" and "Format…". A disk built into the computer
(another system's partition, the kernel's read-only mounts) is shown as "read-only" and has no
buttons. A drive the person ejected and has not pulled out yet keeps its card, marked "ejected",
with "Mount" where "Eject" was.

## Structure

- Crate `apps/ultar-disks`: `src/port.rs` (`Drives`, `BusDrives`, `Fake`), `src/app.rs` (the window),
  `src/i18n.rs`.
- Everything is the drive service's (`ultar-volumed`): `volumes.state` (list of the mounted and of
  the ejected drives), `volumes.usage`, `volumes.eject`, `volumes.mount`, `volumes.format`. The
  service decides what may be formatted and what may be mounted again; the app cannot widen that.
- Manifest without file areas and network; bus rule `app.disks` in `rootfs/etc/ultar/bus-policy.toml`
  (call `volumes.usage`, `volumes.eject`, `volumes.mount`, `volumes.format`; subscribe
  `volumes.state`), asserted in `system/core/ultar-busd/src/policy_tests.rs` (Files, the picture
  viewer and store apps may not call `volumes.mount`).
- In `tools/release/apps.list` (`ultar-disks`, profile `system`).

## Behaviour and limits

- "Format…" asks first: Cancel · Format only · Erase completely (red); the text names the honest
  limit on flash drives (`docs/integration/volumes-format.md`).
- Design: no gold (nothing here is the one main action), the erase in red, buttons in rows that
  wrap on a phone (the German answers did not fit one line).
- On the Ultar kernel the kernel mounts drives itself, removable ones writable, built-in ones read-only: eject and
  "Mount" work through the service (`ultar-volumed/src/kernel_drives.rs`, since 2026-12-23). A stick with an open file
  is refused ("still in use"), an ejected one that is pulled out leaves the list (`/proc/ultar/ausgeworfen`). "Format…" works
  there since 2026-12-24, and since 2026-12-25 the drive appears again under the name that was chosen
  ([volumes-format.md](volumes-format.md)). Evidence: `PARTS=dienste apps-funktion.sh`, QEMU 2026-12-23: FAT and ext4 stick
  refused in use, ejected, mounted again, pulled; `fsck.fat -n` and `e2fsck -fn` find nothing, the files are the same.
- Every 10 s the window asks the service for the free space again; it is built anew only when
  something changed, and the focused button keeps the focus (before 2026-12-10 the regular look
  took it away, also in the middle of the format question).
- Mounting again (since 2026-12-10): after "Eject" the card stays with "Mount" (the keyboard focus
  moves to it); "Mount" calls `volumes.mount` and says how it went ("mounted again" or "cannot be
  mounted now – pull it out and put it in again"). The service mounts only a drive it ejected for
  the person in front that is still put in, re-reads it from the disk (no path or name from the
  app) and puts it at the same place with the same options as when it was put in
  (`ultar-volumed/src/remount.rs`). The scan does not mount an ejected drive by itself; pulled
  out, it is forgotten and mounts by itself again when put back. The cards of ejected drives come
  after the mounted ones.
- On a phone the window does not scroll: with more than two drives the format question can fall
  below the window's edge (seen 2026-12-10 in the window test with a third card; not changed).
- Not there: partitioning, built-in disks (administrator), SMART/health, progress of a running
  format, naming the new file system.

### The question and the progress (UI-9, 2026-12-21)

After the boards `DisksFormat` and `DisksFormatProgress`: "Format…" opens a dialog with the name of
the new file system (its limit per file system is said under the field; FAT32 refuses letters
outside ASCII), the file system (exFAT preselected, FAT32, ext4, each with who reads it), "Format
only"/"Erase completely" and the warning; "Format" (red) asks `volumes.format` with `fs`. While the
service formats, a dialog shows the per cent from `volumes.state.formatting`; "In the background"
closes it for this format. On a low window or a phone the choices scroll between the title and the
buttons (`app/question.rs`).

## Verification

- `cargo test --locked -p ultar-disks` (`tests/window.rs`, 5 tests, green on 2026-12-10): format only
  after the question and never for a built-in disk, eject and what it says, every button inside the
  window on a phone (ar, de) and wide (also "Mount" after ejecting), the window without a service,
  the regular look at the service keeps the focus and the open question (counter-check: without the
  change the focus was `None`), `an_ejected_drive_is_mounted_again_from_its_card` (eject → "Mount"
  in its place with the focus, refused → said so, mounted → back among the mounted drives;
  counter-check: without the button the test is red). Pictures: `ULTAR_DISKS_SHOTS=<dir>` (also
  `disks-<lang>-<width>-ejected.png`).
- The service (Linux, 2026-12-10, `cargo test --locked -p ultar-volumed`): `remount::tests` (only a
  drive the person ejected and still put in; another person, nobody in front, a pulled drive, a
  kernel mount or a made-up name → nothing), `tests/process.rs` (the real daemon answers `Unknown`
  for drives it did not eject, an app without the right gets `PermissionDenied`), and as root
  `cargo test --locked -p ultar-volumed --test remount -- --ignored`: an ext4 file system on a loop
  device as stick `sdz1` is mounted, ejected (listed as ejected, not mounted again by the scans),
  mounted again at the same place with its file, then pulled and forgotten (green; counter-check:
  with the old eject the ejected list stays empty and the test is red).
- Not run: the app against the real service over the bus, on the Ultar kernel, on a device.
- 2026-12-21 (FN-11, branch `offen/fn11-apps`, Linux): the format question stands above the drives, so on a phone
  (360 × 640) it stays inside the window also with eight drives (`tests/window.rs`
  `the_format_question_stays_inside_a_phone_with_many_drives`; counter-check: the last drive's own button lies below
  the edge). The volume service counts a built-in partition it mounted itself below its folder as present
  (`ultar-hal-linux` `Drives::fixed_volumes_beside`, test `a_partition_the_service_mounted_itself_stays_present`
  with the old reading as counter-check) – before, the next scan took it for pulled out and mounted it again.

## Open

- see OFFEN-PLAN 9.9c – what the app has and what is missing (built-in disks, partitioning).
- see OFFEN-PLAN 9.9d – formatting on the Ultar kernel; evidence on the device.
- see OFFEN-PLAN 9.13 – partitioning.
