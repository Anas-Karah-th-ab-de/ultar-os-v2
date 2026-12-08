# Secure Boot with own keys and the TPM measurement of the loader

Status: 2026-12-08 · checked against `main` 4cad040e2 (branch `offen/p3-systemfloor` on `offen/p3-schluesselkette`) · Evidence: QEMU (`tools/kern-test/secureboot.sh`, OVMF Secure Boot firmware with own PK/KEK/db and swtpm, 38 checks incl. the measured start options, slot entry and verity root, 2026-12-08; not run on a device)

## Purpose

The A/B loader checks every image it starts (`boot-ab.md`, start-image signature), but nothing checked the loader
itself: whoever could write `ULTAR-EFI` could replace it. UEFI Secure Boot closes that gap: the firmware starts
only programs signed (Authenticode) with a certificate in its `db`, and Ultar enrols **its own** keys (PK, KEK, db;
no Microsoft keys). Besides, the loader measures into the TPM (PCR 9) every image it starts and, for a slot, the
slot table's entry, the verity root of the slot record and the load options it hands to the kernel, so that what ran
and how can be proved afterwards (sealing, attestation – not built), and anchors its rollback floor in two TPM NV indices (`boot-ab.md`).
ROADMAP-SECURITY S8, OFFEN-PLAN P3.1, P3.3; audit B-09 (measured options, slot entry, verity root).

## Structure

| Where | What |
|---|---|
| `tools/secureboot/sb.sh` | `keys <dir>`: PK, KEK, db (RSA 2048, self-signed X.509, 10 years, `openssl`) + owner GUID; `sign <dir> <in> <out>`: Authenticode with the db key (`sbsign`, checked with `sbverify`); `vars <dir> <out> [<in>]`: an OVMF variable store with PK/KEK/db enrolled and Secure Boot on (`virt-fw-vars`, `--no-microsoft`). |
| `target/secureboot-dev/` | development keys, made per build tree on first use by `secureboot.sh` (`SB_KEYS=` another directory); `target/` is ignored by git, the keys are never committed. |
| `kernel/ultar-loader/src/firmware.rs` | `measure`: `EFI_TCG2_PROTOCOL.HashLogExtendEvent` of the given bytes into PCR 9, event type `EV_IPL` – an image with the event text `ultar:<kernel-a\|kernel-b\|rescue>:v<version>`, a text of `measure.rs` with itself as event data; `submit`: raw TPM 2.0 commands through `SubmitCommand`; also the floor variables (`boot-ab.md`). |
| `kernel/ultar-loader/src/tpm.rs`, `anchor.rs`, `nvfloor.rs` | the TPM anchor of the rollback floor: NV counter `0x0180554C` + locked base `0x0180554D` in the owner hierarchy, commands marshalled by hand (`TPM2_NV_ReadPublic/DefineSpace/UndefineSpace/Increment/Read/Write/WriteLock`, password session with empty password); decision and limits in `boot-ab.md`. |
| `kernel/ultar-loader/src/measure.rs` | the texts measured besides the images (B-09), host-tested: `ultar:slot:<a\|b> bootable=… successful=… trial=… confirmed=…` (flags of the newest slot table, `flags=unknown` if unreadable), `ultar:verity:<a\|b> root=<64 hex>\|none\|unknown` (the slot record on `ULTAR-BOOTCTL`), `ultar:options <load options>` (all of them except `ultar.loader_tsc=`, which changes at every start; `ultar.floor=` included). Each text is both the hashed data and the event data: a verifier recomputes every digest from the event log alone. |
| `tools/kern-test/tpmnv.py` | test helper: reads and removes those indices in the swtpm state between two QEMU starts (raw commands, no tpm2-tools). |
| `kernel/ultar-loader/src/main.rs` | `load`: a `LoadImage` refused by the firmware is printed (`<what> not started - refused by the firmware (access-denied\|security-violation\|load-error)`); for a slot: slot entry and verity root, then the image before `LoadImage`, then the load options before `StartImage`; for `RESCUE.EFI`: the image, then its load options. A failed measurement prints `TPM measurement failed, the start goes on: <event>`. |
| `kernel/ultar-loader/src/probe.rs` (bin `tpm-probe`, feature `probe`) | test program only: started by the loader in place of a kernel, prints PCR 9 (`TPM2_PCR_Read` through `SubmitCommand`) and the PCR 9 events of the TCG 2 event log (event data with `_` for a space). |
| `tools/kern-test/secureboot.sh`, `secureboot.py` | the QEMU gate (below), called from `tools/kern-test/ci.sh` after `startbild-signatur.sh` (`SECUREBOOT=0` skips it). |

**Two signatures on one start image.** Under Secure Boot the firmware also checks every image the loader hands to
`LoadImage` (also from memory: the device path names the start partition, OVMF policy "fixed media: deny on
violation"). A slot kernel and `RESCUE.EFI` therefore carry: first Authenticode (db key, `sb.sh sign`), then the
256-byte start-image trailer (`uverity-mk kern-sign`, `UKS2`) behind the signed PE image – `pe::image_len` includes the
certificate table, so the trailer covers the Authenticode signature too and the firmware gets exactly the signed PE
image. The firmware's check answers "signed by Ultar's db"; the loader's check adds role, version (rollback floor)
and the certificate chain to a start root (`boot-ab.md`). Not chosen: overriding the firmware's security protocol from the loader (as shim does) – more
code in the trust anchor, and an error there would open the firmware's check for everything.

**Release keys.** Made and kept offline, like the master key (ARCHITECTURE-DECISION-SECURITY, decision of the
owner): `SB_CN=release bash tools/secureboot/sb.sh keys <dir>` on the offline machine; only `PK.crt`, `KEK.crt`,
`db.crt` (public) leave it for enrolment; the loader (and each released kernel / `RESCUE.EFI`) is signed there.
The root of the start-image signature is a separate offline key (`release.md`, "Key ceremony of the start chain").

## Behaviour and limits

* Secure Boot on, own keys: our db-signed loader starts; an unsigned loader and a signed loader with one changed
  byte are refused by the firmware (`BdsDxe: failed to load Boot0001 …: Access Denied`), nothing of them runs.
* A kernel with a valid start-image trailer but without Authenticode is refused by the firmware's `LoadImage`; the
  loader prints the line above, does **not** raise the rollback floor for it, and goes on as with a refused kernel
  (other confirmed slot, rescue image, firmware).
* A kernel with Authenticode but a trailer of a foreign key is still refused by the loader (`unknown-root`).
* TPM: when the firmware offers `EFI_TCG2_PROTOCOL`, the loader extends PCR 9, in this order for a slot start: the
  slot table's entry of the slot, the verity root its slot record names, SHA-256 of the image (before `LoadImage`;
  the firmware measures the loaded image into PCR 4 as well), the load options (before `StartImage`, with the
  rollback floor handed to the kernel). A slot that fails after it was measured leaves its events; the next attempt
  adds its own. The verity root measured is the one the updater **recorded**; the loader does not read
  `verity.conf` – the kernel compares the two at start (`verity-start.md`) and refuses a mismatch, so the measured
  root is the one the running system was verified against. No TPM → nothing measured, the start goes on.
* **Limit:** a failed measurement does not stop the start either – the loader prints a line and goes on (the TPM
  proves, it does not decide). A verifier that sees a missing or short event sequence must treat the start as
  unmeasured; nothing in the start itself enforces that.
* TPM anchor of the floor (`boot-ab.md`): here the TPM does decide – the floor in force is the higher of the UEFI
  variable and counter − base. Secure Boot is what makes the anchor worth having: without it any boot program
  could clear the variable store and run TPM commands (the owner authorization is empty); with it only
  Ultar-signed programs run before the OS, so lowering the floor needs the firmware setup ("clear TPM" + "reset
  variables", or switching the TPM off + resetting variables) – physical access, closed only by a setup password.
  The anchor works without Secure Boot too, against a running system that clears only one half.
* **Not built:** enrolment on a device (KeyTool / firmware setup / `efi-updatevar` from the running system in
  setup mode) and its guide; signing in the release pipeline (`tools/release/`, `vps/sign-verity.sh` sign only the
  trailer); the installation medium boots its kernel directly as `BOOTX64.EFI` without Authenticode; key rotation
  and `dbx` updates; sealing anything to PCR 9 and remote attestation (the measurement is only recorded,
  OFFEN-PLAN P3.1). A device whose firmware keeps Microsoft's keys still starts any Microsoft-signed boot program (shim,
  GRUB) – own keys only help when the owner replaces PK/KEK/db.
* Clearing the keys in the firmware setup (physical access) turns Secure Boot off; that is outside this protection.

## Verification

| Check | Result |
|---|---|
| `secureboot.sh` (QEMU TCG, OVMF 4M Secure Boot build with SMM, own PK/KEK/db, swtpm 0.7, 2 cores) | 2026-12-08 (branch `offen/p3-systemfloor`): `SECUREBOOT: ALLES OK (38 checks)` in 150 s with the release kernel built (the laboratory kernel built by the script, incremental) – the TPM part now checks four `EV_IPL` events in PCR 9 in the order slot entry, verity root (of a slot record written into the test disk), kernel, load options; text events' digest = SHA-256 of their event data; options carry `ultar.floor=7` and no time stamp; PCR 9 = the four replayed from 0; the same disk with floor 0 and floor 5 in the variable store: only the options event differs and PCR 9 differs; plus 3 checks of the system floor (`verity-start.md`). Earlier the same day: `SECUREBOOT: ALLES OK (29 checks)` in 87 s with the kernel built – as below, plus 1 rollback check (line without a TPM) and 10 checks of the TPM anchor and the rescue floor (swtpm state kept across starts; `boot-ab.md`). 2026-12-07: `SECUREBOOT: ALLES OK (18 checks)` in 42 s with kernel and tools already built – Secure Boot: signed loader + kernel with Authenticode and trailer start; unsigned loader refused; changed signed loader refused; kernel without Authenticode refused by the firmware (loader line, floor not raised); foreign trailer refused by the loader · rollback floor (7 checks, `boot-ab.md`) · TPM: exactly one `EV_IPL` event in PCR 9 with text `ultar:kernel-a:v7`, its digest = SHA-256 of the started image, PCR 9 = extend(0, digest) |

## Open

* OFFEN-PLAN P3.1
* OFFEN-PLAN P3.4

## History

* 2026-12-08: PCR 9 also measures slot entry, verity root of the slot record and load options (audit B-09); a failed measurement prints a line.
* 2026-12-08: TPM anchor of the rollback floor (NV counter + locked base) and the rescue floor (audit B-02, B-03).
* 2026-12-07: first version (own keys, signed loader, TPM measurement of the loader, QEMU gate).
* 2026-12-08: start-image trailer `UKS2` (256 bytes, certificate chain to a start root, `boot-ab.md`); `secureboot.sh` 18/18 again.
