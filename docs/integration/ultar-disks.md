# ultar-disks – the drives app (app id `disks`, "Datenträger")

One card for the device's own storage and one for each drive: the name, how full it is (bar and
"x free of y"), and for a removable drive "Eject" and "Format…". A disk built into the computer
(another system's partition, the kernel's read-only mounts) is shown as "read-only" and has no
buttons. "Format…" asks first: Cancel · Format only · Erase completely (red); the text names the
honest limit on flash drives (docs/integration/volumes-format.md).

- Everything is the drive service's: `volumes.state` (list), `volumes.usage`, `volumes.eject`,
  `volumes.format`. The service decides what may be formatted; the app cannot widen that.
- `src/port.rs` (`Drives`, `BusDrives`, `Fake`), `src/app.rs` (the window), manifest without file
  areas and network; bus rule `app.disks` (asserted in `ultar-busd/src/policy_tests.rs`).
- Design: no gold (nothing here is the one main action), the erase in red, buttons in rows that
  wrap on a phone (the German answers did not fit one line).
- Tests (`cargo test -p ultar-disks`, 3): format only after the question and never for a built-in
  disk, eject and what it says, every button inside the window on a phone (ar, de) and wide,
  the window without a service. Pictures: `ULTAR_DISKS_SHOTS=<dir>`.

**Not run:** against the real service, on the Ultar kernel (there the kernel mounts drives itself,
read-only: eject and format are refused by the service). **Not there:** partitioning, built-in disks
(administrator), SMART/health, progress of a running format, naming the new file system.
