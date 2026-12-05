# Verified start – signed verity configuration and rollback counter in `stage0`

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (17 library tests of `ultar-secure`; never run on a device, not part of any image)

## Purpose

`ultar-stage0` (`system/core/ultar-secure/src/bin/stage0.rs`) is the `/init` of the **Linux-based** start chain
(A30): it calls `veritysetup` (dm-verity) and `switch_root`. It uses the dm-verity root hash from
`/ultar/verity.conf` only after the file's signature has been checked against a key that is compiled into
`stage0`, and refuses a version older than the last one it started. The logic is in the library
(`ultar_secure::signed`, `ultar_secure::counter`) and unit-tested; `stage0` only reads files, mounts and halts.

`stage0` is a program for the Linux kernel. **It does not run on the Ultar kernel and is in no image.** The UEFI
start chain of the Ultar kernel (`docs/integration/boot-ab.md`) does not run it and does not check the verity
root of the slot record: on the Ultar kernel there is no verified start.

## Structure

### Files and format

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

### Keys

* **Release key:** compiled in with `include_str!` from `rootfs/etc/ultar/update-keys/km-code-craft.ed25519`
  – the KM Code Craft update key, i.e. the key that already signs system releases (private half:
  release server, `/var/lib/ultar-sign/update/update.secret`). One source for both uses; a key file
  next to the hash (`/ultar/pub.ed25519`) is **not** read – an attacker could swap it together
  with the hash.
* **Development key:** `system/core/ultar-secure/keys/verity-dev.ed25519`; its secret half is public in
  the repository (`keys/verity-dev.secret`, marked NOT SECRET). Trusted only by a laboratory build.
* Replacing the release key means building and shipping a new `stage0` (there is no rotation chain at
  this stage; the updater's rotations do not reach `stage0`). When S6 introduces the offline main key
  and a separate system sub-key, put that public key into the file above (or point `RELEASE_KEYS` in
  `signed.rs` at its own file) – several keys, one per line, are accepted.

### Signing (release server)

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
`mkverity.sh` is not in this repository; no build step writes the hash tree or `verity.conf`: whoever builds the A30 image writes
`verity.conf` with the lines listed under Files and format and has it signed as above.

Laboratory: `uverity-sign sign --conf verity.conf --key system/core/ultar-secure/keys/verity-dev.secret --out verity.sig --lab`.

## Behaviour and limits

### Laboratory build and shipped build

| | shipped (`cargo build -p ultar-secure --release --bin ultar-stage0`) | laboratory (`… --features lab`) |
|---|---|---|
| no `verity.conf` | **halts** (`START VERWEIGERT`) | starts the real init unverified |
| `verity.conf` without valid `verity.sig` | halts | halts |
| signed with the development key | halts (unknown signer) | accepted |
| signed, no `state_dev` | halts | accepted, no rollback check |

The feature is off by default, like `ferntest` of the kernel. Every script that builds
`stage0` for a test device without a signed `verity.conf` must pass `--features lab`; without it the
device does not start. No script in this repository builds `stage0` today.

### Counter against an older version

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

`cargo test -p ultar-secure` (also with `--features lab`): 17 tests – valid signature; wrong
signature; changed `verity.conf` (with and without changed envelope); wrong key and forged key id; no
trusted key; missing, short, long, wrong-magic and bare 64-byte file; signature of the update domain;
incomplete file / no or bad `rollback_index`; older version; key file parsing; built-in keys (release
key valid, development key matches its secret and is trusted in the laboratory set only); counter
(grows only, one damaged copy repaired, no valid copy = error, canonical spelling, updater's format).
`uverity-sign` by hand: sign/verify, changed file, missing lines, development key against the release
set (refused), `sign-verity.sh` with the development key (refused).

## Open

* OFFEN-PLAN 7.3a – no verified start on the Ultar kernel (`stage0` is a Linux program).
* OFFEN-PLAN 7.3b – the verity root is written into the slot record, nobody reads it at start (K5).
* OFFEN-PLAN 7.3c – no build step produces the hash tree and `verity.conf`.
* OFFEN-PLAN 7.3d – the counter lies on the disk, not in a TPM or an EFI variable.
