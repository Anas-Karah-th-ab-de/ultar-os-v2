# Installer boot mode – installation medium, installer session, first start

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-23 · reason of a failed remote installation on the medium and on step 1, Cancel and Ctrl+Alt+Del restart (QEMU/KVM) · life cycle test, power cuts and faults, repair without a screen, device scripts, branch `offen/prod-installer` (Linux, QEMU/KVM) · 2026-12-22 · checksum per block: head version 2, reads in one piece, branch `offen/inv-boot` (Linux, QEMU/TCG) · 2026-12-21 · `LAB_ROLLBACK_INDEX`, spec password scrubbed after reading (N-16), branch `offen/hw13-geraet-teil2` · 2026-12-19 · `TPM2_Shutdown` at power-off (OFFEN-PLAN 7.25): branch `claude/project-thread-8vaxn1` · 2026-12-14 · simpler installation medium (one boot entry, no key, /data in memory, USB read windows): branch `fix/installer-usb` · seal-e2e step 6 and the TPM lockout of killed starts: branch `claude/project-thread-s50cfd` on `main` 6b2548963 · 2026-12-13 seal-e2e without KVM: branch `fix/hw9-befunde` on `main` 023af35f9 · before: 2026-12-05 · checked against `integration/produktionsreife-1` fafa9ead (installer-e2e QEMU/TCG ALLES OK 2026-12-05) · Evidence: QEMU (`installer-e2e.sh`, `installer-disk.sh`, `ab-test.sh`; not run on a device)

## Purpose

How a machine started from an installation medium runs the graphical installer (`ultar-installer-ui`) under
the service manager, what the kernel gives the installer (whole-disk nodes, only in installer mode), how the
choices of the installation reach the installed system at its first start (`ultar-firstboot`), and how the data
partition is encrypted. The kernel has **no installer of its own**: it was removed on 2026-12-05
(`docs/architecture/kern-altlast-3.7.md`, S4); the kernel only offers the nodes and starts the session.

## Structure

### Installer mode: kernel, ultar-init, installer

Kernel (`kernel/ultar-kern/src/rawpart.rs`, `fs.rs`, `perm.rs`, `syscall.rs`, `procfs.rs`, `install.rs`, `main.rs`):
- Installer mode = started from a medium with the marker `\ultar-installer` (`efi::VOM_INSTALLER`). The medium is
  the **one** disk with a GPT partition `ULTAR-INSTALL`; with none or several nothing is offered.
- Nodes (only in installer mode): `/dev/ultar/disk/<device>` for every other block device (read/write, `lseek`
  END = size, unaligned writes read-modify-write, `fsync` = device flush) and `/dev/ultar/medium` (read only,
  `EROFS` for writing). `stat`: block device root:840, 0660 (medium 0440).
- Open needs the right `raw_device` **and** the installer's identity (euid 840 or group 840); root without the
  group is refused. The target disks are never mounted in installer mode (only the medium's file systems).
- Session: a marker line `session=init` makes the kernel start ultar-init with `/proc/cmdline` =
  `ultar.profile=installer` (new file); `session=console` gives the kernel console (only a test kernel has one, since 23.12.2026);
  without a line the kernel says that it has no installer of its own; the two keys restart and power off follow (until 05.12.2026
  the kernel's own installer ran here).
- Test `tools/kern-test/installer-disk.sh` + `user/installtest.c` (`INSTALLER-DISK: ALLES OK`, in `ci.sh`):
  normal start with two disks has no nodes and no profile; installer start has exactly one target, the medium
  is the boot disk (GPT with ULTAR-INSTALL) and not among the targets, refused for root without the group, for
  user 1000 with the right, for the group without the right; opens for uid 840 and for group 840 with the
  right; write/fsync/read back at the disk's end; medium read only.

ultar-init (`spec.rs`, `config.rs`, `main.rs`): boot profiles. A service file may have
`[profiles] <name> = "start" | "manual"`; without the table it belongs to `system` with its `manual` flag.
`manual` beside `[profiles]`, an empty table, more than 8 entries or bad names are refused. The active profile
is the last valid `ultar.profile=` of the kernel arguments, default `system`. Shipped: logd, bus, devd, seat
start in both; compositor `system = "manual"`, `installer = "start"`; `installer.toml` (only `installer`:
`ultar-installer-ui --source /dev/ultar/medium --disks-dir /dev/ultar/disk --report`, user 840, right
`raw_device`, console); `firstboot.toml` (system, oneshot, root, raw_device + file_admin). Bus: listener
`installer.sock=system.installer` (group 840), policy `devices.list/switch/rescan`.

Installer (`platform/ultar-installer-ui`): `--disks-dir DIR` (each entry a disk, max 32), `--report` (one line
per change of step, focus and Next state with its blocking reason key – never typed text; plus "installation
written|failed"). Every console line of `ultar-installer-ui` and `ultar-firstboot` goes out in ONE `write`
(`eprintln!` writes the line end apart; a `[ultar-init …] ready devd` written in between once split the first
report, and `installer-e2e` – which reads whole lines only – waited in vain: CI run 47512041584). New bin `ultar-firstboot` + `src/firstboot.rs`: reads the `UIAN` record from ULTAR-BOOTCTL,
checks every value (user name rules of authd, Argon2id PHC only, display name bounds), writes the account file
atomically unless one exists, then wipes the record; `--list` prints the accounts. Unit tests incl. a
fixed-seed fuzz of the record.

### Installation medium: one boot entry, no key, nothing written to the stick (since 14.12.2026)

* **One entry in the firmware's boot menu.** The medium carries two FAT partitions: `ULTAR-INSTALL` (the
  installer kernel as `\EFI\BOOT\BOOTX64.EFI`) and `ULTAR-EFI`, the start partition the installer copies to the
  target. Both carried a boot file, so firmware menus offered "Partition 1" and "Partition 2" (Beelink F7), and
  Partition 2 started the A/B loader on a medium without an installed system. `ULTAR-EFI` is now **parked** on the
  medium: the first byte of its FAT boot sector (the x86 jump `0xEB`/`0xE9`) is inverted
  (`tools/release/esp-park.py hide|show|state`, `ultar_slots::park`). The builders park it after `gptimg.py`
  (`make-vmware.sh`, `sign-chain-staging.sh`, `installer-e2e.sh`, `ab-test.sh`, `test-authenticode.sh`); the
  signing scripts open it around their mtools steps and park it again (`authenticode.sh` `sb_esp_open/close`,
  `sign-verity.sh`), `sign-chain-staging.sh` refuses a released medium that is not parked; the installer's writing
  engine unparks the copy on the target (`engine/write.rs` `unpark_esp`, test
  `the_parked_start_partition_of_the_medium_is_opened_on_the_target`). The kernel's own FAT reader and mtools read
  a parked FAT (they check only `55 AA`); EDK2's FAT driver does not mount it (OVMF, G2 14.12.2026: open medium
  starts, parked one is not offered). The Beelink's AMI firmware still lists "Partition 2" (by partition, whatever its
  type and content), but nothing starts from it. On the medium `ULTAR-EFI` also has the Linux data type, not the EFI system type (the
  installer gives the copy on the target the EFI system type, `ultar_slots::install` layout).
* **The installation starts without a key.** On a medium beside an installed disk, `efi::kettenstart` waited
  3 s for "i" and otherwise started the installed system – on the Beelink the installer hardly ever came up.
  Now the installation starts; **S** within 3 s starts the installed disk.
* **`/data` of the medium lives in memory** (`fs::nur_ram`, `efi::VOM_INSTALLER`): the medium's `ultar-data`
  is not mounted; writes to the stick's ext4 had failed with ENOSPC/EIO on G1, and the medium stays unchanged
  (its signature too).
* **USB sticks are read in 32-KiB windows** (`gen_xhci` `UsbDisk::read_fenster`, 2 MiB cache, written windows
  dropped): the file systems read in 4-KiB pieces, one Bulk-Only command (~3.6 ms on G1) each – 0.5 MB/s, the
  installer session needed minutes and logd ran into its ready timeout (G1 14.12.2026, counter line
  `[usb-disk] in 10000 ms: 1216 commands, 4659 KiB, 4424 ms in them`). Bulk-Only transfers match their own TRBs,
  a failed phase gets Reset Recovery (Stop/Reset Endpoint, Set TR Dequeue, CLEAR_FEATURE(HALT), BOT reset) and up
  to three tries; the counter line prints every 10 s while the stick is read.

### Remote installation (since 14.12.2026)

Installing a machine without anyone at its screen (no camera, no keyboard bridge): the medium carries a spec file
`ultar-fern.conf` on its `ULTAR-INSTALL` partition (`tools/release/fern-stick.sh put <stick> <spec>`, from any Linux
host). `installer.toml` starts `ultar-installer-ui … --auto ultar-fern.conf`: it looks for the file at `/boot/efi/`,
`/` and `/media/*/` (where the kernel mounts the medium's FAT partitions) and, when it is there, installs from it
with the headless path (`headless::install`, the same wizard and writing engine; data unencrypted as with
`ultar-install-headless`) and restarts over the bus (`init.power`). Without the file the graphical installer opens as
before; a spec that is refused or a failed installation (nothing is written before the wizard confirmed) is logged
and the graphical installer opens.

**When it does not install** (since 2026-12-23): the same lines as on the console – spec found, TPM, every disk with its
partition names, the steps, the reason – go at once into `ultar-fern.log` beside the spec, and step 1 shows the reason
(`installer.remote.*`, ar/en/de). The kernel writes a file of `ULTAR-INSTALL` only at its own length, so
`fern-stick.sh put` and `tools/geraet-lebenszyklus/vorbereiten.py` put 4 KiB of spaces there first; without that file
there is no log. Each start of the medium adds its lines: a medium started twice is refused the second time (its
password line is blackened), and only the first start's lines tell why. Never a value of `password` (`remote_log::Log`). Read it with
`fern-stick.sh log <stick>`; `auswerten.py` copies it. Test: `FEHLT=1 G1=1 FERN=1 tools/kern-test/installer-e2e.sh`
(CI job `installer`).

**Medium below the rollback floor** (since 2026-12-23): the loader would refuse the installed kernel, after the disk had
been erased. The medium's kernel reads the floor in force with the loader's own rules (`ultar_loader::{floor, anchor,
tpm}`: UEFI variable and TPM, nothing is written) before ExitBootServices and shows it at `/sys/kernel/ultar/floor`; the
installer compares it with the version in the medium's slot kernel while planning (`engine/floor.rs`) – installing,
repairing and the remote path alike: `installer.repair.older`, no confirmation possible. No floor or no version on
the medium: as before; nor does it stop when the loader's floor is unreadable. Test: `UNTER=1 FERN=1`
`tools/kern-test/installer-e2e.sh` (not in CI), `tests/repair.rs`.

**Leaving the installer**: the medium's session holds nothing but the installer, so "Cancel installation" restarts the
machine (`init.power`), closing the window asks the same question, and Ctrl+Alt+Del restarts in order from PID 1
(`ultar-init` `cad.rs`, only in the profile `installer`; also while the disk is being written – the target is then
incomplete, as after a power cut); when the service manager itself no longer answers, the machine restarts after 60 s
anyway. An installer that ends by a fault (its own, the compositor gone, the restart refused) is started again
(`restart = "on-failure"`); after a crash loop Ctrl+Alt+Del is left. Before the
first byte the installer sets the mark `/run/ultar/installer/writing` (memory, `remote_log::Begun`): started again after
a fault, its Cancel says that the target is partly written, not that nothing was (`ABSTURZ=1 FERN=1`). Before, Cancel left an empty screen and only the power switch helped (G1, 2026-12-23).

Guard against the wrong disk: the remote installation needs `require = <partition name>` – the target must hold a
partition of that name now; `disk = *` with `erase = *` picks the one offered disk that holds it (none or several:
nothing is installed). For a machine with an old Ultar disk beside another system: `require = ultar-data`. The disk
names of the medium need not be known (Linux and the Ultar kernel number NVMe disks differently).

The spec holds the account password in clear text: take it off the stick afterwards (`fern-stick.sh remove`); the
installed system gets only its Argon2id hash. `ssh_key` in the spec is an allowed key of the developer access, `ssh = on`
switches that access on at the first start (port 2222; otherwise only the server edition does); since 15.12.2026 the
port opens in that first start (the kernel looks at the switch every 2 s until it started the listener, `ssh.md`), before
only from the second. `remote = on` (only with `ssh = on`, else without effect) also stores `sharing.remote_control` =
true at the first start: a test machine of the owner is driven over SSH (`fernbild`, `tippen`) without a person
switching it on after every installation; unit test `remote_control_only_together_with_the_developer_access`. `lock = off` (16.12.2026) stores `users.auto_login` = the account: the account service lets it sign in by itself only
on an encrypted, opened data partition or under a laboratory kernel (`/proc/ultar/verity` says `bau labor`, never shipped);
unit tests `automatic_sign_in_names_the_first_account`, `a_laboratory_kernel_allows_automatic_sign_in_on_plain_data`.
`encrypt = labor` encrypts the data with the device chip and the known laboratory PIN (`ultar_slots::seal::LAB_PIN`); a
laboratory loader enters it by itself when the start partition carries `\ultar\labor-pin`, every later question goes to
the person (unit test `a_laboratory_start_answers_only_the_first_question_with_the_laboratory_pin`). Without it the data
stays plain as before (Ubuntu beside it can still read logs and copy a model in). Test: `FERN=1 tools/kern-test/installer-e2e.sh` (in `ci.sh` as INSTALLER-FERN) – no key pressed, the disk
with the old `ultar-data` is installed, a second foreign disk stays byte for byte unchanged, the installed disk starts
alone with the account. Unit test `the_target_holds_the_required_partition_and_star_picks_the_only_one`. Device G1 (14.12.2026): installed
twice this way from Ubuntu over SSH (stick written, spec beside it, BootNext), the Ubuntu disk untouched.
A medium for the owner's own test machines: `make-vmware.sh INSTALLER_IMG=1 LABOR=1` (laboratory kernel and loader,
signed with the development key; never published). `LAB_ROLLBACK_INDEX=<n>` (only with `LABOR=1`, not below the
tree's version) signs kernel, `RESCUE.EFI` and verity area with `<n>`: for a machine whose loader floor stands above the
tree's version (G1 since 2026-12-20: 9014, `integration/boot-ab.md`). Device G1 2026-12-21: medium with 9014 installed
unattended in about 1.5 min, `[verity] Untergrenze 9014 vom Lader`, slot a verified.
Up to branch `offen/hw13-geraet-teil2` the spec stayed readable after the installation: the installed system mounts the
stick's FAT partitions (`/media/…`, files 0755) and any local user read the password line (G1 2026-12-21, uid 851;
`security/VULNERABILITY-REGISTER.md` N-16 – N-16, not N-14, which SEC-7 #203 uses). Since that branch
`ultar-installer-ui` overwrites every `password = …` line in place with a comment of the same length right after reading
the spec (`headless::scrub_spec`, synced), so the medium no longer holds the password and does not install twice
(host tests). Device check G1 2026-12-21: negative at first – the kernel kept every write to a FAT mount in its RAM
layer, the line stayed on the stick; since then the kernel overwrites a file on the medium's `ULTAR-INSTALL`
partition in place when the new content has exactly its length (`fs::medium_overwrite`; any other FAT write stays in
RAM) – device check of that pending. `fern-stick.sh remove` after the installation stays good practice.

### Installation without a screen (test tool)

`ultar-install-headless --source PATH (--disk PATH=NAME | --disks-dir DIR) --spec FILE` (bin of
`platform/ultar-installer-ui`, module `headless`): the graphical installer's `Wizard` and writing engine, fed
from a spec file (`disk`, `erase`, `user`, `password`, optional `lang`, `keyboard`, `timezone`, `full_name`,
`device`, `ssh_key`; unknown or repeated keys are refused). The target is erased only when `erase` repeats the
name under `disk`. It is a **test tool**: no product image carries it, people install with
`ultar-installer-ui`, which is unchanged. `tools/kern-test/ab-test.sh` uses it: the medium's marker has
`session=init`, the medium's system carries ultar-init and one service (`install-headless.toml`, profile
`installer`, user 840, right `raw_device`, console) – the same identity and right as the graphical installer,
no compositor, no bus. Lines: `[install-headless] step=…`, `written N %`, `installed: A/B layout, 7
partitions, slot A active` or `failed: …` (each line one write, never a value from the spec). The kernel's own
installer is gone (05.12.2026, `docs/architecture/kern-altlast-3.7.md` section 6): a medium without a
`session=` line gets a line on the screen that says so, then the two keys restart and power off (a test kernel: its console). `tools/vm/make-vmware.sh` (the machine with a
preset account) runs `ultar-install-headless` on the build computer, straight into the disk file.

## Behaviour and limits

### Installation flow, encryption, restart, first start

1. **End-to-end installation.** `tools/kern-test/installer-e2e.sh` builds a medium whose
   marker asks for the installer session, boots it with an empty NVMe disk on VMware-like hardware and drives
   `ultar-installer-ui` by keys through the QEMU monitor (all 16 steps incl. typing the account step), presses
   **Restart** on the last step, waits for the machine to restart and then starts the installed disk alone:
   `ultar-firstboot` creates the account, the check service lists it. Gate `INSTALLER` of
   `ci.sh`, run by the GitHub job `installer` together with the ways it can go wrong (`ci.sh --lauf installer`).
   The test's account check needs a right to read the account file
   (mode 0600, owner authd) – it has the right `file_admin`, like `ultar-firstboot`. The VMware machine for the installation: `INSTALLER_IMG=1 tools/vm/make-vmware.sh` writes `out/vmware/UltarOS-v2-installer.zip` (medium as SATA disk, empty NVMe target, README); GitHub workflow `Installer image` builds it on demand.
2. **Encryption with a passphrase.** Rule "keine eigene Krypto": every primitive is a
   reviewed RustCrypto crate (`aes`, `xts-mode`, `argon2`, `pbkdf2`, `sha2`); our code only lays out the
   on-disk format.
   - `system/core/ultar-luks`: writes and opens LUKS2 as cryptsetup does (both header copies with sha256
     checksum, one Argon2id keyslot – 256 MiB, 4 passes, 4 lanes –, AF split with sha256, pbkdf2-sha256
     digest, segment `aes-xts-plain64`, 512-byte sectors, data at 16 MiB). Other volumes (other ciphers,
     4 KiB sectors, integrity, reencryption) are refused, never misread.
   - Installer: with "passphrase" the data partition gets 16 MiB more (whole disk) or must have them
     (beside / manual, else `installer.reason.space`); it receives the header and the medium's data
     encrypted, every chunk read back.
   - Kernel (`kernel/ultar-kern/src/crypt.rs`): a data partition with a LUKS2 header stays locked,
     `/sys/kernel/ultar/crypt` reads `locked`, the header is readable (never writable) as
     `/dev/ultar/part/ultar-data`. The kernel never sees the passphrase: root with the raw-device right
     writes `open <offset> <master key>`; the kernel maps the segment (AES-NI and the SHA extensions
     where the processor has them, `drivers/kernel/krypto-ni`, on XMM registers that the entries of the kernel save;
     software elsewhere; the kernel log says which) and mounts it as `/data` only if an ext4 is behind it (wrong key: `EKEYREJECTED`).
     Key hygiene: the key copy of the control write and the hex/raw key are overwritten right after
     use; the AES key schedule is cleared when it is dropped and wiped
     before every power-off and restart, after which the mapping refuses every access.
     Speed: the ext4 code keeps the group descriptor blocks it has read (up to 1 MiB) and updates
     them on every write, so lookups and allocations no longer read them from the disk each time.
   - Start: ultar-init runs the graphical unlock screen `/usr/bin/ultar-unlock` (platform/ultar-unlock)
     before anything writes to `/data` and before the services (not on the phone, which uses
     `ultar-secure`/cryptsetup). It draws with the UI toolkit straight onto the framebuffer (look of the
     lock screen, language of the installation, Caps Lock warning) and reads the keys from the input
     devices – while they are open the kernel hands keys only to them, never to the console. The
     strokes are kept as key codes and tried as text in every keyboard layout (Arabic, English, German;
     the installation's layout first), so a passphrase typed in any layout at installation opens.
     Language and keyboard come from an `ultar-start` token in the LUKS2 header (cryptsetup keeps and
     ignores it). Without framebuffer or keyboard (exit 3) or when the screen fails, `ultar-luks unlock`
     asks on the console without echo.
   - Size: on a whole disk the data partition takes the rest of the disk; after the copy the medium's
     ext4 grows into it with `system/core/ultar-ext4grow` (offline like resize2fs: new groups
     BLOCK_UNINIT/INODE_UNINIT, reserved descriptor blocks, resize inode, backups) – plain or through the
     decrypted view of the LUKS2 segment. The kernel's ext4 writer also takes inodes of
     INODE_UNINIT groups. Growth is bounded by the reserved descriptor blocks: 8 TiB (`resize=` in
     `make-vmware.sh`; until 23.12.2026 mke2fs' default, 512 GiB, so a 930-GiB disk was used by half); a
     layout it does not know is left as it is.
   - Tests: unit tests of ultar-luks; `tools/kern-test/luks-interop.sh` (cryptsetup 2.7 and dm-crypt read
     what ultar-luks writes and the reverse); `tools/kern-test/crypt-data.sh` (the kernel decrypts what
     dm-crypt encrypted and the reverse, once with AES-NI and once on a processor without it, e2fsck clean, no plain text on the disk; `ultar-luks unlock` on
     the serial console: wrong passphrase refused, right one mounts `/data`, nothing echoed); installer
     `installs_encrypted_data_as_luks2`; the graphical screen in QEMU (crypt-data.sh part 3: drawn on
     the framebuffer, keys through the PS/2 keyboard, wrong passphrase refused, right one mounts
     `/data`); renders of every phase in ar/en/de (`platform/ultar-unlock/tests/screen.rs`); growth
     against e2fsck, debugfs and a Linux loop mount (`ultar-ext4grow/tests`), the kernel writing into
     grown groups (`tools/kern-test/ext4-grow.sh`), installer whole-disk installs plain and encrypted
     (`platform/ultar-installer-ui/tests/grow.rs`). All scripts are in `tools/kern-test/ci.sh`.
   - Limits: the key schedule stays in kernel memory until power off; the kernel's ext4 allocator reads
     one descriptor block per group it looks at (slow on very large disks once the first groups are
     full, correct).
   - **Checksum per block (P3.6, decision of the owner 2026-12-21).** An encrypted `ultar-data` gets, by default
     (`Plan::integrity`), an HMAC-SHA256 mark (16 bytes) per 512-byte sector over the sector number and the
     ciphertext, with a key derived from the master key (`system/core/ultar-integritaet`). Layout behind the LUKS2
     metadata: sector 0 a head (`ULTINT01`, usable sectors, HMAC), then groups of 16 data sectors and one mark sector
     with two marks per data sector (new and previous). **Power cut (since 2026-12-23, OFFEN-PLAN 7.34 c):** a disk with a
     volatile write cache may make any selection of what it got since the last flush durable, in any order, so the write
     path (`ultar-integritaet/src/schreiben.rs`) keeps one rule: every version of a sector that can be on the medium
     fits every version of its entry that can be there. Written over: marks (new, previous), **flush**, data. Never
     written (entry of zeros, reads as zeros): data, **flush**, mark. Written over twice without a flush in between: one
     more flush first. After opening, a group is read and its valid mark found out before it is first written over, so
     any number of cuts in a row is fine too. **Blocks of a new or grown file (since 2026-12-25):** nothing names them before the
     journal's commit, and the commit flushes first (`kernel-ext4.md`, „Neue Blöcke in einem Durchgang“), so their data and
     marks go out together without a flush of their own (`schreiben_neu`, `driver::write_new`). A cut before the commit can leave
     blocks unreadable that are free; no file and no metadata block is ever among them (`stromausfall.sh` checks exactly that
     against `dumpe2fs`). Reading such a partition out on another system therefore needs `ultar-luks decrypt --weiter`: it writes
     zeros for sectors whose mark does not fit and names them, without the switch it stops at the first. The format did not change; an older kernel reads such a partition and the
     other way round. Before, there was no flush (sectors became unreadable, never silently wrong);
     since head version 2 (2026-12-22) the tweak of a data sector lies outside every segment without checksums, so the
     ciphertext reads only together with its head and marks (version 1, laboratory images of 21/22 December, is still read);
     data and marks of up to 15 groups are read with one command, a write over existing blocks goes out in two passes with one
     flush between them, the pieces of a pass together (up to 32 commands at once on NVMe); 1/17 ≈ 5.9 % of the space. The kernel
     (`crypt.rs`) finds the head when `/data` is opened (TPM or passphrase), checks every mark before decrypting,
     refuses a changed sector with `EIO`, logs `[integritaet] /data: Block N veraendert` and counts it in
     `/proc/ultar/integritaet`; a head that does not verify keeps `/data` closed (`EKEYREJECTED`). The installer
     writes head and marks while copying (every chunk read back through them) and grows the file system to the usable
     size through them; `ultar-luks format --pruefsumme` and `decrypt` do the same on the host. Limits: Linux
     `cryptsetup` still opens the header with the recovery key, but the data segment is not a plain dm-crypt
     volume any more (`ultar-luks decrypt` reads it); resetting a sector by exactly one write, resetting the whole
     partition, or emptying a mark entry (the sector then reads as zeros) is not detected. Older installations without the
     head stay as they are. Tests: `ultar-integritaet` (25; `tests/stromausfall.rs` cuts before every single command and checks every pair of
     versions of data and mark sector, counter-check with the old order), `tools/kern-test/stromausfall.sh` (QEMU, below), `ultar-luks` `pruefsumme`,
     installer `tests/integritaet.rs` and `tests/grow.rs`, `tools/kern-test/crypt-data.sh` part 4 (QEMU: head found,
     a changed block refused and counted, throughput with and without; green on 2026-12-21 under QEMU/KVM on the
     build server: block 12946 refused and counted; 32 MiB written with `fsync` 6.90 s with / 5.66 s without (+22 %),
     read cold 4.30 s / 3.52 s (+22 %), one run each, not measured on a device; runs under KVM
     on 2026-12-22, 32 MiB, before the reads in one piece: written 1.22 s / 0.65 s (+88 %), read 0.94 s / 0.69 s
     (+36 %); CI run 51166161994: 12.56 s / 1.32 s and 1.14 s / 0.91 s – single runs scatter widely).
     **Cost (OFFEN-PLAN 7.34 d), `tools/kern-test/schreibtempo.sh`,** QEMU/KVM on the build server 2026-12-23, NVMe device,
     `cache=none` (a flush is a real one of the host's SSD, about 2 ms), median of 3 runs; the device: below the table:

     | Work on `/data` | without marks | marks, no flush (before 7.34 c) | marks with flush (now) |
     |---|---|---|---|
     | 64 MiB new, written and `fsync` | 37 MiB/s | 26 MiB/s | 23 MiB/s |
     | the same file written over | 21–23 MiB/s | 16 MiB/s | 14 MiB/s |
     | new file of 4 KiB with `fsync` | 7.6 ms | 10.7 ms | 33.5 ms |
     | 4 KiB at a random place of a 1-MiB file, `fsync` | 26.5 ms | 44.6 ms | 51.4 ms |
     | 64 MiB read cold | 39 MiB/s | 43 MiB/s | 39 MiB/s |

     The small file pays one flush per metadata block (bitmap, descriptor, superblock, inode, directory …). Collecting them under
     one flush was not possible while the kernel wrote ext4 without a journal: the flush per write kept those blocks in order
     on the medium. Since 2026-12-23 it writes them through the journal (`kernel-ext4.md`), in one piece and one flush.
     `stromausfall.sh` over 60 states each: before 7.34 c, 41 with an unreadable sector; then none, but 47 with leftovers for
     `e2fsck`; with the journal none of either.
     Kernel before and after in turns, three rounds each under other load of the build server (medians, without / with marks): new
     file of 4 KiB with `fsync` 12.3 / 46.3 ms before, 11.4 / 15.6 ms after; 4 KiB at a random place 55.6 / 62.3 ms before,
     40.4 / 55.2 ms after; the 64-MiB file written over 15 / 13 MiB/s before, 18 / 14 MiB/s after.
     **On the device** (Beelink G1, 2026-12-25, installed image from 91c1bbad3, `/data` encrypted and with marks, median of three):
     64 MiB new 605 MiB/s, written over 785 MiB/s, new file of 4 KiB with `fsync` 2.9 ms, 4 KiB at a random place 3.6 ms, 64 MiB
     read 591 MiB/s. A file of 22.9 GB copied from the other disk: 263 MiB/s, meanwhile „Files“, editor and „Images“ opened in
     0.13 to 0.31 s (on 2026-12-24, before new blocks went out in one pass, „Files“ took up to 19.3 s under such a load).
   - **Sealed data key (VS-1, V-05).** The graphical installer always encrypts `ultar-data`; only the
     headless installer (test and developer images) stays plain. Choices: *device chip* (default, only
     offered when the machine has a TPM 2.0, read from `/sys/kernel/ultar/seal`) or *passphrase*.
     With the device chip:
     - The installer asks a PIN (6–16 characters, twice), creates a recovery key (48 random digits in 8
       groups of 6, shown on the Install and Done pages) and makes it the LUKS2 keyslot passphrase
       (without dashes). It writes an enrolment record (`USEAL`, PIN, data offset, 64-byte master key,
       CRC32; `ultar_slots::seal`) into ULTAR-BOOTCTL at 160 KiB.
     - At the next start the loader (`kernel/ultar-loader/src/seal.rs`, `sealfw.rs`), before it loads any
       image, defines TPM NV index `0x0180554E` (POLICYWRITE|WRITEALL|POLICYREAD|READ_STCLEAR, no NO_DA)
       with authValue = PIN and authPolicy = PolicyPCR(SHA-256 PCR 0, 2, 4, 7) + PolicyPassword, writes
       offset + key and zeroes the record (fail-closed: zeroed even when sealing fails).
     - Every start: the loader compares the policy of the current PCRs with the index's authPolicy. Equal
       → it asks the PIN on the console (3 tries; the TPM's dictionary-attack lockout counts every wrong
       one), reads the key and locks the index for this start (NV_ReadLock). Different → "start chain
       changed", no PIN is asked and no lockout strike is spent.
     - The key goes only to the verified slot kernel: a UEFI protocol (`ULTSEAL1`, GUID
       `55c0a1e5-5ea1-4d0b-9e1a-756c74617231`) on the kernel's image handle, uninstalled and wiped after
       start; the rescue image never gets it. The loader sets `MemoryOverwriteRequestControl` so the
       firmware clears RAM after an unclean reset. The kernel takes it after KASLR, opens the mapping in
       `crypt::found` and wipes the copy; `/sys/kernel/ultar/seal` says `none|key|changed|tpm-locked|
       wrong-pin|tpm-failed|rejected` and `tpm|no-tpm`.
     - Otherwise `ultar-unlock` / `ultar-luks unlock` asks the recovery key (with or without dashes) and
       afterwards a new PIN twice; it writes a new enrolment record over `/dev/ultar/part/ULTAR-BOOTCTL`
       that the loader seals at the next start.
     - Why PCR 0/2/4/7 and not 9: PCR 4 holds the loader (measured by the firmware, the seal step runs
       before any LoadImage), PCR 7 the Secure Boot state and keys, 0/2 firmware and option ROMs. The
       loader itself checks the kernel's signature and version floor, so a kernel update needs no
       re-seal; PCR 9 changes with every update.
     - What another system sees: an ext4 nobody can read (LUKS2 AES-XTS); a foreign boot medium or OS
       changes PCR 4 (or 7), so the TPM refuses the index without asking the PIN; the PIN alone opens
       nothing without that TPM; the disk taken out needs the 48-digit recovery key.
     - Reading on purpose from another system: the partition is plain LUKS2, so whoever has the recovery
       key (digits without dashes) or the passphrase opens it with `cryptsetup open` on Linux; the PIN
       opens nothing outside this machine (installer test
       `another_system_opens_the_data_with_the_recovery_key`). The graphical installer offers no
       unencrypted installation: sharing is the owner's act with the key, not a property of the disk.
     - Limits: the policy session is unsalted (PIN and key cross the TPM bus in plain text: a bus probe
       on the board can read them); the enrolment record lies in plain text on ULTAR-BOOTCTL between
       installation (or re-seal) and the next start, flash may keep copies of it; any firmware update,
       Secure Boot key change or new loader asks the recovery key once; no attestation to a server.
     - Tests: `cargo test` of `ultar-loader` (`seal_tests.rs`, against swtpm when installed: enrol,
       unseal, read lock, wrong PIN, lockout, foreign PCR 4 → changed, password and owner reads refused);
       `tools/kern-test/seal-e2e.sh` (OVMF + swtpm + loader + kernel + LUKS2 made by cryptsetup:
       enrolment, wrong then right PIN, release loader as foreign program → changed, tpm2-tools as other
       OS refused, Escape, a weakening switch on the start partition (no PIN, recovery key; switch removed →
       PIN opens again, SA-3 N-02); since 2026-12-19 (OFFEN-PLAN 7.25/7.26 c) the starts end with `aus` and the
       kernel sends `TPM2_Shutdown(CLEAR)` (`kernel/ultar-kern/src/tpm.rs`: FIFO/TIS or CRB from the ACPI table
       TPM2, at power-off and restart, never after a kernel stop); the test checks the dictionary counter: the
       wrong PIN counts once, orderly starts with the PIN leave it unchanged, a start cut off after the PIN
       (QEMU killed) counts once, the lockout authorization clears it – 27 checks, with `tpm-tis` and with
       `SEAL_TPM_DEVICE=tpm-crb` (both in `ci.sh`; QEMU/TCG 19.12.2026); its QEMU runs without KVM unless `SEAL_KVM=1` - under `ci.sh`'s KVM wrapper the
       firmware on .68 often found no TPM, 13.12.2026); installer `installs_with_the_device_chip_and_leaves_the_enrolment_record`;
       `tools/kern-test/installer-e2e.py` installs with swtpm and checks that the first start opens
       `/data` with the sealed key.
3. **Restart after the installation.** Done → Restart asks the service manager over the bus
   (`init.power` with `Reboot`; the policy gives `system.installer` `init.power` and the pseudo method
   `init.shutdown`, the installer runs only in the profile `installer`). ultar-init ends every service in order,
   unmounts and restarts the machine. The installer prints `[installer-ui] restart requested` before the call
   (init may end it before the answer arrives) and `restart not possible: …` when the call fails; then it
   only ends (status 0) as before. Two kernel faults kept ultar-init from ever reaching the restart and are
   fixed (`weckertest`): a connection still queued at a listener that went away (here: the bus client
   reconnecting while busd ended) never saw end of file, and `SO_RCVTIMEO` was ignored, so the client's
   greeting waited forever and `BusLink::stop` never returned.
4. **All choices are applied at the first start.** `ultar-firstboot --settings-dir /data/ultar/settings --install-dir /data/ultar/install`
   (`src/firstboot_settings.rs`) stores `region.language`, `region.keyboard.layouts/active`,
   `datetime.timezone.name` (+ `datetime.timezone.automatic = false`, only together with a valid name),
   `accessibility.large_text/screen_reader` and `sharing.device_name` in the settings service's own store
   format: every key resolved and checked against the seed schema, the file chosen by the key's scope
   (`system.toml` / `user-default.toml`), written atomically; a value already stored is kept, a damaged file is
   left for settingsd to quarantine, a refused value is reported, nothing of this fails the start (the account
   must not be lost). Edition, components (only known ids), codecs and "updates during the installation" go
   into `selection.toml` (`pending = true`) for the Store/update service, which install them once online (the
   medium carries no component packages). With the component "assistant" (offered since 21.12.2026, UI-5,
   OFFEN-PLAN 5.14c; boards InstallerModelTier, InstallerModelSource) "Next" on step 8 shows two pages first: the
   sizes of the signed model packs found on the stick (`ultar_modelpack::find` below `/media`, trusted keys
   `/etc/ultar/trusted-keys`; how each fits from memory, graphics and the largest disk, one that does not fit
   disabled with the reason, the best preselected) with the switch "Hey KM", then the source (the stick only where
   it holds the chosen pack, the Ultar server, later). The choice goes into `selection.toml` as
   `[models] pack, source = stick|net|later, voice` (pack ids that are not plain are left out); nothing is loaded in
   the installer (ADR adr-modellpakete §7). Since 21.12.2026 the first start acts on it: `ultar-modeld` installs a pack
   chosen from the stick once, signature-checked, without a second question, and `ultar-voiced` switches "Hey KM" on
   ([ultar-modeld.md](ultar-modeld.md)); `firstboot` leaves the record owned by root, mode 0644 (the services trust it
   only so). `installer-e2e` puts a small pack signed with a throw-away key on a "stick" below `/media` of its test tree
   and fails unless step 8 showed both pages (the report line names them: `step=ComponentsTier`,
   `step=ComponentsSource`; QEMU/TCG on 192.168.10.163, 21.12.2026: `INSTALLER: ALLES OK`, both pages shown). The headless
   installer leaves the assistant out, as before. The log line `[firstboot] settings stored=… kept=… refused=[…]
   damaged=[…] selection=…` names keys only, never values. In the installation image authd **and settingsd**
   start after firstboot (`make-vmware.sh`); settingsd adopts the files at its start (init's `dirs`).
   `installer-e2e.py` checks the line (8 values from the defaults, nothing refused or damaged, selection
   written). Unit tests: right file per scope, settingsd's `Store::open` reads them without a notice, kept and
   damaged files, refused values, hostile component text. **The Store shows them:** the chosen
   components also go to the setting `apps.install_selection` (their Store catalogue ids,
   `Component::catalog_id`, checked against the shipped catalogue in a test). The Store follows it like
   `updates.*`: Discover names how many are still missing (info bar) and their cards carry the accent badge
   "Chosen at installation"; each is installed from its app page with its rights shown (APP-RULES §3 – no
   silent bulk install). The Store only reads the setting (`settings.get`, no new bus right); installed or
   unknown ids drop out by themselves. `installer-e2e` expects 9 stored values.
5. **Account file.** `ultar-firstboot` writes the account in authd's file
   format (`/data/ultar/auth/users`, header `#ultar-auth crc32=…`, `user <name> admin=1 display=<hex>
   password=<argon2id phc> pin=-`, owner 813 = authd's id). The installer profile does not start authd
   (the installer does not need it: the password is hashed by the installer itself).
6. Ids: `installer = 840`, `authd = 813` (`rootfs/etc/ultar/ids.toml`).

## Verification

All in QEMU, none on a device:

* `tools/kern-test/installer-e2e.sh` (`INSTALLER: ALLES OK`; `ci.sh --lauf installer`, GitHub job
  `installer`) – the whole installation driven by keys, restart, first start with the account; expects 9 stored
  values. When the job fails, the serial logs are an artifact of the run (`installer-logs`; the job `kernel`:
  `kernel-logs-1` to `kernel-logs-5`).
* `tools/kern-test/installer-disk.sh` + `kernel/ultar-kern/user/installtest.c` (`INSTALLER-DISK: ALLES OK`, in
  `ci.sh`) – the nodes of installer mode and who may open them.
* `tools/kern-test/ab-test.sh` – installs with `ultar-install-headless` (see `boot-ab.md`).
* `FERN=1 tools/kern-test/installer-e2e.sh` (INSTALLER-FERN in `ci.sh`) – the remote installation.
* Parked medium (14.12.2026, G2, branch `fix/installer-usb`): `installer-e2e.sh` INSTALLER: ALLES OK with the parked
  `ULTAR-EFI` (the target starts from the unparked copy); OVMF starts an open ESP with the kernel and does not offer
  the parked one; `cargo test -p ultar-slots -p ultar-installer-ui` and clippy green. Device G1 (14.12.2026): the
  0.9.5 installer with this kernel (Partition 1 only) came up without a key in ~75 s.
* `tools/kern-test/luks-interop.sh`, `crypt-data.sh`, `ext4-grow.sh`; unit tests of `ultar-luks`,
  `ultar-ext4grow`, `ultar-init`, `ultar-installer-ui` (`tests/grow.rs`, `installs_encrypted_data_as_luks2`),
  `platform/ultar-unlock/tests/screen.rs`.
* Step 8 › Assistant (21.12.2026, Linux on server1): `ultar-installer-ui` `tests/assistant.rs` (pages, choices,
  Previous, the `[models]` record, a hostile pack id) and the ratchet `design_conformance` with the assistant
  shown on the board Installer; not in QEMU (`installer-e2e.py` presses Next through the two pages by its state
  loop, not run) and not on a device.

Last recorded full runs: 2026-11-26/28 (`ci.sh` green including INSTALLER-DISK and AB-TEST 44 checks; one second
run failed a single power-loss check of AB-TEST under load, `ab-test.sh` alone was green again). After the
kernel's installer was removed, the whole `ci.sh` and INSTALLER-DISK were not run again (OFFEN-PLAN 3.7d).

### Repair keeping the data (P5.7, engine since 2026-12-21)

`engine::repair` rewrites the start partition, `ULTAR-BOOTCTL` (factory state, slot A, no first-start answers) and
both slots of a disk that already carries all seven Ultar partitions, each at its existing place; `ultar-data` is
neither read nor written and the partition table stays bit for bit. Order: empty slot B, system A, kernel A, start
partition, boot control last. Only `repair::execute_on` writes, only with a `RepairConfirmation` for exactly this
target and size (the disk name typed again), and only if the table on the disk is still the planned one. The sealed
data key (TPM NV index, PCR 0/2/4/7) and the rollback floor are not touched. Tests: `tests/repair.rs` (data and table
bit for bit, system rewritten, other disks, the medium and changed tables refused). The wizard offers the mode once the
owner has approved the board `design/entwuerfe` `InstallerRepair` (draft, approval open).

**Without a screen** (2026-12-23): a spec with `disk`, `repair` (the same name again, or `*` for both: the one disk that
holds a complete installation) and optionally `require` repairs instead of installing – in `ultar-install-headless` and
in the remote installation (`ultar-fern.conf`); any other key, above all `erase`, is refused (`headless_repair`).
`ULTAR-BOOTCTL` is zeroed first and flushed, so a repair that is cut off leaves no slot to start (rescue image, or
nothing while the start partition is half written) and simply runs again. A medium older than the newest confirmed kernel
on the disk is refused before anything is written (`installer.repair.older`): the loader's rollback floor would refuse
it and the machine would only start the rescue image. The version is read from the start-image signature, it is not
checked there; a kernel whose headers are destroyed has none and does not count.

### Power cut and faults while installing (2026-12-23)

Whole disk: the old partition table is zeroed and flushed before the first copy, the new table is written after a flush
of everything else, the backup first. So a cut leaves the old system untouched (before the first write), no table at all
(the firmware starts nothing, the medium installs again) or the complete system. Beside another system its table stays
valid until the end; partitions the user removes in the manual layout leave the table first, or an old Ultar reused in
place could half start. Before 2026-12-23 no flush stood between these steps: a disk with a volatile write cache could
have kept the old table over new content.

| Fault | What happens |
|---|---|
| disk too small | refused on the disk step (`installer.reason.space`), nothing written |
| disk reports an error or reads back something else | `installer.error.io` / `installer.error.verify`, the disk starts nothing |
| medium pulled out | `installer.error.medium` ("can no longer be read …"); a pulled USB stick now fails at once (`gen_xhci.rs`, `gone`), before each access waited 30 s and the installer seemed to hang |
| full start partition | cannot happen: the installer copies the partition as a whole and never adds files; a start partition that is too small is refused (repair: `installer.error.too_small`, manual layout: `installer.manual.too_small`) |

The installation stick may stay plugged in at the first start. Until 2026-12-23 its plain `ultar-data` kept the
installed disk's encrypted one closed (`fs.rs`): `/data` was in memory and the account made there was gone after the
next restart. Now only the boot disk's data partition counts; step 2 of the life cycle test keeps the stick plugged in.

After a failure the graphical installer shows the message with the button "Restart" (before: no way out but the power
button).

### Life cycle test

`tools/kern-test/lebenszyklus.sh`: one disk, one variable store with Secure Boot on (laboratory keys) and one swtpm go
through installation, first start (account, sealed key), update N → N+1, confirmation, floor, a broken release with
automatic return, refusal of N−1, two damaged kernels, rescue image, repair and the check of the person's files (SHA-256
inside and on the host, every block checksum, `e2fsck`). `TEIL=fehler` runs the faults above and a repair cut off;
`TEIL=geraet` the dry run of the next section. Installed with `ultar-install-headless` and `encrypt = labor` (the
graphical way is `installer-e2e.sh`). `LZ_STOERUNG=daten` is the counter check: the run must fail.
QEMU 8.2.2 with KVM on server1, 2026-12-23: `LEBENSZYKLUS: ALLES OK (34 checks)` in 13 starts and 116 s (counter check: 2
checks fail), `INSTALLER-FEHLER: ALLES OK (40 checks)` in 173 s, `GERAET-TROCKEN: ALLES OK (118 checks)` in 18 min.

### Life cycle on a device

`tools/geraet-lebenszyklus/`: the same steps on a real machine that has Ubuntu on a disk of its own. `paket.sh` (build
server) makes two sticks and the update bundles from one laboratory medium; `vorbereiten.py PHASE` and `auswerten.py
PHASE` run on the machine under Ubuntu as root, in the fixed order of twelve phases. Before every write a guard stops the
run unless the target has exactly the approved serial number, is a fixed NVMe disk with only Ultar partitions, nothing
of it is mounted, the running system lies on the Ubuntu disk alone and that disk's partition table is unchanged; the
Ubuntu disk is never opened for writing. Ultar starts by `BootNext` only, `BootOrder` stays (Ubuntu first, entries set by hand unchanged; entries the firmware makes itself, marked `0000424f`, may come and go); every start ends in
order when its check script is done, else after a limit by itself (`ferntest`, a cold restart) – since 2026-12-23 also the installing and repairing stick (20 min; its own start kernel is
the laboratory's, the kernel log goes to `ultar/kernlog.txt` on `ULTAR-INSTALL`). The first phase installs from scratch. **Rollback numbers** (`boot-ab.md`, "Laboratory
kernels and the floor"): the package must have at least the machine's floor, which Linux cannot read (firmware variable)
and which is therefore a mandatory argument; the run raises it for good by one. The dry run replaces disks by
image files, the TPM by swtpm and `efibootmgr` by a log line, and installs with `ultar-install-headless`; `lsblk`,
`/dev/tpmrm0` and `ultar-installer-ui --auto` are not covered by it. **Runs on G1 (2026-12-23):** the first two
ended in `installieren`: everything was written, but the check after it met block marks of an earlier use of the disk
(`ultar-integritaet`, OFFEN-PLAN 7.35 i; in QEMU only with a used disk, `USED=1 installer-e2e.sh`). The third and
fourth failed in `update` after 84 MiB of the bundle (7.35 m). **The fifth (package 9014 of 4f9594c70, Secure Boot off) passed
all twelve phases, 64 checks: `GERAET-LEBENSZYKLUS: ALLES OK`** (2026-12-24). One check of `abschluss` was corrected and run again on
the same disk: copies of the reserved descriptor blocks (inode 7) are never written and do not count as content.
After `abschluss`, on demand: `dauer` (load run) and `geraet` (about 18 min): copies `geraet-kern.sh`, `geraet-dienste.sh`
(which services rest, and that a call wakes one), `geraet-paket.sh` (installs the image's largest package once more and
reads the launcher's peak memory), `geraet-verbund.sh` (the tests of launcher and mesh against the image's
programs, beside the running system), `netz-geraet.sh`, `geraet-modell.sh`, `geraet-helfer.sh` (the helper: the tool cell of
the test mode, one folder a person), `geraet-platte.sh` (files, locks, a file of 300 MiB, flushes per new file, what the
kernel counts) and the package's `proben` to the start partition, runs them in Ultar, and judges the answers together with
`geraet-ablesen.sh --datei`. Values outside the expectation are notes, errors fail the phase. For the steps with a
hand on the desktop `geraet-gegenstelle.sh` (a second device for the mesh) and `geraet-store.sh` (an app with a version
before, a full disk) lie beside them. `geraet-stick.sh` needs a
stick or card that carries the file `ultar-probestick` and is started by hand; the emulator runs it and
`geraet-platte.sh` in every full kernel check (`geraet-skripte.sh`).
`sitzung --stunden H --schluessel DATEI.pub` opens the developer access (SSH on port 2222, one key) with remote control for at most
six hours, so that a person elsewhere, or a script, can use the desktop and look at it; scripts put into `auftrag` in the session's
home run as root. The session ends with the file `ende` there or with the deadline; switch, key and remote control are taken back.
The test account `pruefer` has a random password; it lies in `kennwort` beside the run's log (0600) until `aufraeumen`.

**No hand at the machine** (`kernel/ultar-kern/src/ferntest.rs`, laboratory kernel only, while the deadline is armed): Ctrl+Alt+Del three times within
5 s ends the run in order: record to `ultar/kernlog.txt`, `ende.txt` beside `pruefung.txt`, file systems settled, then the end the flag file asks
for (`kalt`: cold restart). The kernel counts the keys where it receives them (i8042, USB boot reports, virtual keyboards), before any program, so a
locked screen or a hanging compositor does not matter; a held key is one press. Power-off by a program (`reboot(2)`, also after the power key in the
session) and a kernel stop take the same end instead of leaving the machine off. The timer interrupt of every core ends the test at once when the kernel's
loops have not come by for 10 min, when the ordered end takes over 20 s, or when the firmware's restart hangs that long; it also looks while a core
waits for a disk, where the deadline alone was blind. Not covered: a kernel that hangs on every core with interrupts off (there the
TCO watchdog, 60 to 120 s, where the chipset has one), and the power button held for 4 s, which the hardware switches off by itself. While core 0
itself hangs in the kernel nobody reads the keyboard: then the 10 min count. `check-kern-ferntest.sh` refuses a kernel with the mark or with any message
of this code. Test with counter-check: `tools/kern-test/ferntest-ende.sh`.

**Endurance run:** after `abschluss`, `vorbereiten.py dauer --stunden H` (up to 78) starts the installed system once more with the
load of `dauerlast` (the program of `tools/kern-test/dauerlast.sh`); every ten minutes uptime, free memory, processes, hanging
connections, refused DMA and the PIDs of all services go to the stick, every hour the checksum of the user data. `auswerten.py dauer`
asks for: the whole time in one start, no worker error, no service restarted, no DMA refused, free memory falling by less than 1 MiB
an hour after the warm-up, user data equal, `e2fsck` clean. **Secure Boot:** `SB_DB=<dir> paket.sh …` signs every start program with a
test key (`secure-boot.md`, "Beelink G1: test key for a laboratory run"). The second ran on G1 on 2026-12-24 (sixth run, package 9015 of f0dbc36ac, Secure Boot on: all twelve phases,
64 checks); the endurance run: see `PRODUCTION-ACCEPTANCE.md`.

## Open

* OFFEN-PLAN 3.7d – `ci.sh`, INSTALLER-DISK and the start of the VMware image were not run after S4.
* OFFEN-PLAN B3 – installation test in VMware Workstation on the Windows PC.
* OFFEN-PLAN P5.7 – the repair mode in the wizard (board awaits approval); P3.6 – checksum per block on the Beelink.
* VS-1 – sealed data key proven in QEMU/swtpm (seal-e2e, installer-e2e, 13.12.2026); not on the Beelink; policy session unsalted.
* `TPM2_Shutdown` at power-off is proven with swtpm (TIS and CRB), not yet with Intel PTT on the Beelink
  (OFFEN-PLAN 7.26 c); a power cut or a kernel stop after the PIN still counts one strike, by design of the TPM.

## History

* 2026-11-26: the nine committed kernel test binaries under `kernel/ultar-kern/user/` were deleted and are ignored
  (`user/.gitignore`); they are always built from source. A stale committed `fenstertest` had made the
  vmware-like gate fail on some checkouts.
* 2026-12-05: the kernel's own installer removed (3.7 S4); a medium without a `session=` line only gets a
  message and the console.
* 2026-12-14: installation medium simplified (one boot entry, installation without "i", `/data` in memory, USB read
  windows) after the owner could not start the installer on G1.
