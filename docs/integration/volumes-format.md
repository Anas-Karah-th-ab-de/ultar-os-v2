# Formatting and erasing a removable drive (`volumes.format`)

**What it does.** In "Files", in the folder of a removable drive: menu → "Format…". After the
question the drive is unmounted, erased, given a new empty FAT file system and mounted again; a
notification says how it went. Two ways:

| Button | What is written | What is left of the old data |
|---|---|---|
| **Format only** | the first and last 4 MiB and the new file system | the files' blocks are still on the drive (recoverable with tools) |
| **Erase completely** | every block the drive shows, once, with zeros; 65 blocks spread over it are read back and must be empty; then the new file system | on a disk with platters: nothing. On a **USB stick, memory card or SSD**: possibly remains in spare blocks the system cannot reach |

**Honest limit ("100 % without recovery").** Flash drives move data between blocks on their own
(wear levelling) and keep spare blocks no operating system can address. Overwriting therefore cannot
*guarantee* that nothing is left. What can: the drive's own erase command (ATA Secure Erase, NVMe
Sanitize/Format, SD ERASE) – or never writing plain data at all (encrypt the drive, then destroy the
key). **Built since (03.12.2026):** before the overwrite, "Erase completely" asks the drive itself to drop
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
- Bus: only `app.files` may call `volumes.format` (`rootfs/etc/ultar/bus-policy.toml`).
- The name: ASCII letters, digits, space, `-`, `_`, in capitals, at most 11 (FAT); otherwise `ULTAR`.
- File system: FAT (FAT32 from about 512 MiB up; files up to 4 GiB). exFAT is not written yet.

**Code.** `system/services/ultar-volumed/src/format.rs` (`erase_and_format`, pure, tested on a
40 MiB image: the new file system is recognised and empty, nothing of the old content is left after
a full erase, a quick format leaves the middle untouched, a drive that fails mid-way gives an error),
`format_job.rs` (the call, helper thread, notification), `ultar-bus/src/messages/volumes.rs`
(`Format`, `FormatOutcome`), Files: `Command::Format`, `Dialog::Format`, `Effect::Format`
(`tests/archive_more.rs`). The FAT writer is the `fatfs` crate (MIT).

**Not run:** on a real drive (needs the device node and the kernel right `mount`), on the Ultar
kernel, with a drive pulled out mid-way. **Not built:** the drive's own erase command, exFAT/ext4 as
target, partitioning, the "Datenträger" app for built-in disks (administrator only), progress in
per cent in the window (the helper knows it; only start and end are shown).
