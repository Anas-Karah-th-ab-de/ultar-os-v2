# A/B start chain – loader, slot table, raw partitions

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 (`flock` as on Linux, branch `offen/w4-kernb`) / 2026-12-21 (ext4 paragraph: branch `offen/fn3-kern`; laboratory kernels and the floor, `LAB_ROLLBACK_INDEX`: branch `offen/hw13-geraet-teil2`, device G1) / 2026-12-10 · checked against `main` 4cad040e2 (the opening rule of the raw nodes: branch `claude/project-thread-xyrk2o`, plan 5.6) (branches `offen/p3-schluesselkette` + `offen/p3-tpm-floor` + `offen/p3-systemfloor`) · Evidence: QEMU (start chain root → subkey `startbild-signatur.sh`, 21 checks, 2026-12-08; rollback floor of the loader in a UEFI variable, its TPM anchor (swtpm), the rescue floor, the floor handed to the kernel and the measured start options: `tools/kern-test/secureboot.sh`, 38 checks, 2026-12-08; A/B gate `tools/kern-test/ab-test.sh`, 58 checks incl. verified start and trial watchdog, 2026-12-05 and with signed kernels 2026-12-06; `installer-e2e.sh` with a signed slot kernel 2026-12-06; the update cycle was not run on a device)

## Purpose

On the Ultar kernel the updater (`ultar-update`) installs a release into the other slot, the loader starts it
once with a counter, and a release that does not come up is given up without anybody's help. This document
describes the contract (slot table, layout, slot record, load options), the UEFI loader, the kernel's raw
partitions and the updater's partition backend. The kernel mounts the running slot's system partition only
verified (signed `verity.conf`, root of the slot record, rollback floor, every block against the hash tree:
`docs/integration/verity-start.md`), and the TCO hardware watchdog restarts a trial start that hangs. The loader
starts a slot's kernel and the rescue image `\EFI\ULTAR\RESCUE.EFI` only with a valid **start-image signature**
(Ed25519 of the update key, checked on the bytes in memory before `LoadImage`); a refused image is never run, the
start falls back to the other slot, then to the rescue image (OFFEN-PLAN P3.2, P3.5, P3.7). A slot kernel must
also not be older than the loader's **rollback floor**, a UEFI variable only boot-time code can write, which the
loader raises itself when it starts a confirmed newer release, anchored a second time in two NV indices of the TPM
when there is one (OFFEN-PLAN P3.3); the rescue image has a floor of its own (P3.5). Secure Boot with own keys and the
TPM measurement of the started image: `secure-boot.md` (P3.1).

## Structure

### Pieces

| Where | What |
|---|---|
| `system/core/ultar-slots` (`no_std`, no `unsafe`) | **One source** for the contract: slot table (`table`: `SlotTable`, `select`, `plan_store`, `seq_newer`), layout (`layout`: partition names, offsets, sizes, `BootOptions` = load options), slot record (`meta`: verity root), strict GPT reader (`gpt`). Used by the updater, the loader, the installer and the kernel. |
| `kernel/ultar-loader` (UEFI app, own workspace) | `\EFI\BOOT\BOOTX64.EFI` on `ULTAR-EFI`. `lib` = the whole decision logic over a `Disk` trait, host-tested: `boot` (decision, start loop, fallback; `Start.confirmed`), `image` (read an image + signature, check), `floor` (rollback floor: reading the variable, admit, raise), `anchor` (the floor's TPM anchor: decision from variable + TPM), `tpm` (the TPM 2.0 NV commands, marshalled without heap, and their answers), `rescue` (the rescue floor and the fingerprint of `RESCUE.EFI`), `sig` (trusted keys, build mark), `msg` + `msg/anker.rs`; `main.rs` + `uefi.rs` (incl. Simple File System for `RESCUE.EFI`) + `firmware.rs` (GetVariable/SetVariable, TPM measurement, `SubmitCommand`) + `nvfloor.rs` (carries out the anchor's plan, raises both halves, looks at `RESCUE.EFI`) + `blockio.rs` = firmware binding (all `unsafe` with `// SAFETY:`). 68 KiB as laboratory build (58 KiB before the TPM anchor, 15 KiB before the signature check; Ed25519 and SHA-256 in portable code). Feature `labor` = laboratory loader (below). |
| `system/core/ultar-verity` `kernsig`, `kerncert`, `pe` (no heap) | the start-image signature (trailer format, roots, check, signing), its certificate (root → subkey, roles, version range) with the revocation list, and the PE length; the loader uses the crate without its default feature `alloc`. `uverity-mk kern-sign`, `kern-check`, `kern-cert`, `kern-keygen`, `part` (build and release server). |
| `system/core/ultar-secure/keys/boot-root.ed25519`, `boot-revoked.keyids` | roots of the start chain (public, built into the loader; for now the update key, `secure-boot.md` "Key ceremony") and revoked key ids (empty). |
| `kernel/ultar-kern` | `bootslot.rs` (load options → running slot, trial, disk GUID; `/proc/ultar/boot_slot`; trial start that fails → restart), `rawpart.rs` (K4), no installer of its own (`install_ab.rs`, K1, was removed on 2026-12-05 with the kernel's installer, OFFEN-PLAN 3.7 S4; the layout is written by `ultar_slots::install` from the installer programs), `flock.rs` (`flock(2)`, needed by `ultar-updated`), `ext4.rs` (extent trees, BLOCK_UNINIT groups), `fs::store_file_res` + `sys_close` (fsync/close/rename report EIO/ENOSPC), small hooks in `main.rs`, `fs.rs`, `procfs.rs`, `syscall.rs`, `proc.rs`, `efi.rs`, `driver.rs`, `drivers/{virtio_blk,nvme,gen_ahci}.rs`. |
| `kernel/ultar-kern` (start checks) | `verity.rs` + `system/core/ultar-verity` (verified start, `verity-start.md`), `wachhund.rs` (TCO) + `bootslot.rs` (`probe_expired`, `table_written`, `/proc/ultar/boot_trial`): the trial watchdog; `tools/check-layers.toml` allows kernel → `ultar-verity` beside `ultar-slots`. |
| `system/core/ultar-update` | `partctl::PartitionBootControl` (the partition backend), `slottable` re-exports `ultar-slots`, `bootctl::Slot` = `ultar_slots::Slot`, config keys `partition_dir` + `running_slot_file`, error `LayoutNotAb` (+ ar/en/de text). |
| `tools/kern-test/ab-test.sh`, `abtest.py`, `gptimg.py`, `ab-agent/` | The A/B gate in QEMU/OVMF, called from `ci.sh` (`AB_TEST=0` skips it). |
| `scripts/build-loader.sh`, `tools/release/check-loader.sh` | Loader build (`LOADER_FEATURES=labor` = laboratory loader); the check refuses a laboratory loader unless `LADER_LABOR=1` (called by `build-loader.sh` and by `make-vmware.sh` for the installation image). |
| `tools/kern-test/startbild-signatur.sh`, `startbild.py` | QEMU gate of the start-image signature and the rescue image, called from `ci.sh` right after the kernel build (`STARTBILD=0` skips it). |
| installation medium (`tools/vm/make-vmware.sh`) | A medium for the Ultar kernel carries `ULTAR-EFI` (loader, `\EFI\ULTAR\RESCUE.EFI`), `ultar-kernel` (kernel + signature or its 256-byte place), `ultar-compat`, `ultar-data`; `scripts/make-install-medium.sh` was removed on 2026-12-05. |
| `tools/check-layers.toml` | one `[[allow]]`: kernel → `system/core/ultar-slots` (contract crate, like drivers → `ultar-driverpkg`). No baseline entry added. |

### Disk layout (installer, `ultar_slots::install`)

```
GPT name        size                      content                                written by
ULTAR-EFI       as on the medium          FAT: \EFI\BOOT\BOOTX64.EFI = loader,    installer
                                          \EFI\ULTAR\RESCUE.EFI = rescue image
ULTAR-BOOTCTL   1 MiB (min 128 KiB)       raw: table copy 0 @ 0, copy 1 @ 32 KiB, installer (factory),
                                          slot record A @ 64 KiB, B @ 96 KiB      loader, updater
ultar-kernel-a  max(32 MiB, image)        raw: kernel PE image + signature        installer, updater
ultar-kernel-b  same                      raw (first MiB zeroed at install)       updater
ultar-system-a  max(64 MiB, 2 × medium)   ext4, mounted read-only as /            installer, updater
ultar-system-b  same                      (first MiB zeroed at install)           updater
ultar-data      as on the medium          ext4, writable, /data, both slots       installer
```
Records are 32 KiB apart, so a torn write of one block (512 B … 32 KiB) never touches another.
Type GUIDs: ESP for `ULTAR-EFI`, Linux data for ext4, an Ultar raw GUID for table and kernels.
The medium must carry `ULTAR-EFI`, `ultar-kernel`, `ultar-compat`, `ultar-data`; a medium without
`ultar-kernel` (Linux desktop edition) is still installed in the old single-root way.

**Migration of a single-root installation: refused with a reason, no in-place conversion.** Such a
disk keeps starting as before (the new kernel without load options mounts `ultar-compat` like the
old one). `ultar-update` on it stops with `update.error.layout_not_ab` ("reinstall from a current
medium", ar/en/de) – it never writes anything there. Reinstalling erases the disk after the
installer's confirmation screen; carrying `ultar-data` over is not implemented.

### Formats

* **Start-image signature** (`ultar_verity::kernsig`, format `UKS2`): 256 bytes right behind the PE image (length
  from the PE headers, `pe::image_len`): `"UKS2"`, role (1 = slot kernel, 2 = rescue image), 3 zero bytes, u64 image
  length, u64 version (the release number as `rollback_index`; compared with the loader's rollback floor, below),
  SHA-256 of the image, the 128-byte **certificate** of the subkey (below), the subkey's Ed25519 signature
  (`verify_strict`) over `"ultar-startbild-v2\n"` + the first 184 bytes, 8 reserved zero bytes. The role is signed:
  a kernel is never accepted as `RESCUE.EFI` or the other way round. The domain differs from the verity and
  update-manifest domains. A kernel partition holds image + signature + whatever follows; `RESCUE.EFI` is the file
  image + signature. The earlier format `UKS1` (128 bytes, one key signing directly) is refused (`unsigned`).
* **Certificate** (`ultar_verity::kerncert`, `UKC1`, 128 bytes): role mask (bit 0 kernel, bit 1 rescue), 3 zero
  bytes, u64 first and u64 last version (inclusive) the subkey may sign, the public subkey, key id of the root (first
  8 bytes of SHA-256 of its public key), the root's Ed25519 signature over `"ultar-startzert-v1\n"` + the first 64
  bytes. Check order (no heap): magic, role, zero and reserved bytes, length, certificate form, role in the mask,
  first ≤ version ≤ last, root id among the built-in roots, root signature, revocation list (subkey or root id),
  subkey signature, image digest. Reasons: `malformed-cert`, `cert-role`, `cert-range`, `unknown-root`,
  `bad-cert-signature`, `revoked-key`. Roots: `system/core/ultar-secure/keys/boot-root.ed25519` (the owner's
  offline root since 2026-12-23); revocation list `boot-revoked.keyids` (empty; an unusable list
  starts nothing). A root may certify itself (`uverity-mk kern-sign` without `--cert`: root = subkey, the role
  asked for, versions 0 … 2^64−1) – that is how laboratory images and, until the key ceremony, release images are
  signed.
* **Expiry and revocation without a clock.** The loader has no trustworthy time, so a certificate covers a version
  range, not a date. The rollback floor only rises; once it is above a certificate's last version, no image of that
  subkey starts on that device any more, without a new loader. The revocation list is built into the loader and so
  acts only with a new loader (the updater does not replace it, Limits).
* **Who signs.** Release: nothing is signed at build time; the installation image carries a 256-byte zero place
  behind the kernel and `RESCUE.EFI`, the update's `kernel.efi` none; the release server signs
  (`tools/release/vps/sign-verity.sh kernel` from `publish-update.sh`, `sign-verity.sh installer` from
  `publish-release.sh`: partition `ultar-kernel` and `RESCUE.EFI` of the medium) with the subkey and certificate of
  the role (`BOOT_KEY`/`BOOT_CERT`, else `/var/lib/ultar-sign/boot/<role>.secret|.cert`, else the update key
  certifying itself) and checks the result with the roots built into `uverity-mk kern-check`. Laboratory:
  `make-vmware.sh` without `INSTALLER_IMG`, `ab-test.sh`, `installer-e2e.sh` and `startbild-signatur.sh` sign with
  the open development key (`uverity-mk kern-sign --key system/core/ultar-secure/keys/verity-dev.secret`) and use the
  laboratory loader.
* **Laboratory and release loader.** The release loader (default) trusts only the roots of `boot-root.ed25519` and
  carries `ULTAR-KENNUNG:LADER=PFLICHT`. The laboratory loader (feature `labor`) also trusts the development key as a
  root, carries
  `ULTAR-KENNUNG:LADER=LABOR` and prints `LABORATORY LOADER - trusts the open development key, not for a release`
  (ar/en/de) at every start. There is no unsigned mode: an unsigned kernel never starts, also not in the
  laboratory.
* **Laboratory kernels and the floor (device G1, 2026-12-20/21, `STAND.md` 1.1m).** The laboratory loader raises the
  floor exactly like the release loader. A laboratory kernel signed with a version **above** the installed system
  (`kern-sign --version 9014` over an image of 9010) is started and, as the slot was confirmed, raises the floor
  (variable and TPM anchor) for good; that kernel then refuses the slot's own system partition (`[verity] Untergrenze
  9014 vom Lader`, the verity record says 9010: no services, no network, no USB input – only the kernel's start page),
  and every kernel of the installed version is refused afterwards (`kernel-a not started - older than the confirmed
  release (older-than-floor)` → `RESCUE.EFI`). Rule: sign a laboratory kernel with the rollback number of the installed
  image (read it from the trailer of `ultar-kernel-a`, bytes 16–23 after the PE image), never higher. A machine whose
  floor already stands above the tree's version gets a laboratory installation medium with
  `LAB_ROLLBACK_INDEX=<floor>` (`tools/vm/make-vmware.sh`, only with `INSTALLER_IMG=1 LABOR=1`). Lowering the floor
  needs both halves cleared (variable from boot-time code, TPM indices with the owner authorization) – not done on G1.
* **Rollback floor of the loader** (`floor.rs`, `firmware.rs`): UEFI variable `UltarKernelFloor`, vendor GUID
  `62e253e5-4fb7-4346-9a54-50a1500e19d2`, attributes **NV | BS** (non-volatile, boot services only, **no** runtime
  access), data u64 little endian. Taken only with exactly these attributes and 8 bytes; missing = 0 (new device,
  cleared store); a variable with the runtime attribute (only the running system makes such a one, and only while
  ours is missing) is not taken and is deleted; any other form or a read error = unreadable → no slot kernel starts
  (the rescue path does), as the kernel refuses a damaged floor on `ultar-data`.
* **TPM anchor of the floor** (`anchor.rs`, `tpm.rs`, `nvfloor.rs`; audit B-02): with a TPM 2.0 behind
  `EFI_TCG2_PROTOCOL` two NV indices of the owner hierarchy (owner authorization empty, as delivered), commands sent
  by the loader through `SubmitCommand`: **counter** `0x0180554C` (`TPM_NT_COUNTER`, attributes
  AUTHWRITE\|AUTHREAD\|OWNERREAD\|NO_DA = `0x02060014`: anyone may increment it, nobody lower it) and **base**
  `0x0180554D` (8 bytes, WRITEDEFINE\|AUTHWRITE\|AUTHREAD\|OWNERREAD\|NO_DA = `0x02062004`, written once and locked
  with `TPM2_NV_WriteLock` until it is undefined). TPM floor = counter − base (u64, wrapping, big endian in the
  TPM). An index counts only with exactly these attributes and 8 bytes. Floor in force = max(variable, TPM floor):
  both there → the lower half is brought up (variable written; counter incremented when at most 64 are missing, otherwise
  the base is replaced: undefined, defined, written, locked, while the variable holds the floor); variable missing → written from the TPM (`rollback floor restored from the
  TPM: <n>`); indices missing, foreign or half made and the variable there → made (again) from the variable:
  foreign/locked pieces undefined, counter defined and incremented once (the TPM picks its first value c), base =
  c − floor written and locked (`rollback floor anchored in the TPM: <n>`); nothing anywhere → new device: the
  variable is written with 0 first, then the indices, so a cut while making them finds the variable; part of the
  anchor there and the variable missing → damaged: no slot kernel starts (rescue path). A TPM command that fails
  (owner authorization set, hierarchy off, TPM in failure mode) never lowers the floor: the variable decides and a
  line names the step and the response code; with the variable missing as well no slot kernel starts. No TPM → as
  before, one line `no TPM - the rollback floor is only in the UEFI variable`.
* **Rescue floor** (`rescue.rs`; audit B-03): UEFI variable `UltarRescueFloor` (same GUID, NV \| BS), 48 bytes:
  version u64 LE, size of `RESCUE.EFI` u64 LE, fingerprint = SHA-256 over the size and the first and last 4 KiB of
  the file (PE header and signature trailer). Forms as the kernel floor (runtime-made → deleted, other form →
  unreadable → no rescue image starts). Not in the TPM.

* **Slot table** (64 B, two copies): `docs/SYSTEM-UPDATE.md` §2.5, unchanged. Writer rule
  `plan_store`: overwrite the copy that does not hold the current table with seq + 1, then flush.
* **Slot record** (64 B, `meta.rs`): `"USLM"`, format 1, slot, flag, verity root (32 B), CRC-32 of
  0…59; all other bytes zero. Written (and flushed) before `mark_bootable` flips the table; a
  damaged record of a bootable slot is an error, of an unbootable slot ignored.
* **Load options** (UTF-16, words): `ultar.slot=a|b`, `ultar.trial=1` (counted attempt),
  `ultar.disk=<32 hex digits>` (GPT disk GUID the table was read from), `ultar.loader_tsc=<ticks>`,
  `ultar.rescue=1` (the rescue image was started; never together with a slot or a trial),
  `ultar.floor=<n>` (the loader's rollback floor in force after this start's raise – variable and TPM anchor; only
  with a slot start; the kernel takes it as a lower bound of the system floor, audit B-04, `verity-start.md`).
  At most `OPTIONS_MAX` = 192 UTF-16 units (was 128; the longest string the loader writes is 157).
  Foreign words are ignored; a malformed, unknown or repeated `ultar.` word refuses the whole
  string – the kernel then mounts **no** system partition (it never guesses its root).

## Behaviour and limits

### Flows

**Loader** (`boot::run`): own `LoadedImage.DeviceHandle` → whole-disk Block I/O whose device path
is the disk part of the ESP's → GPT (primary, backup if the primary is damaged; duplicate names
refused) → both table copies → `newest` → `select` → `plan_store` → WriteBlocks + **FlushBlocks**
→ read the kernel partition, PE length from the headers (machine checked, ≤ 64 MiB, image + signature ≤ partition)
→ image + signature into memory → **signature checked** on exactly those bytes (role kernel, certificate chain to a built-in root)
→ **version ≥ rollback floor** → TPM measurement (PCR 9, `secure-boot.md`: slot entry, verity root of the slot record, image)
→ `LoadImage` from the same memory (device path = ESP + `\EFI\ULTAR\KERNEL-<X>.EFI`, so the kernel's
`DeviceHandle` is still the ESP) → load options (with `ultar.floor=`), measured → (trial: firmware watchdog 300 s) → `StartImage`.
With a TPM, a failed measurement refuses the kernel like a refused signature (`secure-boot.md`, fail-closed).
* decision cannot be written (write or flush error) → a trial is **not** started; the slot a
  decision without trial names starts instead (an uncounted attempt could repeat forever);
* a kernel whose signature is refused is not started; the loader prints
  `<product>: kernel-a not started - signature not valid (<reason>)` (ar/en/de; reasons `unsigned`,
  `image-changed`, `unknown-root`, `cert-range`, `bad-signature`, `wrong-role`, `truncated`, `no-pe-image`, …);
* a kernel older than the rollback floor is not started:
  `<product>: kernel-a not started - older than the confirmed release (older-than-floor)` (`floor-unreadable` when
  the variable is damaged); it counts like a refused signature (trial: attempt spent; regular: the confirmed other
  slot, then rescue);
* the floor is raised by the loader only: when it starts a **confirmed** slot (bootable and successful, no trial
  of it pending; also the confirmed other slot of a fallback) whose kernel version is above the floor, after the
  firmware accepted the image (`LoadImage`) and before `StartImage`
  (`<product>: rollback floor raised to <n>`; a failed `SetVariable` prints `could not be stored` and the kernel
  still starts). A trial never raises it, so the slot it falls back to stays startable; the next start after the
  updater confirmed the release raises it, and the older slot is refused from then on (the updater marks that slot
  unbootable in the same commit, `ultar-update` `commit.rs`); with a TPM anchor the counter is incremented in the
  same step;
* at the same confirmed start the loader looks at `RESCUE.EFI`: it reads the size and both 4 KiB ends; only when the
  fingerprint differs from the one in `UltarRescueFloor` (or nothing is stored) is the whole file read and checked,
  and the rescue floor rises to its signed version if that is higher (`rescue floor raised to <n>`); the
  fingerprint is stored either way, so an unchanged file costs one small read per start;
* a trial whose kernel is refused, cannot be loaded or returns → its attempt is spent, decide again (next
  attempt, then the fallback) – at most 8 rounds;
* a regular start whose kernel is refused, cannot be loaded or returns → the other slot once, if the table holds it
  as a confirmed release (bootable **and** successful, no trial of it pending); not counted, **nothing written**
  (a read error must not change the updater's table) – the next start tries the default slot again;
* no valid table, no bootable slot, no usable kernel → rescue: `\EFI\ULTAR\RESCUE.EFI` (read through the
  firmware's Simple File System, ≤ 64 MiB) if present, **signed as the rescue image and not below the rescue
  floor** (otherwise `RESCUE.EFI not started - older than the confirmed release (older-than-floor)`) → started with
  `ultar.rescue=1` (+ `ultar.disk` when the layout was found); refused → the reason line; missing or refused → a
  message (ar/en/de) and back to the firmware, which goes on with its next boot option (installation stick).

**Rescue image (`RESCUE.EFI`)**: the release kernel itself, signed with role rescue (`make-vmware.sh` puts it on the
medium's `ULTAR-EFI`, the installer copies that partition). With `ultar.rescue=1` the kernel mounts no system
partition (as with refused options; `ultar-compat` neither), prints
`[boot] RETTUNGSMODUS: der Lader konnte keinen Systembereich starten …` and the English line `[boot] rescue mode: …`,
mounts `ultar-data` of the disk the loader named, and counts as installed: it offers
restart and power off (`startseite::ende`, two keys; the shipped kernel has no console, `kern-altlast-3.7.md`). It repairs nothing itself; the
way back is the installation medium.

**Kernel**: options read before ExitBootServices; `[boot] slot b (trial), loader N us` in the log;
`rawpart::scan` finds the disk whose GPT disk GUID the loader named; `/` = `ultar-system-<slot>`
of that disk read-only, `/data` = `ultar-data` of that disk; no other slot partition is ever
mounted (also not under `/media`). Root missing on a trial, or a panic on a trial → the kernel
restarts the machine itself (ACPI reset register / keyboard controller, as `neustart`), and the loader
spends the next attempt. (Calling the firmware's ResetSystem from the panic path faulted in OVMF.) Since 2026-12-09 every kernel stop first halts the other cores and keeps its record in the firmware variable `UltarAbsturz` (not before `paging::init`), then a trial restarts at once and a regular start after 10 s (`kernel-stopp.md`). `/proc/ultar/boot_slot` = `a`, `b` or `-`.
The system partition is mounted through the verity check (`verity-start.md`); a refused check is a failed start
like a missing root (trial: restart; regular start: console with the reason).

**Trial watchdog (K6, `bootslot.rs`, `wachhund.rs`)**: the TCO timer of the chipset (ICH6–10 = TCO v2 incl. QEMU
q35, PCH from Cannon Lake on = TCO v6) is armed at every start (60 s, reloaded once a second from core 0's timer
interrupt) and catches a kernel that hangs with interrupts off. In a trial start it is additionally **armed for
the trial**: until the updater confirms the slot – the kernel sees the confirmation when the slot table on
`ULTAR-BOOTCTL` is written with the running slot `successful` (`rawpart::write_at` → `bootslot::table_written`) –
a deadline runs (`probe_secs`, 600 s; the updater's health check waits 120 s by default). After it the watchdog
is no longer reloaded: the TCO restarts the machine, the loader spends the attempt and, after the last one, falls
back. Confirmed → `[boot] trial start of slot X confirmed - trial watchdog disarmed`; the ordinary 60 s watchdog
goes on. Without a TCO (other chipsets, or NO_REBOOT locked) the kernel restarts itself from the timer interrupt
after the deadline (then a kernel hanging with interrupts off is not caught). Log at start:
`[boot] trial watchdog armed: unconfirmed after N s the machine restarts (TCO hardware watchdog | no TCO: kernel
timer)`; `/proc/ultar/boot_trial` = `-`, `wartet <s>` or `bestaetigt`. QEMU needs `-global
ICH9-LPC.noreboot=false` (its default holds NO_REBOOT); emulator tests shorten the times at build time
(`ULTAR_PROBE_S`, `ULTAR_WDT_S`).

**Raw partitions (K4)**: `/dev/ultar/part/{ULTAR-BOOTCTL, ultar-kernel-a/b, ultar-system-a/b}` –
only those, only on the boot disk. Open: effective uid 0 – or, since 2026-12-10 (remediation plan 5.6), the updater's
own uid 841 for every node but the data partition's – **and** the raw-device right; write access
to the running slot's partitions → `EBUSY` (also every slot partition when the running slot is
unknown). `read`/`pread`: straight from the device, there is no cache; `write`/`pwrite`: through to
the device (read-modify-write of partial sectors, ≤ 1 MiB per call); `lseek` (`SEEK_END` = size),
`fstat` (block device, size); `fsync`/`fdatasync` = `BlockDev::flush`: virtio-blk write-through
(no feature negotiated), NVMe Flush (opcode 0), AHCI FLUSH CACHE EXT; a driver without flush
(USB mass storage today) makes `fsync` fail → the updater fails closed.

**Updater** (`partctl`): config `partition_dir=/dev/ultar/part`,
`running_slot_file=/proc/ultar/boot_slot` (instead of `boot_dir`). Running slot = what the kernel
says (not `last_booted`); payload `kernel` → `ultar-kernel-<slot>`, `system` → `ultar-system-<slot>`
(role `boot` refused: the ESP is not updated through slots); payload larger than the partition →
`NoSpace`; every table/record write = `write_all_at` + `sync_all`. `PartitionBootControl::format`
(installer/tests; refuses a partition that already holds a valid table) and `loader_start` (the
loader's two shared functions, for tests and VMs without the loader).

### Limits

* **Start-image signature:** the loader itself is not checked (that is UEFI Secure Boot, OFFEN-PLAN P3.1); whoever
  can write `ULTAR-EFI` can replace it. The roots and the revocation list are built into the loader, which the
  updater does not replace (role `boot` refused): a new root or a revocation means a new loader on every device
  (OFFEN-PLAN P3.4); the key rotations of `ultar-update` (`keys.rs`) do not reach it. A subkey is renewed without a
  new loader (a new certificate of the same root); a stolen subkey stays usable for the versions of its certificate
  that are not below the device's floor. Until the owner's key ceremony the root is the online update key itself
  (SECURITY-AUDIT B-01 open). An older, genuinely
  signed kernel written into a slot partition starts only if its version is not below the loader's rollback floor.
  Cost: reading and hashing the whole kernel (about 4.5 MiB, portable
  SHA-256) – under QEMU TCG 277–948 ms per start (`startbild-signatur.sh`, 06.12.2026; before: median about 20 ms);
  on hardware not measured.

* **Rollback floor (P3.3):** protects against a downgrade by the running system (root included): after
  `ExitBootServices` the variable can neither be read nor written (the UEFI specification; the firmware enforces it
  – checked with OVMF, not on the Beelink's or ThinkPad's firmware). With a TPM 2.0 the floor is anchored there too
  (above): whoever clears **only** the variable store (firmware setup, a UEFI shell, another boot program) or
  **only** the TPM indices (root in the running system with the empty owner authorization) does not lower it – the
  loader restores the missing half at the next start (QEMU with swtpm, 08.12.2026). It is lowered by clearing
  **both** (e.g. "clear TPM" and "reset variables" in the firmware setup, or root removing the indices followed by
  someone at the machine clearing the store), and by hiding the TPM (switched off in the firmware setup) and clearing
  the store – the loader cannot tell a device that never had a TPM. Secure Boot (`secure-boot.md`) closes the path
  through other boot programs (only Ultar-signed ones run before the OS), not the firmware setup itself; that needs
  a setup password. Root can raise the TPM floor at will (the counter takes increments without a password): a
  denial of service – no slot kernel starts until both halves are cleared – but never a downgrade; root can damage
  the system in many other ways. Who can write the slot table (root) can mark a newer signed kernel confirmed and so
  raise the floor early – it cannot lower it. Not run on a device or a hardware TPM (NV write times, a TPM whose
  owner authorization is set: then the variable alone decides, with a line).
* **Rescue floor (P3.5, B-03):** an older, genuinely signed `RESCUE.EFI` written to `ULTAR-EFI` (root) is refused
  once a confirmed start has seen a newer one; the floor rises only from a valid signature at a confirmed start,
  never from the rescue path itself. It lives only in the variable (not in the TPM): clearing the variable store
  resets it to 0. Before the first confirmed start (fresh installation) it is 0. It also holds for the rescue path of
  an **installation medium** started on the device (its loader reads the same variable): a medium older than the
  device's `RESCUE.EFI` is refused there – use a current medium (or clear the variable store). The installation
  medium has no `ULTAR-BOOTCTL`, so its loader is not held back by the device's kernel floor. The updater's
  `firmware_rollback_index` stays `None`: the running system cannot read a boot-services variable; the loader
  raises the floor itself.
* **Verified start (K5):** the kernel reads the slot record's root and compares it with the signed
  `verity.conf` (`verity-start.md`); the loader does not check the system partition (reasons there). The system
  partition's floor is on `ultar-data` (7.3d); since B-04 the kernel takes the larger of those copies and the
  loader's floor (`ultar.floor=`, variable + TPM anchor above), so deleting the copies no longer lowers it below the
  last release the loader confirmed. The value is as trustworthy as the loader that passed it (signed, Secure Boot);
  a kernel started without the loader (installation medium booting its kernel directly) has none and falls back to
  the copies alone.
* **Trial watchdog (K6):** a hanging trial is ended by the TCO after the deadline. A trial that hangs in the
  firmware phase is the firmware watchdog's (300 s). The deadline is fixed at build time (600 s), not read
  from `update.conf`. Not run on a device (the Beelink's PCH has a TCO v6; its NO_REBOOT may be locked by the
  firmware, then the kernel timer stands in).
* aarch64 UEFI: the loader is arch-neutral except `pe::MACHINE` and `ticks()` (CNTVCT_EL0); it was never built
  or run for aarch64. A30 / vendor boot loaders: no backend.
* On Linux (`/dev/disk/by-partlabel` as `partition_dir`) the read-back after `fsync` may come from the page
  cache; only the Ultar kernel guarantees an uncached read-back.
* `flock` is as on Linux since 2026-12-24 (`kernel-ext4.md`, "Ein Deskriptor steht für die Datei"): the lock belongs to
  the open description (shared by `dup` and `fork`, gone with its last close) and lies on the file, whatever its name is
  by then; `LOCK_SH` beside `LOCK_SH`; without `LOCK_NB` it waits. Before, it was tied to the process and the path, shared
  was exclusive, and waiting returned `EWOULDBLOCK`. vfork/posix_spawn release at exec is described in
  `kernel-process-wakeups.md`.
* **Kernel ext4 durability.** The ext4 writer builds checksummed extent trees as deep as a file needs (up to
  the 1024 tree blocks its own reader walks), allocates from BLOCK_UNINIT groups (bitmap derived like the
  Linux kernel: superblock backup, descriptors, flex_bg metadata, padding – also with `meta_bg` and
  `sparse_super2` since 2026-12-21), flushes the device after every stored file, and never keeps a file in
  memory instead of the disk: `fsync`, `close` and `rename` return `ENOSPC`/`EIO`. Details:
  `docs/integration/kernel-ext4.md`.
* **Updater notice.** The "release did not start / failed its check" message is derived from the history (last
  entry `rolled back`) whenever the status is refreshed, so it survives the first automatic run and a daemon
  restart and ends with the next history entry (`tests/r4_boot_notice.rs`).

* **Messages on the firmware console** come in Arabic, English and German. A line whose letters the firmware's font does
  not have is left out (`ultar_slots::console::drawable`, asks `TestString`; loader and kernel, the "installer starts in 3 s" of a medium too); a text without any line the font can show is written as it
  is. On G1 (AMI) the Arabic line of the medium's kernel was a row of boxes (2026-12-23); whether that firmware answers `TestString` correctly
  is not checked on the device. Unit test `a_line_the_font_does_not_have_is_left_out`.

## Verification

### What is measured / tested

| Check | Result |
|---|---|
| `ultar-slots` unit tests | 21 (table incl. all bit flips, `plan_store`, records, GPT damage/duplicates/geometry, options) |
| loader host tests (`cd /tmp && cargo test --manifest-path <repo>/kernel/ultar-loader/Cargo.toml --lib [--features labor]`; from outside the loader's directory, see its `.cargo/config.toml`) | 52 with `measure` (2026-12-08, branch `offen/p3-systemfloor`); 48 (2026-12-08, with and without `labor`, both branches together; 23 on 2026-12-07): TPM anchor – every combination of variable (missing / value / unreadable) and TPM (absent / error / both indices / none / half made / foreign), the higher half wins and the lower catches up, a failing TPM never lowers, increments bounded per start; TPM commands byte for byte after TPM 2.0 Part 3 (ReadPublic, DefineSpace, UndefineSpace, Increment, Read, Write, WriteLock), answers incl. `TPM_RC_HANDLE` = not defined, any other code = error, cut answers, only exactly our attributes; rescue floor – record, forms of the variable, older refused, check only after a change, raise never lowers, fingerprint over size/head/tail; the new lines in three languages; rollback floor – missing variable = 0, only NV\|BS counts, runtime-made variable not taken, damaged/volatile/unreadable variable refuses, older refused, equal/newer start, only a confirmed start raises (trial does not), failed write starts and keeps the floor; `Start.confirmed`; 512/4096 B blocks, countdown + fallback durable, unrecordable trial not started, write cache lost before flush, torn write, start loop, rescue, backup GPT, missing/small BOOTCTL; signature: good/changed/unsigned/foreign key/wrong role/release key only/empty partition, trailer beyond the partition, short buffer, regular start → confirmed other slot (nothing written) → rescue, unconfirmed other slot not tried, changed trial kernel spends its 3 attempts, development key only in the laboratory build, build mark |
| `ultar-verity` (`kernsig`, `kerncert`, `pe`) | 40 tests in all (2026-12-08; 9 new for the chain: certified subkey, root certifying itself, role mask, version range and its bounds, foreign root, every changed certificate bit, forged root id, certificate of another subkey, revoked subkey/root, reserved bytes, old `UKS1` refused, role names). 31 on 2026-12-06, 11 of them new then: good with padding, every changed image byte, every changed trailer bit, foreign key / no key / forged key id, role, missing / truncated (cut by 1 … trailer + 2048 bytes) / not PE, malformed trailer, length, built-in keys (release key refuses a development signature), domain; `cargo build -p ultar-verity --no-default-features` |
| `startbild-signatur.sh` (QEMU TCG, OVMF, 2 cores) | 2026-12-08: `STARTBILD: ALLES OK (21 checks)` in 54 s with a built kernel (loader 284/489 ms) – the 17 below plus: kernel of a subkey certified by the development root for versions 5..9 starts; kernel A outside its certificate's range (`cert-range`) and kernel B under a foreign root's certificate (`unknown-root`) refused, the rescue image of a certified subkey starts. `secureboot.sh` the same day: `SECUREBOOT: ALLES OK (18 checks)`. 2026-12-06: `STARTBILD: ALLES OK (17 checks)`, about 2 minutes with a built kernel – good kernel starts; changed kernel A refused (`image-changed`), confirmed B starts, table unchanged; A changed + B foreign key → `RESCUE.EFI` starts, kernel `[boot] RETTUNGSMODUS`; unsigned kernels + changed rescue image → reasons, `no system slot can be started`, nothing started; trial of a changed B: 3 refusals, A starts, B not bootable; release loader refuses kernel and rescue image signed with the development key and prints no laboratory line |
| `ultar-update` | all previous suites + config (1) + `partctl` unit (3) + `tests/partition_backend.rs` (8): full cycle, fallback after 3 attempts, failed health check, power loss at **every** checkpoint of apply+commit, torn table write, refusals, legacy layouts, slot records |
| `cargo test -p ultar-update -p ultar-slots` | 273 passed, 0 failed – 3 of 3 runs (on 6e4854d) |
| rollback floor in QEMU (`secureboot.sh`, OVMF 4M, ONE writable copy of the variable store across starts) | 2026-12-07, part of `SECUREBOOT: ALLES OK (18 checks)`: confirmed v7 starts, floor raised, variable NV\|BS = 7 (read from the store with `virt-fw-vars`); signed v5 in the default slot refused (`older-than-floor`), confirmed B (v7) starts; trial of v9 starts, floor stays 7; confirmed v9 raises to 9; v7 refused afterwards, B starts; a variable with the runtime attribute and value 2^63 is ignored and replaced by NV\|BS = 7; a kernel the Secure Boot firmware refuses does not raise it. `startbild-signatur.sh` after the change: `STARTBILD: ALLES OK (17 checks)` |
| TPM anchor and rescue floor in QEMU (`secureboot.sh`, Secure Boot OVMF + swtpm 0.7, ONE swtpm state across starts, indices read and removed between starts with `tools/kern-test/tpmnv.py`) | 2026-12-08, part of `SECUREBOOT: ALLES OK (29 checks)` in 87 s with kernel built: new device → indices made with 0, confirmed v7 raises variable and TPM floor to 7, counter `0x22060014` and base `0x22062804` (written + locked); `RESCUE.EFI` v7 raises the rescue floor to 7, the same start again checks nothing; variable store cleared → v5 refused, confirmed B starts, variable restored to 7 from the TPM; TPM indices removed (`TPM2_NV_UndefineSpace` with the empty owner authorization) → v5 refused, indices made again with 7; both slots v5 and a genuinely signed `RESCUE.EFI` v5 → refused, nothing started; `RESCUE.EFI` v7 starts. Without a TPM the line `no TPM …` (rollback run). Loader time with TPM under Secure Boot (6 starts each, median of starts 2–6): `main` 1028 ms, with the anchor 964 ms (no difference beyond TCG noise; dominated by the firmware's TPM measurement of the kernel); the first start (making the indices, 7 increments, `RESCUE.EFI` read and checked once) 1334 ms against 1029 ms. |
| floor handed to the kernel + measured options (`secureboot.sh`, branch `offen/p3-systemfloor`) | 2026-12-08, part of `SECUREBOOT: ALLES OK (38 checks)`: the system floor runs of `verity-start.md` (loader floor 5 from the variable or raised at a confirmed start → system of index 3 refused with the floor copies gone) and the PCR 9 events of `secure-boot.md`; `startbild-signatur.sh` afterwards `STARTBILD: ALLES OK (21 checks)`. Loader host tests 52 (with and without `labor`): + `measure` (slot/verity/options texts, time stamp left out, floor in, longest options fit, slot entry and record read from the disk at 512/4096 B blocks); `ultar-slots` 28 (option `ultar.floor=`: round trip, malformed/repeated refused) |
| A/B gate in QEMU (`ab-test.sh`) | see below; all its kernels carry version 0, so the floor never rises there (not rerun after the floor, nor after `ultar.floor=` – it passes `ultar.floor=0`, the system floor stays the copies' value) |
| Loader time | entry → `StartImage` (TSC ticks passed in the load options, converted by the kernel: `[boot] slot a, loader N us`). Until 2026-12-05 the gate asserted a median < 50 ms; QEMU TCG without KVM on a shared 2-core host gave 10–45 ms per start (median ≈ 15–20 ms), reading 2 MiB through emulated NVMe and the firmware's `LoadImage` dominating. Since the start-image signature the loader reads and hashes the whole kernel (about 4.5 MiB, portable SHA-256, which TCG emulates slowly): `startbild-signatur.sh` measured 277–948 ms (06.12.2026), so the gate's budget is now a median < 1.5 s (`abtest.py` `LOADER_BUDGET_US`); the A/B gate of 2026-12-06 measured a median of 289 ms (min 238, max 522 ms over 15 starts). Not measured on hardware or KVM. |

The gate (`AB-TEST: ALLES OK (n checks)`): installation with `ultar-install-headless` under the service manager (the wizard and writing engine of `ultar-installer-ui`, A/B layout; `docs/integration/installer-boot.md`) on NVMe → slot A,
raw rules (running slot `EBUSY`, other slot writable + fsync, table readable) → `ultar-updated` +
`uupdate offline` + `apply` with a `.uup` from a FAT stick → trial start of B → confirmation →
release C whose kernel panics: 3 restarts, then B again ("returned to the previous version" in the
history) → release D that starts but never confirms: 3 attempts, then B (history) → release E: power
loss 2 s after the daemon is up (staging) and 0.3/1.5/4 s after "Installing the update" (table valid,
A not startable or E complete, a valid slot starts), then E applied and confirmed in A → release F
pending in B: 6 power losses 0…300 ms after the firmware reports "starting Boot…" (the loader's
read–decide–write–flush window; a valid table after each) → the device starts the slot the table
names (F confirmed, or given up if the cuts spent its attempts) → loader time.
Since 2026-12-05 (`offen/7.3-7.5-startkette`) the gate also runs the verified start and the trial watchdog: the
kernel is the laboratory kernel (`verity-labor`), every system image carries a verity area signed with the
development key and its root in the manifest; each slot start is checked `geprueft` with its signed version; a
changed byte in the confirmed slot B reads as `EIO` (other files read); 32 MiB read throughput with and without
verity is printed (`VERITY-MESSUNG`); D is no longer restarted by the gate but **hangs unconfirmed and is ended by
the TCO** each time (`ULTAR_PROBE_S=200`, `ULTAR_WDT_S=20`: restart after 241–243 s), then B again; release G (a
block changed after signing) ends each of its 3 trial starts at that block and the device falls back. QEMU runs
with `-global ICH9-LPC.noreboot=false`. Result 2026-12-05: `AB-TEST: ALLES OK (58 checks)` (QEMU 8 TCG, 4 shared
cores; loader median 20 ms). The first run found that a kernel panic before the heap is set up panicked again in
`trap::stop_details` (an allocation) until a double fault, so C's trial never restarted; `stop_details` now
writes without the heap.
Since 2026-12-23 part I (OFFEN-PLAN 7.26 d): the start that confirms a release runs once with every write of the disk logged
(QEMU `blklogwrites`); from the log the disk is put together as a power cut would leave it – what was not flushed in any
selection – before and after every write to the slot table and to the updater's floor files and at places in between, and
started again: the new release runs and is confirmed, the floor is never above what the table calls confirmed. On the host
`ultar-update/tests/power_loss.rs` and `r3_crash_walk.rs` stop at every step of the same path.

Since 2026-12-24 the cut inside the loader too (7.26, `secureboot.sh` part `floor_cut`): `tpmschnitt.py` stands between QEMU
and the swtpm and ends the machine after the n-th TPM command that changes NV memory. A new device's first confirmed start
(9 commands), the next release (2) and an anchor whose counter was removed (8), cut at every place (22 cuts, QEMU/KVM, server1): an
older kernel is refused from the moment the variable is written, and the next start has the floor in both halves. The same order
of commands runs in `anchor_tests.rs` as a model, each start cut at every command and the start after it again.
Before that date the loader only counted up, 64 per start: release numbers begin at 9010, so a new device's TPM reached its
floor after 141 starts, and until then a cleared variable store lowered it to what the TPM had. Devices with such a lag
catch up in the first start with the new loader.

Gate runs on 6e4854d, before the kernel's installer was removed (QEMU 8 TCG, OVMF 4M, 2 shared cores): `ab-test.sh` 3 of 3
`AB-TEST: ALLES OK` (44 checks each; 46 when no cut of E lands after its apply), 23–24 QEMU starts
each. Kernel gate `tools/kern-test/ci.sh` (`AB_TEST=0`, the A/B gate ran separately): 3 of 3 green
at `SMP=2` and 3 of 3 at `SMP=4` (18 checks each, incl. spawntest, weckertest and both
`ext4-durable.sh` runs). `ultar-check all`: ok, no baseline entry added (one `[[allow]]` in
`tools/check-layers.toml`, see Structure). The updater daemon keeps exactly one kernel right, raw devices
(`ultar-updated.rs`), which the A/B partitions need; without it the service runtime drops it.

Images in the gate are made root-owned with `debugfs` after `mke2fs -d` (`root_owned` in
`ab-test.sh`): `mke2fs -d` keeps the builder's uid, and on a non-root CI runner the updater then
refused its state and key directories ("could not read or write the storage"). Every tool the
gate needs is checked at its start (missing = failure, also in `ci.sh`), and when the daemon does
not come up the agent prints owner/mode/readability of every path the configuration names.

Self-test `ext4-durable.sh` (1 KiB and 4 KiB blocks): free space fragmented, 64 MiB + 18 MiB written with fsync,
hard stop, re-read byte for byte, extent tree checked, `e2fsck -fn` clean, a file larger than the free space
fails with ENOSPC.

The anchor in a hardware TPM: `python3 tools/kern-test/tpmnv.py --geraet [least floor]`, as root under the Linux of the same
computer (`/dev/tpmrm0`), reads both indices and judges them by the loader's attributes; nothing is written (`--selbsttest`: on a
swtpm, run by `secureboot.sh`; empty, half made, foreign indices and a floor below the one asked for are red).
**Device, 2026-12-25** (Beelink GTi15, Intel PTT, installed and started with a package of version 9018, read under Ubuntu):
`TPM of INTC`, counter 9019 (`0x22060014`), base 1 (`0x22062804`), `TPM-ANKER: ALLES OK (INTC, floor 9018)`.

The loader's write-back cut: kill points are timed from the firmware's "BdsDxe: starting" line; whether a cut
fell before, during or after the table write is not observable from outside, the gate checks the invariant (one
valid copy, correct start) after each cut.

Run 2026-12-06 (branch `offen/p3-startkette`, QEMU 8.2 TCG, 2 cores): with the laboratory loader and every kernel
(also the panicking one of C, inside the updates and on the medium) carrying a start-image signature of the development
key, `RESCUE.EFI` on the start partition: `AB-TEST: ALLES OK (58 checks)` in 21 minutes; `installer-e2e.sh` (graphical
installation, then the installed disk starts through the loader with the signed slot kernel): `INSTALLER: ALLES OK`.

After the removal of the kernel's installer the gate installs with `ultar-install-headless` (commit c26553c4);
the last recorded result is in `docs/STAND.md` (AB-TEST 44 checks, QEMU). On the Beelink the start through the
loader is seen in the start log (`start guard: start confirmed`, 2026-12-05); an update into the other slot, a
trial start and a fallback were not run on a device.

## Open

* OFFEN-PLAN P3.1 – Secure Boot: built and tested in QEMU, release signing built (`secure-boot.md`); enrolment on a device, real release keys, `dbx`.
* OFFEN-PLAN P3.3 – clearing both halves of the anchor (variable store and TPM) lowers the floor; on a hardware TPM the anchor is made and read
  (Intel PTT, 2026-12-25), a cleared variable store was only tried in QEMU.
* OFFEN-PLAN P3.5 – the rescue floor is only in the UEFI variable.
* OFFEN-PLAN P3.4 – key ceremony (offline root) by the owner; roots and revocation list change only with a new loader.

* OFFEN-PLAN 7.3a – owner's decision on the verified start (safe variant built), run on a device.
* OFFEN-PLAN 7.3d – the counter against older releases is not in a TPM or an EFI variable.
* OFFEN-PLAN 3.7d – the whole `ci.sh` was not run after the kernel's installer was removed.
