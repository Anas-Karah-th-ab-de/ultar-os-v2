# Formatting and erasing a removable drive (`volumes.format`)

Status: 2026-12-25 (the drive's own discard and the label under the Ultar kernel, branch `offen/w4-kernb`) · 2026-12-24 (drives the Ultar kernel mounts, branch `offen/w3-kern`) · 2026-12-21 (UI-9, approved boards, branch `offen/ui9-dateien-tafeln`, Linux tests on the builder) · 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (tests on a 40 MiB image; date of the last run not recorded)

## Purpose

`volumes.format` of the drive service `ultar-volumed` gives a removable drive a new empty FAT file
system, either quickly or after overwriting every block. It is reached from "Files" (in the folder of
a removable drive: menu → "Format…") and from the drives app "Datenträger"
(`docs/integration/ultar-disks.md`). After the question the drive is unmounted, erased, formatted and
mounted again; a notification says how it went.

## Structure

- `system/services/ultar-volumed/src/format.rs` (`erase_and_format`, pure, tested on a
40 MiB image: the new file system is recognised and empty, nothing of the old content is left after
a full erase, a quick format leaves the middle untouched, a drive that fails mid-way gives an error),
- `format_job.rs` (the call, helper thread, notification), `system/core/ultar-bus/src/messages/volumes.rs`
(`Format`, `FormatOutcome`).
- Files: `Command::Format`, `Dialog::Format`, `Effect::Format` (`apps/ultar-files/tests/archive_more.rs`); the drives app: `apps/ultar-disks/src/app.rs`.
- The FAT writer is the `fatfs` crate (MIT).
- The drive's own discard before the overwrite: `system/hal/ultar-hal-linux/src/discard.rs`.

## Behaviour and limits

Two ways:

| Button | What is written | What is left of the old data |
|---|---|---|
| **Format only** | the first and last 4 MiB and the new file system | the files' blocks are still on the drive (recoverable with tools) |
| **Erase completely** | every block the drive shows, once, with zeros; 65 blocks spread over it are read back and must be empty; then the new file system | on a disk with platters: nothing. On a **USB stick, memory card or SSD**: possibly remains in spare blocks the system cannot reach |

**Honest limit ("100 % without recovery").** Flash drives move data between blocks on their own
(wear levelling) and keep spare blocks no operating system can address. Overwriting therefore cannot
*guarantee* that nothing is left. What can: the drive's own erase command (ATA Secure Erase, NVMe
Sanitize/Format, SD ERASE) – or never writing plain data at all (encrypt the drive, then destroy the
key). Before the overwrite, "Erase completely" asks the drive itself to drop
all of its blocks (`ultar-hal-linux/src/discard.rs`): `BLKSECDISCARD` (the drive's secure erase: SD
and eMMC cards; few USB sticks pass it on), otherwise `BLKDISCARD` (TRIM/UNMAP). Where the drive
honours it, the spare blocks go too; where it does not, nothing is lost – the overwrite follows in
every case. Still not built: ATA Secure Erase and NVMe Sanitize (commands for built-in disks, which
this call refuses anyway) and encryption with a destroyed key. The dialog keeps saying that flash
drives may retain remains, because a drive's discard is its promise, not a proof.

**Rules.**
- Only a drive that can be pulled and is mounted for the person in front. A disk built into the
  computer (`Mounted.internal`) is refused (`FormatOutcome::Fixed`); the system's own partitions
  are never listed at all.
- Nothing happens before the question is answered; "Cancel" is the default of Escape.
- One format at a time; a drive with open files is refused (`Busy`).
- Bus: `app.files` and `app.disks` may call `volumes.format` (`rootfs/etc/ultar/bus-policy.toml`; the
  rule for `app.disks` is asserted in `system/core/ultar-busd/src/policy_tests.rs`).
- The name: ASCII letters, digits, space, `-`, `_`, in capitals, at most 11 (FAT); otherwise `ULTAR`.
- File system: FAT (FAT32 from about 512 MiB up; files up to 4 GiB). exFAT is not written yet.

**Not built:** the drive's own erase commands for built-in disks (ATA Secure Erase, NVMe Sanitize),
encryption with a destroyed key, exFAT/ext4 as target, partitioning, formatting built-in disks
(administrator only), progress in per cent in the window (the helper knows it; only start and end are
shown).

### File system, name and progress (UI-9, 2026-12-21)

`volumes.format` (version 2) names the file system: `FileSystem::{Fat32, ExFat, Ext4}`. FAT32 is
written by `fatfs` as before; **exFAT** (`exfat.rs`) and **ext4** (`ext4.rs`) are written by the
service itself after the erase: exFAT with main and backup boot region and their checksum, one FAT,
allocation bitmap, a compressed up-case table and the root folder with the label (cluster size as
Windows chooses it); ext4 with 4 KiB blocks, sparse superblock copies, extents, file types,
`uninit_bg` (only group 0's inode table is written, the kernel zeroes the others later), no journal,
the root folder and `lost+found`. The root folder of the ext4 belongs to user 1000 and the group of the person's files (836,
`userfiles`) with mode 2775 – until 2026-12-25 it was root's, and nobody who formatted a drive in a window could put
anything on it. The label is kept as the file system can hold it
(`kept_label`: FAT32 11 ASCII characters, exFAT 11 UTF-16 units, ext4 16 bytes of whole
characters). While it runs `volumes.state` (version 5) carries `formatting` with the per cent (the
overwrite is 0–95 %, the new file system the rest); the helper thread hands them to the service's
loop through a `Poster`. Checked from the outside under Linux: `fsck.exfat -n`, `e2fsck -fn`, a loop
mount by the Linux kernel with a file written and read (`tests/format_fs.rs`).

### On the Ultar kernel (OFFEN-PLAN 9.9d, 2026-12-24)

There the kernel mounts the drives (`kern:<name>` in `volumes.state`). `format_job.rs` `ready_kernel` takes only a drive the
state lists as writable, unmounts `/media/<name>` (`Busy` while a file is open), writes the new file system to
`/dev/ultar/wechsel/<name>` – a node the kernel makes for ejected removable drives and opens for this service's user alone
(`docs/integration/kernel-fat-schreiben.md`) – and mounts the place again. A kernel without the node: mounted again, `Failed`.

"Erase completely" asks the drive itself first there as well (since 2026-12-25): the node takes `BLKDISCARD`
(`rawpart/discard.rs`) and the kernel's driver passes it on – UNMAP to a stick that says it knows the command
(`gen_xhci/unmap.rs`: pages B0 and B2 of its data, asked only now; most sticks do not know it), the erase of the card to
an SDHC/SDXC card (`gen_sdhci.rs`: CMD32, CMD33, CMD38; never to an older card, whose erase takes more than was named). A
drive without such a command, a drive behind a driver process and `BLKSECDISCARD` answer `EOPNOTSUPP`. The overwrite follows in
every case; the service's log says what the drive did (`volumed.formatted`, `drive=erased|told|no`). `discard_all` asks in pieces of
1 GiB, so that the kernel is left in between.

The name chosen in the window is shown afterwards: the kernel lists the labels of the drives below `/media` in
`/proc/ultar/laufwerke` (`fs_label.rs`: place, tab, label – read once after mounting), `volumes.state` carries them as `label` and `name`.
Before 2026-12-25 a drive kept the name of its folder (`usb2-0`) whatever it was formatted as.

## Verification

- Unit tests of `format.rs` on a 40 MiB image (see Structure); Files: `tests/archive_more.rs`; the
  drives app: `apps/ultar-disks/tests/window.rs`.
- On the Ultar kernel in QEMU: `tools/kern-test/stick-formatieren.sh` (the service's own code as its own user on the
  node: FAT32 and exFAT quickly, ext4 on a stick and FAT32 on a card with "Erase completely"; `wechseltest` checks that the
  drive lets go of the blocks it is told about and of nothing beside them, and who may ask). The whole way from the window
  "Drives" – name, file system, "Erase completely", progress, the drive back under its new name, read by `e2fsck` outside – is
  the step `disks` of `PARTS=dienste tools/kern-test/apps-funktion.sh`.
- Not run: on a real drive, with a drive pulled out mid-way.

## Open

- see OFFEN-PLAN 9.9a – ATA Secure Erase / NVMe Sanitize.
- see OFFEN-PLAN 9.9b – encryption with a destroyed key.
- see OFFEN-PLAN 9.9d – on the device.
- see OFFEN-PLAN 9.13 – partitioning.
