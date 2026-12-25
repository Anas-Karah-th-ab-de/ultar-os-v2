# Verified start – the Ultar kernel checks its system partition (and `stage0` for the Linux chain)

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-08 · checked against `main` 4cad040e2 (branch `offen/p3-systemfloor` on `offen/p3-schluesselkette`) · Evidence: QEMU (A/B gate `tools/kern-test/ab-test.sh` with verity, 58 checks, 2026-12-05; system floor with the loader's floor: `tools/kern-test/secureboot.sh`, 3 checks, 2026-12-08; data block cache: `make-vmware.sh` start under QEMU TCG; `ultar-verity` 31 host tests incl. the start-image signature, 2026-12-06; not run on a device)

## Purpose

**Ultar kernel (UEFI start chain, `docs/integration/boot-ab.md`).** The kernel mounts the running slot's system
partition only through a checking block device: the `verity.conf` behind the ext4 file system must carry a valid
Ed25519 signature of a key built into the kernel, its root must match the root the updater recorded in the slot
record, its version must not be below the updater's rollback floor, and every 4 KiB block read later is checked
against the SHA-256 hash tree (dm-verity format 1) before the file system sees it. A changed block is an I/O
error (`EIO`) and a log line; during a trial start it restarts the machine, so the loader falls back.

Built in the **kernel**, not in the loader: only the kernel reads the blocks while the system runs, so only it
can check each block when it is read (lazily) – a loader would have to hash the whole partition before every
start (seconds to minutes) and could not protect reads that come later (a disk changed after the check). The
loader stays small (15 KiB) and only picks the slot.

**`stage0` (Linux chain, A30).** `ultar-stage0` (`system/core/ultar-secure/src/bin/stage0.rs`) checks the same
signed `verity.conf` for a Linux kernel and calls `veritysetup` + `switch_root`; it is a Linux program and in no
image of the Ultar kernel. Its part is described at the end of each section.

## Structure

### Ultar kernel: pieces

| Where | What |
|---|---|
| `system/core/ultar-verity` (`no_std`, no `unsafe`, host-tested) | **one source** for the kernel and the build tool: `tree` (hash tree, `Verifier` with a cache of proved hash blocks), `area` (where the area lies, header), `conf` (`verity.conf`), `sign` (the `UVR1` envelope of `ultar-secure`, built-in keys), `floor` (the updater's rollback floor), `policy` (the start decision); `kernsig` + `pe` (the loader's start-image signature, no heap: the loader builds the crate without the default feature `alloc`; `boot-ab.md`). SHA-256 and Ed25519 from RustCrypto (`sha2`, `ed25519-dalek`, strict verification); the kernel selects their portable code (`sha2/force-soft`, `curve25519_dalek_backend="serial"`): it does not save SSE/AVX state |
| `uverity-mk` (same crate, feature `werkzeug`) | build and release server: `format` (tree + unsigned `verity.conf`), `root`, `conf`, `embed`, `check` (the kernel's decision, then every block), `sign-lab`, `kern-sign`/`kern-check`/`part` (start-image signature, `boot-ab.md`); `--part <GPT name>` addresses the system inside an installation medium |
| `kernel/ultar-kern/src/verity.rs` | `open_root` (decision at mount), `Mapping`/`VerityDev` (checking block device, read only), `/proc/ultar/verity`, the build mark `ULTAR-KENNUNG:VERITY=PFLICHT|LABOR`; hooks in `fs.rs` (`take_slot_root`, rollback floor from `ultar-data`, `EIO` node), `ext4.rs` (`read_res`), `driver.rs` (`read_dev` routes to the mapping), `syscall.rs` (`open` → `EIO`), `shell.rs` (`zeige` says EIO; `lesezeit <path>` measures a read) |
| `tools/release/mkverity.sh` | build step: `uverity-mk format` with 32 random salt bytes, with `SOURCE_DATE_EPOCH` set (release builds) the SHA-256 of the image (reproducible, `docs/integration/release.md`); `--sign-lab` signs with the open development key (laboratory images only) |
| `tools/release/check-kern-verity.sh` | refuses a kernel file built with `verity-labor` (or without any mark) for a release; called by `build-kern.sh`, `make-vmware.sh` (installation image, update) and `build-release.sh` |
| `tools/release/vps/sign-verity.sh` | release server: `image` (the system image of an update), `installer` (partition `ultar-compat` of the installer `.img`, `.img.xz` or VMware `.zip`); signs with the update key, checks with the release key built into the tool, embeds, then runs `uverity-mk check` over every block |

### Ultar kernel: layout of a system partition

```text
0 ............ ext4 file system (4 KiB blocks; the image is padded to 4 KiB)        = data_blocks × 4096 = D
D ............ header, 16 KiB: "UVH1", u32 length of verity.conf, u32 length of verity.sig (0 = unsigned),
               52 zero bytes, verity.conf, verity.sig, zero
D + 16 KiB ... hash tree, dm-verity format 1: SHA-256(salt ‖ block), 128 digests per 4 KiB hash block,
               top level first, no superblock (byte for byte what `veritysetup format --no-superblock` writes;
               tested against cryptsetup 2.7.0)
```

The end of the file system (blocks count × block size from the ext4 superblock) only locates the header;
`verity.conf` names `data_blocks` and `hash_offset` itself, and the start is refused when they do not fit the
file system and the partition. The installer copies the whole partition of the medium, area included.

`verity.conf` for the kernel (text, the format of `stage0`'s, so `uverity-sign` signs it unchanged): `roothash`,
`salt` (≤ 64 bytes), `hash_alg=sha256`, `data_block_size=4096`, `hash_block_size=4096`, `data_blocks`,
`hash_offset`, `rollback_index` (required); `data_dev=ultar-system`, `hash_dev=ultar-system`,
`state_dev=ultar-data` (for `uverity-sign`, not read). A repeated line refuses the file.

### Ultar kernel: build and signing

1. `make-vmware.sh` builds `system.ext4`, then `mkverity.sh <image> <rollback_index>` (the version number of
   `update.conf` and the manifest) appends header and tree. The installation image and the update are left
   **unsigned** and get the release kernel; the private VMware image (`make-vmware.sh` without
   `INSTALLER_IMG`) is signed with the open development key and gets the laboratory kernel.
2. `build-release.sh` reads the root (`uverity-mk root`) and writes it into the manifest
   (`--payload system=<file>:<root>`); the updater copies it into the slot record. It puts `uverity-mk` and
   `uverity-sign` next to the update.
3. Release server: `publish-update.sh` signs the area of `system.ext4` (`sign-verity.sh image`) **before** the
   manifest and makes the manifest's digest anew (size and root stay). `publish-release.sh` does the same for
   every installation medium (`sign-verity.sh installer`). Through the portal only programs installed on the
   server run (`UVERITY_SIGN`, `UVERITY_MK`, installed by `install-portal-publish.sh`).

### `stage0`: files and format

`/ultar/verity.conf` – text, at most 4096 bytes, `name=value` lines:

| Line | Meaning |
|---|---|
| `data_dev=`, `hash_dev=`, `roothash=` | dm-verity data device, hash device, root hash (required) |
| `rollback_index=<u64>` | version number of the image. Required in a signed file. Use the number `build-release.sh` gives the update manifest (`major·1 000 000 + minor·1 000 + patch`) |
| `state_dev=<device>` | writable partition that keeps the counter. Required by a shipped `stage0` |
| `state_fs=<type>` | file system of `state_dev`, default `ext4` |

`/ultar/verity.sig` – the envelope of the signed update manifest (docs/SYSTEM-UPDATE.md §2.2) with its
own magic and domain; no second format:

`"UVR1"` · u16 length (LE) · **the bytes of verity.conf** · key id (8 bytes) · signature (64 bytes)

Signature: Ed25519 over `"ultar-verity-v1\n"` + the bytes of `verity.conf`. Key id: first 8 bytes of
SHA-256(public key). `stage0` reads `verity.conf` once, requires the signed bytes to be equal to it,
and takes every value (root hash, devices, version, counter partition) from the verified bytes only.
The domain differs from the update manifest's, so a manifest signature is never a verity signature
although the same key signs both (tested).

### Keys (both chains)

* **Release key:** compiled in with `include_str!` from `rootfs/etc/ultar/update-keys/km-code-craft.ed25519`
  – the KM Code Craft update key, i.e. the key that already signs system releases (private half:
  release server, `/var/lib/ultar-sign/update/update.secret`). One source for both uses; a key file
  next to the hash (`/ultar/pub.ed25519`) is **not** read – an attacker could swap it together
  with the hash.
* **Development key:** `system/core/ultar-secure/keys/verity-dev.ed25519`; its secret half is public in
  the repository (`keys/verity-dev.secret`, marked NOT SECRET). Trusted only by a laboratory build (`stage0`
  `--features lab`, kernel `--features verity-labor`).
* The Ultar kernel builds the same release key file in (`ultar_verity::sign`, `include_str!`).
* Replacing the release key means building and shipping a new `stage0` (there is no rotation chain at
  this stage; the updater's rotations do not reach `stage0`). When S6 introduces the offline main key
  and a separate system sub-key, put that public key into the file above (or point `RELEASE_KEYS` in
  `signed.rs` at its own file) – several keys, one per line, are accepted.

### Under the offline root (OFFEN-PLAN 7.34 b, since 2026-12-23; built, not switched on)

Second form of the envelope: `"UVR2"` · u16 length (LE) · `verity.conf` · certificate `UKC1` (128) · signature (64).
The subkey signs `"ultar-verity-v2\n"` + certificate + `verity.conf`; the certificate is one of the start chain
(`boot-ab.md`, "Certificate") with the role `system` (bit 2, only alone: a subkey for system partitions never signs
kernels). Checked: the root is one of `boot-root.ed25519`, the role, `rollback_index` within the certificate's versions, the
start chain's revocation list, the signature. A kernel from 2026-12-23 on takes both forms.

* **Installed devices:** nothing changes for them. A kernel before that date refuses `UVR2` as damaged; it never meets one as
  long as a system partition comes with its own kernel (every update writes both into the same slot, the old slot keeps
  its pair). So the first delivery with `UVR2` must be a full system update or a medium.
* **Switching on** (the owner's steps, in this order): a verity subkey in the signing service and its public half as
  `tools/release/keys/verity.ed25519`; `wurzel-tresor.sh zertifikate` writes `verity.cert`. Since 2026-12-24 `deliver.sh`
  takes the subkey as soon as both files are checked in (`VERITY_KEY`/`VERITY_CERT`, `sign-verity.sh`) and stops when one is
  missing or the signing service holds another key; the service and `sign-schluessel.sh einlegen` know the name `verity`
  (the service must run this version first). `VERITY_UNTER=1 CHAIN=delivery sign-chain-staging.sh` runs that delivery with
  throw-away keys. Only when that runs: kernels with the feature `verity-nur-wurzel`, which no
  longer take the update key's own signature. Before that step the update key can still sign a system partition.
* Tests: `ultar-verity` (`unter_der_wurzel`), `tools/release/test-wurzel.sh`.

### `stage0`: signing (release server)

```text
uverity-sign sign   --conf verity.conf --key <secret> --out verity.sig [--lab]
uverity-sign verify --conf verity.conf --sig verity.sig [--key <public>] [--lab]
uverity-sign pubkey --key <secret>
tools/release/vps/sign-verity.sh <uverity-sign> <verity.conf> <verity.sig>     # root, release server
```

Key files are those of `uupdate-sign` (one hex line). `sign` refuses a file without `rollback_index`
and – unless `--lab` – without `state_dev`. `verify` without `--key` checks against the keys built
into the tool, which are the ones a shipped `stage0` trusts; `sign-verity.sh` does that after signing,
so a signature made with the wrong key is noticed on the server and not on the device.
For the A30 image no build step writes `verity.conf` (`tools/release/mkverity.sh` serves the Ultar kernel's
layout); whoever builds it writes `verity.conf` with the lines above and has it signed as above.

Laboratory: `uverity-sign sign --conf verity.conf --key system/core/ultar-secure/keys/verity-dev.secret --out verity.sig --lab`.

## Behaviour and limits

### Ultar kernel: start decision (`ultar_verity::policy`)

Only an A/B start (load options of the loader, `boot-ab.md`) is checked; the kernel reads the header, the slot
record of the running slot (`ULTAR-BOOTCTL`) and the two copies of the updater's rollback floor
(`/ultar/update/state/rollback.a|b` on the boot disk's `ultar-data`). The floor in force is the larger of the
copies' value (both missing = 0) and the loader's rollback floor `ultar.floor=<n>` (`ultar_verity::floor::effective`,
audit B-04): the loader's floor is the oldest kernel version it still starts, i.e. the `rollback_index` of the last
release it confirmed (its UEFI variable, anchored in the TPM, `boot-ab.md`). When it is higher the kernel says
`[verity] Untergrenze <n> vom Lader (Dateien auf ultar-data: <m>)`.

| Situation | release kernel | laboratory kernel (`verity-labor`) |
|---|---|---|
| no verity area, or area not signed; slot record without root | **refused** | starts **unverified** (`[verity] UNGEPRUEFT …`, `/proc/ultar/verity`: `zustand ungeprueft`) |
| no area or not signed, but the slot record names a root | refused | refused |
| header damaged, signature wrong/unknown key, `verity.conf` changed or unusable | refused | refused |
| `data_blocks`/`hash_offset` do not fit file system and partition | refused | refused |
| signed root ≠ the slot record's root | refused | refused |
| both floor copies present and damaged; `rollback_index` below the floor | refused | refused |
| everything right | **verified**: mounted through `ultar-system-verity` | same; the development key is trusted as well |

Refused: on a trial start the kernel restarts the machine at once (the loader spends the attempt and falls back,
`boot-ab.md`); on a regular start no system is mounted and the console says why
(`[verity] START VERWEIGERT: <reason>` and `start refused: system partition not verified`, `/proc/ultar/verity`:
`zustand verweigert`, `grund …`) – a clear message instead of a machine that silently runs something unchecked.

### Ultar kernel: reading

* Every read of the mapped device is widened to whole 4 KiB blocks; each block is hashed and compared with its
  digest; hash blocks on the path are read only when needed, each proved against its parent (up to the signed
  root) before it is cached. Cache: 512 proved hash blocks (2 MiB; one level-0 block covers 512 KiB of data),
  least recently used goes first; an unproved block is never cached.
* Data blocks that passed the check are kept as well (`ultar_verity::cache::DataCache`, up to 8192 blocks =
  32 MiB, taken only as blocks are read, CLOCK replacement): a read first takes the cached blocks, reads the
  missing ones in runs and checks only those. Reason: the kernel reads a file whole on every `open` and every
  `execve`, and every service start executes the launcher `/sbin/ultar-init` (2 MiB) once more; without the
  cache each of those reads was read and hashed again with the lock of the block devices held. Measured under
  QEMU TCG (`make-vmware.sh`, 4 cores, 05.12.2026): software SHA-256 about 15 MB/s, the launcher's `execve` 140 ms
  without, 20–33 ms with the cache; 166 MiB hashed in the first 24 s without, 92 MiB with it. Memory holds what
  was checked; a block changed on the disk afterwards is not read again (as Linux's page cache in front of
  dm-verity).
* A block that does not match: `Err` from the device → the ext4 reader returns `None` (`read_res`), the file
  opens as `EIO` (`open(2)` → −5; `zeige` prints `E/A-Fehler (EIO)`), a line
  `[verity] Block <n> der Systempartition passt nicht zum Hash-Baum (Data) - E/A-Fehler`, `fehler` in
  `/proc/ultar/verity` counts. During a trial start the machine restarts at once. Directory and metadata
  blocks fail the same way (the directory then reads as empty).
* `/proc/ultar/verity`: `zustand geprueft|ungeprueft|verweigert|aus`, `fassung`, `wurzel`, `bau release|labor`,
  `bloecke`, `hashbloecke_gelesen`, `zwischenspeicher_treffer`, `fehler`, `datenspeicher_treffer` (data blocks
  answered from the cache), `datenspeicher_bloecke` (held), `pruefzeit_us`, `mb_s` (over the blocks checked).
* A file system with a verity area is always mounted read only, also when it is not an A/B start (the
  installation medium: a write there would break the copy the installer makes into slot A).

### Ultar kernel: limits

1. Rollback floor: the copies are on the disk (`ultar-data`); with an encrypted data partition the kernel cannot read
   them at start. Whoever can write the disk can delete or lower them – since B-04 the floor then still does not
   fall below the loader's floor (the last release the loader confirmed, variable + TPM anchor). What remains: a
   release the updater confirmed but the loader has not yet started confirmed (the floor rises in the loader only
   at the next confirmed start), and the loader's own limits (`boot-ab.md`: clearing variable store **and** TPM
   lowers it). The value is as trustworthy as the loader that passed it; a kernel started **without** the loader
   (an installation medium booting its kernel directly) gets no `ultar.floor=` and has only the copies (7.3d).
2. The kernel itself (`ultar-kernel-<slot>`) is not checked by this, but by the loader before it starts it: the
   start-image signature, a subkey certified by a start root (`ultar_verity::kernsig`, `boot-ab.md`). The
   loader itself is checked by nothing (UEFI Secure Boot, OFFEN-PLAN P3.1): whoever can write `ULTAR-EFI` can
   replace the loader and with it every check after it.
3. Only the slot's system partition is checked; `ultar-data` is writable and unchecked by design.
4. The kernel checks; it does not repair (no forward error correction).

### `stage0`: laboratory build and shipped build

| | shipped (`cargo build -p ultar-secure --release --bin ultar-stage0`) | laboratory (`… --features lab`) |
|---|---|---|
| no `verity.conf` | **halts** (`START VERWEIGERT`) | starts the real init unverified |
| `verity.conf` without valid `verity.sig` | halts | halts |
| signed with the development key | halts (unknown signer) | accepted |
| signed, no `state_dev` | halts | accepted, no rollback check |

The feature is off by default, like `ferntest` of the kernel. Every script that builds
`stage0` for a test device without a signed `verity.conf` must pass `--features lab`; without it the
device does not start. No script in this repository builds `stage0` today.

### `stage0`: counter against an older version

* Where: two files `ultar/verity-rollback.a` / `.b` on `state_dev`, mounted by `stage0` at `/ultar/state`
  (the image must carry that empty directory if its root is read-only) with `nosuid,nodev,noexec` and
  unmounted before `switch_root`. Same file format as the updater's monotonic store
  (`<decimal> <sha256 hex>\n`, larger valid copy wins, written one after the other).
* Check: before the image is opened, `rollback_index < stored value` → halt. Both copies present but
  damaged, or `state_dev` not mountable → halt (fail closed).
* Raise: after the verity device is open **and mounted**, to the started `rollback_index`. A write error
  is logged and the start goes on.

**Limits:**

1. No TPM, no EFI variable. Whoever can write the disk can delete both counter files (the value is
   then 0) or write a lower value – the checksum is no secret. The counter stops an old, genuinely
   signed image only for an attacker without write access to `state_dev`. A hardware-bound counter is
   S7/S8.
2. `stage0`, `verity.conf` and `verity.sig` lie outside the verified area. On the A30 (open boot
   loader, no own AVB key) someone with flash access can replace `stage0` itself; the signature then
   proves nothing. Verity there detects changes, it does not prevent them
   (docs/SECURITY-THREAT-MODEL.md).
3. The counter is raised at start, not when a release is confirmed. With A/B trial starts this would
   lock out the fall-back to the previous slot once the newer one has been mounted. The `stage0` chain
   has no A/B today; if it gets one, move the raise to the updater's commit.
4. Not run on a device: only the library tests and the tool ran (see Verification).

## Verification

**Ultar kernel (05.12.2026, branch `offen/7.3-7.5-startkette`):**

* `cargo test -p ultar-verity`: 20 tests (05.12.2026, four of them the data block cache: hit and miss, capacity
  and second chance, no memory, replacing a held block); the 16 of the first version – geometry equal to dm-verity; tree and root byte for byte equal to
  `veritysetup format --no-superblock` (cryptsetup 2.7.0, 300 blocks, salt); signed images of 2 … 128² + 3 blocks (up to 3 levels)
  verified block by block (deep trees, cache of 1 block re-reading); **every** byte position of a data block
  changed → refused; a changed hash block refused at its level; wrong root; out of range, unreadable hash block;
  signature rules (release/lab keys, unknown key, changed `verity.conf`, damaged envelope); release refuses
  missing/unsigned area, lab starts unverified; slot record root, geometry, rollback floor (updater's format,
  damaged copies); strict `verity.conf`; header limits; ext4 locator.
* Loader floor (08.12.2026, branch `offen/p3-systemfloor`): `cargo test -p ultar-verity` 41 tests, among them
  `loader_floor_is_a_lower_bound_of_the_system_floor` (both copies missing + loader floor 7 → 7; larger of the two;
  damaged copies refused whatever the loader says; through the policy: index 5 with the copies gone and loader floor
  6 refused, 5 verified). QEMU in `tools/kern-test/secureboot.sh` (TCG, OVMF, laboratory kernel `verity-labor`
  signed as v5 in its own target directory, system of `rollback_index` 3 with a verity area signed with the
  development key, `ultar-data` with the state directory but no `rollback.a|b`), part of `SECUREBOOT: ALLES OK
  (38 checks)`: loader floor 0 (regular start, nothing raised) → `[verity] Slot a geprueft … Fassung 3`; the same
  disk with the floor variable at 5 → `[verity] Untergrenze 5 vom Lader (Dateien auf ultar-data: 0)` and `START
  VERWEIGERT: Fassung aelter als die zuletzt bestaetigte`; a confirmed start that raises the floor to 5 itself →
  refused as well. Not run in `ab-test.sh` (its kernels are all version 0).
* A/B gate `tools/kern-test/ab-test.sh` (QEMU 8 TCG, OVMF, q35 with `-global ICH9-LPC.noreboot=false`, laboratory
  kernel, images signed with the development key): `AB-TEST: ALLES OK (58 checks)` – every slot start
  says `[verity] Slot X geprueft` with the signed version; one changed byte of a file in the confirmed slot B →
  that file `EIO`, logged, counted, the other files read; release G (one inode-table byte changed after
  signing, manifest made over the changed image) → each of its 3 trial starts ends at the changed block, the
  device falls back, history says so.
* `tools/kern-test/installer-e2e.sh` (QEMU, laboratory kernel, medium signed with the development key):
  `INSTALLER: ALLES OK` – the graphical installer runs from the read-only medium, the installed disk starts alone
  and its slot A is mounted `geprueft`.
* `uverity-mk check` and `sign-verity.sh installer` with the development key (wrapper adding `--lab`): `.img`,
  `.img.xz`, VMware `.zip` signed in place and verified; a changed byte in the medium's system → `block n: Data`;
  the same medium against the release keys → `unbekannter Signierer`. Not run with the real update key (it is
  only on the release server).
* `check-kern-verity.sh`: release kernel → `OK`, laboratory kernel → refused (without `VERITY_LABOR=1`).
* Read throughput, 32 MiB file (A/B gate, QEMU TCG, NVMe, 2 cores): verified slot 50.1 MB/s (hash blocks cold) and 52.5 MB/s (cached), the same file from the unverified data partition 208.0 MB/s. The checking is
  software SHA-256 under emulation; on the build host `uverity-mk check` verifies 528 MB/s (one core,
  512 MiB image). Not measured on hardware.

**`stage0`:**
`cargo test -p ultar-secure` (also with `--features lab`): 17 tests – valid signature; wrong
signature; changed `verity.conf` (with and without changed envelope); wrong key and forged key id; no
trusted key; missing, short, long, wrong-magic and bare 64-byte file; signature of the update domain;
incomplete file / no or bad `rollback_index`; older version; key file parsing; built-in keys (release
key valid, development key matches its secret and is trusted in the laboratory set only); counter
(grows only, one damaged copy repaired, no valid copy = error, canonical spelling, updater's format).
`uverity-sign` by hand: sign/verify, changed file, missing lines, development key against the release
set (refused), `sign-verity.sh` with the development key (refused).

## Open

* OFFEN-PLAN 7.3a – owner's decision (the safe variant is built; release kernel requires verity), run on a device,
  first real signature on the release server.
* OFFEN-PLAN 7.3d – the counter lies on the disk, not in a TPM or an EFI variable.
