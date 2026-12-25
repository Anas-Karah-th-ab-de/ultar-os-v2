# Secure Boot with own keys and the TPM measurement of the loader

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-19 · device enrolment Beelink G1 (branch `offen/b32-secureboot-g1` on `main` 06c474e43, see "Beelink G1: enrolment"); before: 2026-12-13 · checked against branch `fix/sa4-nachweis` on `main` 709e1bd5e (SA-4: switches of the start partition measured into PCR 9, Beelink G1 state; SEAL-E2E 15/15 with step 6, swtpm on G2) and `main` 9acec0c0 + branch `fix/hw9-befunde` (retry of the swtpm start also in the fault runs, device report HW-9) and `main` ffbfd40a (swtpm start under load, one more start: branch `claude/project-thread-qonhm8`, device report HW-8; before: `main` 91749a9f, `tpmnv.py` waits at most 30 s for the swtpm: branch `claude/project-thread-pcqd38`, device report HW-7; before: `main` fac2087, db in a key service, `ultar-sb-sign`: branch `claude/project-thread-jorqdj`, Linux only; before: 2026-12-11, `main` 871a2c57e, branch `offen/produktionsreife`; before: `main` be7a33507, branch `offen/p2-authenticode`) · Evidence: QEMU (`tools/kern-test/secureboot.sh`, OVMF Secure Boot firmware with own PK/KEK/db and swtpm, 45 checks incl. the release loader and the installation medium signed by the release chain, plus 23 host checks of the release chain's Authenticode step, 2026-12-08; fail-closed TPM measurement (B-09): `secureboot.py` parts `tpm` + `tpm_fault` 15 checks under TCG, 2026-12-11 – the whole `secureboot.sh` with the new part not run yet; not run on a device, no real release keys yet)

## Purpose

The A/B loader checks every image it starts (`boot-ab.md`, start-image signature), but nothing checked the loader
itself: whoever could write `ULTAR-EFI` could replace it. UEFI Secure Boot closes that gap: the firmware starts
only programs signed (Authenticode) with a certificate in its `db`, and Ultar enrols **its own** keys (PK, KEK, db;
no Microsoft keys). Besides, the loader measures into the TPM (PCR 9) every image it starts and, for a slot, the
slot table's entry, the verity root of the slot record and the load options it hands to the kernel, so that what ran
and how can be proved afterwards (sealing, attestation – not built); with a TPM, an image whose measurement failed is
not started (fail-closed, B-09). It also anchors its rollback floor in two TPM NV indices (`boot-ab.md`).
ROADMAP-SECURITY S8, OFFEN-PLAN P3.1, P3.3; audit B-09 (measured options, slot entry, verity root).

## Structure

| Where | What |
|---|---|
| `tools/secureboot/sb.sh` | `keys <dir>`: release keys PK, KEK, db (RSA 2048, self-signed X.509, `SB_DAYS`, default 3650 days, `openssl`) + owner GUID, every private key encrypted (AES-256, PKCS#8) with a passphrase of at least 12 characters (`SB_PASS_FILE` or asked twice on the terminal; B-11); `lab-keys <dir>`: unencrypted laboratory keys (CN "… (laboratory)", a file `LABOR`) for tests only; `sign <dir> <in> <out>`: Authenticode with the db key (`sbsign`, checked with `sbverify`) – encrypted key, or `db.pkcs11` with a PKCS#11 URI (smartcard/token, `SB_PKCS11_MODULE`); an unencrypted key without `LABOR` is refused; `vars <dir> <out> [<in>]`: an OVMF variable store with PK/KEK/db enrolled and Secure Boot on (`virt-fw-vars`, `--no-microsoft`); `auth <dir> <out>`: enrolment files for a device (`.esl`, signed `.auth`, `.cer`; efitools); `enrol <dir> <out> [<db.crt>]`: the same for the **release db of the GitHub delivery** – PK/KEK of `<dir>`, db = `tools/release/keys/sb-db.crt` (laboratory refused, SHA-256 printed), `.cer`/`.esl` with openssl and python3 only, `.auth` only with efitools. |
| `tools/release/vps/authenticode.sh` | the release server's Authenticode step, sourced by `sign-verity.sh`: opens the db key once per run (`SB_DB_KEY`, `SB_DB_CERT`, passphrase from `SB_PASS_FILE`, the systemd credential `ultar-sb-db-pass` or the terminal; or a PKCS#11 URI), refuses an unencrypted key, a key not matching its certificate and a laboratory certificate; `sb_file`/`sb_part`/`sb_fat` sign a start image in a file, a raw partition or on a FAT partition, `sb_check` checks it again after the trailer, `sb_medium`/`sb_medium_check` do all four images of an installation medium. |
| `uverity-mk kern-len` | prints the PE image's length (with its certificate table), whether it carries Authenticode (`pe::cert_table`), and what lies behind it (`end`, `zero` = the trailer's place, `data`); `authenticode.sh` signs only `authenticode=no` with `after=end\|zero`. |
| `tools/release/test-authenticode.sh` | host test of the release chain's Authenticode step (below), run by `secureboot.sh`; leaves a signed and an unsigned medium and the test db for the QEMU part. |
| `target/secureboot-lab/` | laboratory keys, made per build tree on first use by `secureboot.sh` (`sb.sh lab-keys`; `SB_KEYS=` another directory); `target/` is ignored by git, the keys are never committed. |
| `kernel/ultar-loader/src/firmware.rs` | `measure`: `EFI_TCG2_PROTOCOL.HashLogExtendEvent` of the given bytes into PCR 9, event type `EV_IPL` – an image with the event text `ultar:<kernel-a\|kernel-b\|rescue>:v<version>`, a text of `measure.rs` with itself as event data; only through `measuring_tpm`: the protocol **and** `GetCapability` reporting a TPM present (`measure::tpm_present`), else "no TPM"; `submit`: raw TPM 2.0 commands through `SubmitCommand`; also the floor variables (`boot-ab.md`). |
| `kernel/ultar-loader/src/tpm.rs`, `anchor.rs`, `nvfloor.rs` | the TPM anchor of the rollback floor: NV counter `0x0180554C` + locked base `0x0180554D` in the owner hierarchy, commands marshalled by hand (`TPM2_NV_ReadPublic/DefineSpace/UndefineSpace/Increment/Read/Write/WriteLock`, password session with empty password); decision and limits in `boot-ab.md`. |
| `kernel/ultar-loader/src/measure.rs` | the texts measured besides the images (B-09), host-tested: `ultar:slot:<a\|b> bootable=… successful=… trial=… confirmed=…` (flags of the newest slot table, `flags=unknown` if unreadable), `ultar:verity:<a\|b> root=<64 hex>\|none\|unknown` (the slot record on `ULTAR-BOOTCTL`), `ultar:options <load options>` (all of them except `ultar.loader_tsc=`, which changes at every start; `ultar.floor=` included). Each text is both the hashed data and the event data: a verifier recomputes every digest from the event log alone. `Outcome` (the decision of B-09, host-tested): no TPM → go on; `EFI_SUCCESS` → go on; `EFI_VOLUME_FULL` (PCR extended, log full) → go on with a line; any other status → the image is **not started**. `tpm_present`: the `TPMPresentFlag` of `EFI_TCG2_BOOT_SERVICE_CAPABILITY` (1.1 at offset 16, 1.0 at offset 7, as systemd-boot reads it); a failed `GetCapability` counts as present (the measurement decides). |
| `tools/kern-test/tpmnv.py` | test helper: reads and removes those indices in the swtpm state between two QEMU starts (raw commands, no tpm2-tools). |
| `kernel/ultar-loader/src/main.rs` | `load`: a `LoadImage` refused by the firmware is printed (`<what> not started - refused by the firmware (access-denied\|security-violation\|load-error)`); for a slot: slot entry and verity root, then the image before `LoadImage`, then the load options before `StartImage`; for `RESCUE.EFI`: the image, then its load options. A failed measurement stops that image (an image already loaded is unloaded) and prints `<what> not started - TPM measurement failed (<event> 0x<status>)`; a full event log prints `TPM event log full, PCR 9 extended, the start goes on: <event>`. |
| `kernel/ultar-loader/src/schalter.rs` | SA-3 N-02: the owner's switches on the start partition that weaken the kernel – `\ultar\kaslr` = `aus`, `\ultar\dma-schutz` = `ohne-vtd-erlauben`, any id in `\ultar\treiberprozess` – are read before the disk key (`main.rs` `weakening_switches`), measured into PCR 9 (event `ultar-schalter …`), and the loader then does not unseal (`sealfw.rs`: message `SWITCHES`, state *changed*, the recovery key is needed). Host tests in the module; `tools/kern-test/seal-e2e.py` step 6. Since SA-7 (14.12.2026) the driver opt-in files (`OPT_INS`: `intel-display`, `intel-npu`, `nvidia-display`, `intel-gt`, `disk-irq`) are measured into PCR 9 too (`measure_opt_ins`); they lower no protection, the key still opens. Since 15.12.2026 the digest covers the event text `ultar-optin <name>`, a zero byte, a state byte (1 read, 2 unreadable), the length (8 bytes, little endian) and the first 128 bytes (`opt_in_payload`); empty and longer files are measured, the measurement runs before anything is started (the rescue image included) and with a TPM a failed measurement stops the start. The switches above are read the same way (`uefi::read_prefix`, the beginning only, as the kernel reads them): a switch file longer than 128 bytes counts, an unreadable one counts as weakening (`seal-e2e.py` step 6, padded file) |
| `kernel/ultar-loader/src/probe.rs` (bin `tpm-probe`, feature `probe`) | test program only: started by the loader in place of a kernel, prints PCR 9 (`TPM2_PCR_Read` through `SubmitCommand`) and the PCR 9 events of the TCG 2 event log (event data with `_` for a space). |
| `kernel/ultar-loader/src/fault.rs` (bin `tpm-fault`, feature `probe`) | test program only: started by the firmware in place of the loader (db-signed), it changes the firmware's own TCG2 protocol as `\EFI\ULTAR\FAULT.TXT` says – `fail <prefix>` (`EFI_DEVICE_ERROR` for events beginning with it), `full <prefix>` (extended, then `EFI_VOLUME_FULL`), `absent` (`GetCapability` without TPM, every extend fails) – and starts the unchanged loader from `\EFI\ULTAR\LOADER.EFI`. |
| `tools/kern-test/secureboot.sh`, `secureboot.py` | the QEMU gate (below), called from `tools/kern-test/ci.sh` after `startbild-signatur.sh` (`SECUREBOOT=0` skips it); builds the release loader as well and runs `test-authenticode.sh` first. |

**Two signatures on one start image.** Under Secure Boot the firmware also checks every image the loader hands to
`LoadImage` (also from memory: the device path names the start partition, OVMF policy "fixed media: deny on
violation"). A slot kernel and `RESCUE.EFI` therefore carry: first Authenticode (db key, `sb.sh sign`), then the
256-byte start-image trailer (`uverity-mk kern-sign`, `UKS2`) behind the signed PE image – `pe::image_len` includes the
certificate table, so the trailer covers the Authenticode signature too and the firmware gets exactly the signed PE
image. The firmware's check answers "signed by Ultar's db"; the loader's check adds role, version (rollback floor)
and the certificate chain to a start root (`boot-ab.md`). Not chosen: overriding the firmware's security protocol from the loader (as shim does) – more
code in the trust anchor, and an error there would open the firmware's check for everything.

**Release chain (B-07, decision 2026-12-08).** Where the keys are and who signs:

* **PK and KEK** stay on the offline machine (made there with `sb.sh keys`, encrypted with a passphrase; better on a
  smartcard). They are only needed to enrol a device and to change `db`/`dbx` later (a signed `.auth` update).
* **db** is the Authenticode key. It signs on the **release server**, in the same run that writes the start-image
  trailers (`sign-verity.sh`), because Authenticode must come before the trailer and the trailer is written there.
  It is a separate key – never the update key, never the start-image subkeys – and lies there either encrypted
  (`/var/lib/ultar-sign/sb/db.key`, root, 0400, with `db.crt` beside it; the passphrase is typed in for
  `publish-release.sh` or comes from the systemd credential `ultar-sb-db-pass` of the portal's agent) or on a
  PKCS#11 token (`SB_DB_KEY=pkcs11:…`, `SB_PKCS11_MODULE`). The server signs only; nothing is built there.
  Consequence: whoever owns the release server can sign a start image the firmware accepts – the same reach as the
  start-image subkeys there. The answer to a stolen db key is the KEK: a new db and the old one into `dbx`, enrolled
  by a signed update (not built, OFFEN-PLAN P3.1). Not chosen: db offline as well – every release (and every update
  kernel) would have to travel builder → offline machine → server, and the automated update path could not run.
* **What is signed:** `sign-verity.sh kernel` (update kernel, `publish-update.sh`): Authenticode, trailer, check.
  `sign-verity.sh installer` (installation medium, `publish-release.sh`): after the verity area, Authenticode on the
  medium's own kernel (`ULTAR-INSTALL \EFI\BOOT\BOOTX64.EFI`), the release loader and `RESCUE.EFI` on `ULTAR-EFI`
  and the kernel of `ultar-kernel`; then the trailers (`ultar-kernel`, `RESCUE.EFI`); then all four checked again
  (`sbverify` of the PE image without the trailer – the bytes the firmware checks). Without the db key nothing is
  signed and the publication stops: there is no switch to publish without Authenticode.
* **Order and format.** Authenticode first, then the 256-byte trailer: `sbsign` appends the certificate table (the
  security directory) at the end of the PE image; `pe::image_len` counts it, so the trailer lands behind it and
  covers it, and the loader hands the firmware exactly the signed PE image. The other order does not work: `sbsign`
  hashes the trailer as image data and appends the table behind it; the loader's length then ends at the end of the
  file and finds no trailer (`kern-check`: `truncated`). `authenticode.sh` therefore refuses an image with data
  behind it or with Authenticode already (signing twice). `sbverify` of the whole file with the trailer fails
  (it hashes the trailer as well); that is expected – the firmware never sees the trailer. The update payload and
  the medium's raw partition keep room: `make-vmware.sh` leaves 64 KiB more behind the kernel in `ultar-kernel`.
* **The medium starts its kernel directly** as `BOOTX64.EFI` (no loader in front) – kept, now with Authenticode.
  Under Secure Boot the firmware checks that kernel against db exactly as it checks the loader. What the loader would
  add on a medium does not apply there: there is no slot to choose or to hold back, the medium's system is checked
  by the kernel itself (verity signature, `verity-start.md`), and the rollback floor would refuse a medium older than
  the installed release, which is what a reinstallation sometimes needs. The gap that remains is the one every
  signed boot program has: an OLD, genuinely signed medium still starts – closed only by `dbx` or a new db (OFFEN-PLAN
  P3.1). The installed system starts through the loader as before (`ULTAR-EFI`, copied from the medium).

**Key protection (B-11).** `sb.sh keys` makes no key without a passphrase; `sb.sh lab-keys` makes unencrypted keys
marked as laboratory keys, for CI and QEMU tests only, and both `sb.sh sign` (unencrypted without `LABOR`) and the
release server (laboratory CN, unencrypted) refuse them. A smartcard or token: generate the key on the card
(`pkcs11-tool --keypairgen --key-type rsa:2048 …` or the card's own tool, e.g. `yubico-piv-tool` for slot 9c), make
the self-signed db certificate through the engine (`openssl req -new -x509 -engine pkcs11 -keyform engine -key
'pkcs11:…'`), then write the URI into `db.pkcs11` (for `sb.sh`) or `SB_DB_KEY` (release server). The PIN: in the URI
as `?pin-source=file:<file>` (file without a newline) or asked by the engine. `sbsign` 0.9.4 crashes with an
uninitialised pkcs11 engine; both scripts therefore write an openssl configuration that loads and initialises it with
`SB_PKCS11_MODULE`. **The token path needs OpenSSL 3.** OpenSSL 4 removed engines (and `openssl version -e` with
them); on such a computer – Ubuntu 26.10, device check HW-5f70e717 C1 on the build computer .68 – both scripts refuse
a token key with that reason (`PKCS#11: this OpenSSL 4.… has no engines`) instead of asking for the engine's package,
and `test-authenticode.sh` skips its two token checks with a `skip` line (it still checks the refusal, with an
`openssl` in front that answers as that one does). Signing with a token through a PKCS#11 *provider* is not built
(OFFEN-PLAN P3.1); the release server runs OpenSSL 3.

**db in a key service, without OpenSSL** (2026-12-12, `delivery.md`): `tools/ultar-sb-sign` computes the PE/COFF
Authenticode digest, builds the PKCS#7 `SignedData` and the X.509 certificate itself and gets only the RSA signature
of a digest from a signer (`ext:sb-db` → `secret-signer.sh` with the environment secret, or `kms-signer.sh` → AWS KMS; RSA 2048, PKCS#1 v1.5 SHA-256); it
checks that signature against the certificate's key before it writes the image. `authenticode.sh` uses it when
`SB_DB_KEY` is `ext:<name>` (`ULTAR_SB_SIGN`); the certificate is self-signed by the same KMS key (`ultar-sb-sign
cert`, `kms-ceremony.sh files`) and enrolled like any db (`sb.sh auth`). This is how the GitHub delivery signs; a
token through OpenSSL stays possible on a computer with OpenSSL 3. PK and KEK stay offline.

**Enrolling the keys on a device** (owner, physical access; not done on a device yet):

1. Offline: `sb.sh keys <keys>` (PK and KEK; its db key stays unused when the GitHub delivery signs), then
   `sb.sh enrol <keys> <out>` – PK and KEK of `<keys>`, db = the delivery's certificate `tools/release/keys/sb-db.crt`
   (SHA-256 `15:4E:37:4C:…:40:BE` since the key ceremony of 2026-12-12), each as `.cer` (DER) and `.esl`, with
   efitools also the signed `.auth`. (`sb.sh auth` enrols the db of `<keys>` – right only when the db key of `<keys>`
   signs, not for the delivery: its media would be refused.) Copy `<out>` to a FAT-formatted USB stick. Only media
   of an `os` delivery are signed with that db; a medium built without the delivery starts only with Secure Boot off.
2. Firmware setup: set a setup password, then put Secure Boot into **setup mode** ("Clear Secure Boot keys" /
   "Delete all keys"; some firmwares call it "Custom mode"). Write down which keys were there (Microsoft's) – they
   are not enrolled again.
3. Enrol in this order: **db**, then **KEK**, then **PK last** (enrolling PK ends setup mode). Either in the
   firmware setup ("Key management" → "Set/Append db/KEK/PK from file": `.auth` where it takes authenticated
   variables, else `.esl` or `.cer`), or with KeyTool.efi (efitools) started from the stick, or from a running
   Linux in setup mode: `efi-updatevar -f db.auth db`, `efi-updatevar -f KEK.auth KEK`, `efi-updatevar -f PK.auth PK`.
   Beelink GTi15 (AMI Aptio, menu names may differ by version): `Security` → `Secure Boot` → `Secure Boot Mode` =
   `Custom` → `Key Management` → `Reset To Setup Mode` (or `Delete all Secure Boot Variables`), then `db` →
   `Update` → "from file" → the stick → `db.cer` (type "Public Key Certificate"), same for `KEK` (`KEK.cer`), `PK`
   last (`PK.cer`). Answer "No" where it offers the factory defaults.
4. Turn Secure Boot on ("User mode", "Enabled"), save. Check: the installed Ultar OS starts (Authenticode of the
   release db), a stick with an unsigned or foreign-signed boot program is refused.
5. Undo: setup mode again and the firmware's default keys ("Restore factory keys").

**Beelink G1: enrolment as done on 2026-12-19** (AMI Aptio 2.22.1297, BIOS GT115T203; the firmware menu driven over
camera + ESP32, `bios-fernbedienung.md`; owner present for the passphrase only). The AMI setup does not behave like
the generic steps above, so this is the order that worked:

1. Keys on the owner's Windows PC in Git Bash: `tools/secureboot/sb-pc.sh keys <keys>` (the owner types the
   passphrase twice in a visible window; private keys stay encrypted on the PC, outside the repo), then
   `sb-pc.sh enrol <keys> <out> tools/release/keys/sb-db.crt` – `.cer`/`.esl` only (no efitools on Windows, no
   `.auth`). `sb.sh` handles Git Bash since: `/CN=` kept from MSYS path conversion, the private directory as a Windows
   path for the native `openssl`, `owner.guid` without CR.
2. In Ubuntu on the device, factory keys still in place: `tools/secureboot/beelink-einschreiben.sh sichern <dir>` –
   PK/KEK/db/dbx as `.esl`, each certificate as `.cer`.
3. Firmware: `Security` → `Secure Boot` → `Expert Key Management` → **`Factory Key Provision` = `Disabled`** (else the
   firmware puts the AMI test PK and Microsoft's keys back on the next reset in setup mode – this happened once), then
   `Reset To Setup Mode` → `Yes`; the next question „Reset without saving?“ → **`No`**, then `F4` (save and exit).
   **`Secure Boot` = `Disabled`** until PK is in: with Secure Boot enabled the firmware refused Ubuntu even in setup mode
   („Secure Boot Violation“).
4. In Ubuntu (setup mode): `beelink-einschreiben.sh schreiben <out> <dir>` – db = Ultar's db + Microsoft UEFI CA 2011
   and 2023 from the backup (shim/Ubuntu keep starting; the Windows CAs are not enrolled again), dbx = the
   manufacturer's list as saved (371 entries), KEK = Ultar's KEK. `efi-updatevar` cannot write PK without a private key.
5. PK in the firmware: copy `PK.cer` to the ESP; `Expert Key Management` → `Platform Key (PK)` → `Update` → `No`
   (not the factory default) → the ESP → the file → `Public Key Certificate` → owner GUID as offered → `Yes` →
   „Success“; the system mode becomes `User`. Then `Secure Boot` = `Enabled`, `F4`.
6. Check in Ubuntu: `mokutil --sb-state` = enabled, `efi-readvar` shows the three Ultar entries. Install the signed
   delivery (the installed laboratory system has no Authenticode signature and no longer starts).

Undo: `Restore Factory Keys` in the same menu (AMI test PK and Microsoft's keys, as before), or setup mode again.

**Beelink G1: test key for a laboratory run** (plan written before the first step, carried out on 2026-12-24 with the owner's release of G1: steps 1–4 as below, Ubuntu started,
life cycle with 64 checks passed, unsigned and foreign-signed loader refused; step 5 still to do). Purpose: the life cycle and the endurance run with Secure Boot on, without a delivery key. Nothing enrolled is
deleted or replaced; PK, KEK, Microsoft's CAs (Ubuntu) and `dbx` stay.
1. Before: `efi-readvar -v <PK|KEK|db|dbx> -o` into `/root/sb-vor-test/` with checksums; the backup of the factory keys of 2026-12-19 is in
   `/root/sb-sicherung`. Ubuntu's `shimx64.efi` is checked against `db` (`sbverify`).
2. A throw-away key `sb.sh lab-keys <dir>` on the build server; only `db.crt` goes to the device, as `\ultar-test\db.cer` on Ubuntu's ESP.
3. Firmware menu (camera + ESP32): `Expert Key Management` → `Authorized Signatures (db)` → **`Append`** (never `Update`) → `No` → file →
   `Public Key Certificate`. Check in Ubuntu: `db` holds the three old entries and one more. Only then `Secure Boot` = `Enabled`.
4. Ubuntu must start first; then the run.
5. Back: `Secure Boot` = `Disabled`, `db` → `Delete` → only the test entry; `efi-readvar` equal to step 1. If Ubuntu does not start:
   `Secure Boot` = `Disabled` in the menu is enough (no key is missing); `Restore Factory Keys` is the last resort.

**Beelink G1 (state 2026-12-19, B32):** Secure Boot **on** with PK „Ultar OS PK (release)“, KEK „Ultar OS KEK
(release)“, db = „Ultar OS Secure Boot db“ (SHA-256 `15:4E:37:4C:…:40:BE`) + Microsoft UEFI CA 2011 + 2023, dbx of the
manufacturer. The delivery `os-v0.9.8` (`ultar-lieferung`, ssh signature „Good "ultar-release" signature“, `BOOTX64.EFI`
of the installer and the installed loader `sbverify` OK against the enrolled db) is installed and starts: `Ultar OS
0.9.8`, kernel `6.8.0-ultar-kern`, SSH on 2222. Ubuntu starts through shim. An unsigned EFI program
(`\EFI\sbtest\unsigned.efi`) is refused by the firmware (P-01). Laboratory kernels no longer start on G1 while
Secure Boot is on.

**Beelink G1 (state 2026-12-13, SA-4, before the enrolment):** Secure Boot off, `SetupMode` 0 (factory keys). The Ultar loader installed on
the ESP (`nvme0n1p5`) has **no** Authenticode signature (`sbverify`: "No signature table present") – it comes from a
build outside the delivery. Before step 4: reinstall from the signed installer of the delivery `os-v0.9.5`
(`ultar-lieferung` releases, checked with SHA-256 and `ssh-keygen -Y verify`), else Ultar no longer starts. Ubuntu on
the same disk starts through `shim`, signed by Microsoft: append Microsoft's UEFI CA (2011 and 2023) to `db` as well, or
Ubuntu (the test host) is refused. Laboratory kernels (signed with the open development key only) no longer start under
Secure Boot – therefore the last step of a device round. P-01 (unsigned EFI refused), P-02 (foreign-signed refused),
P-03 (PCR 9 and floor) and P-07 (older release refused) are checked right after.

Without Microsoft's keys the device starts no Microsoft-signed program any more – also no option ROM of a graphics
card signed only by Microsoft (on such a device the screen stays dark until the firmware setup is used: try with an
integrated GPU first, or enrol Microsoft's UEFI CA as an additional db entry knowingly).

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
* **Fail-closed (B-09, decision of 2026-12-11):** with a TPM, an image is started only when every one of its
  measurements reached PCR 9. Reason: a measurement that is missing lets whatever runs next extend the missing digest
  itself and reach the PCR 9 of a genuine start – a disk key sealed to PCR 9 or an attestation would then accept a
  start that was not measured (measure before execute). Hence:
  * slot start: slot entry, verity root, kernel image (all before `LoadImage`) or the load options (after
    `LoadImage`, the image is unloaded again) fail → that kernel is not started; the start counts as a failed attempt
    like a refused signature (`boot-ab.md`): a trial spends its attempt, a regular start goes to the other slot if it
    is confirmed, then to `RESCUE.EFI`; each is measured on its own (a transient fault only costs that slot);
  * `RESCUE.EFI` follows the same rule: it is signed and not below its floor, but a rescue system with a shell could
    likewise extend PCR 9 to a genuine start's value; if its measurement fails, the loader prints the line, then
    `no system slot can be started - connect the installation medium` and returns to the firmware, which goes on with
    its next boot option (installation medium);
  * a confirmed start whose load options fail to measure has already raised the rollback floor and looked at
    `RESCUE.EFI` (both happen before the options are made, the options carry the raised floor): correct, the kernel is
    valid and confirmed; only its start is refused;
  * **no bricking without a TPM:** no `EFI_TCG2_PROTOCOL`, or the protocol with `TPMPresentFlag` = 0 (firmware with
    the TPM switched off in its setup – it then fails every extend) → nothing is measured, the start goes on as
    before. A TPM that refuses every measurement (broken, failure mode) stops the loader's starts; recovery: the
    installation medium, or switching the TPM off in the firmware setup (physical access), after which the device
    starts unmeasured;
  * `EFI_VOLUME_FULL` (the firmware extended PCR 9 but could not log the event) → the start goes on with a line:
    PCR 9 holds the right value, so sealing is unaffected; a verifier replaying the log sees the gap and must treat
    the start as unmeasured.
* TPM anchor of the floor (`boot-ab.md`): here the TPM does decide – the floor in force is the higher of the UEFI
  variable and counter − base. Secure Boot is what makes the anchor worth having: without it any boot program
  could clear the variable store and run TPM commands (the owner authorization is empty); with it only
  Ultar-signed programs run before the OS, so lowering the floor needs the firmware setup ("clear TPM" + "reset
  variables", or switching the TPM off + resetting variables) – physical access, closed only by a setup password.
  The anchor works without Secure Boot too, against a running system that clears only one half.
* **Not done or not built:** enrolment with signed `.auth` files on a device (OVMF takes them, `secureboot.py` part `sb_auth`, 2026-12-24; the Beelink took `.esl` in setup mode and PK as
  `.cer` from its menu, 2026-12-19; the QEMU test enrols with `virt-fw-vars`); P-02, P-03 and P-07 on the Beelink; the real release keys
  (owner) and Authenticode of a real release (needs them); key rotation and `dbx` updates, so an old, genuinely
  signed medium or kernel keeps starting under Secure Boot (the loader's rollback floor bounds only what the loader
  starts); sealing anything to PCR 9 and remote attestation (the measurement is only recorded,
  OFFEN-PLAN P3.1). A device whose firmware keeps Microsoft's keys still starts any Microsoft-signed boot program (shim,
  GRUB) – own keys only help when the owner replaces PK/KEK/db.
* A revocation in `dbx` names the image without its signature: the same loader signed by a new `db` key is blocked with the old
  one. Rotating `db` and revoking a loader therefore needs a new build of the loader (`sb_auth`, 2026-12-24).
* Clearing the keys in the firmware setup (physical access) turns Secure Boot off; that is outside this protection.

## Verification

| Check | Result |
|---|---|
| `secureboot.py` part `sb_lebenszyklus` (OFFEN-PLAN 7.26 b; QEMU TCG, OVMF 4M Secure Boot, laboratory PK/KEK/db, efitools 1.9.2; branch `claude/project-thread-8vaxn1`) | 2026-12-19: `SECUREBOOT: ALLES OK (7 checks)`, with `secure_boot` together 14: a dbx update signed by KEK (`hash-to-efi-sig-list` of the signed loader, `sign-efi-sig-list -k KEK`, set with `virt-fw-vars --set-dbx`) blocks the db-signed loader; the append of a second db key is signed by KEK (`.auth`); with both db keys the loader of the new key and the old one start; old db certificate removed → its loader refused; **finding:** the new loader then starts, but a kernel still carrying Authenticode of the old db key is refused by the firmware – a rotation re-signs the loader **and every start image** before the old key goes (`release.md`, "Release and recall"); loader and kernel of the new key start. The authenticated update path inside the firmware (SetVariable with the `.auth`) is not run: the variables are written by `virt-fw-vars`, as `sb.sh vars` does. |
| `secureboot.py` parts `tpm` + `tpm_fault` (`SB_NUR=tpm,tpm_fault`; QEMU TCG, no KVM, OVMF 4M Secure Boot with own laboratory PK/KEK/db, swtpm, 2 cores; loader, `tpm-probe` and `tpm-fault` from branch `offen/produktionsreife`, kernel = an existing release build of 2026-12-10 from the main checkout, not rebuilt) | 2026-12-11: `SECUREBOOT: ALLES OK (15 checks)` – the 9 checks of the TPM part as before, plus 6 of the fail-closed rule (each a start with `tpm-fault` before the unchanged laboratory loader): kernel image not measured → `kernel-a not started - TPM measurement failed (ultar:kernel-a:v7 0x8000000000000007)`, `RESCUE.EFI` starts; slot entry of A not measured → A not started, the confirmed B starts; load options not measured → kernel-a, kernel-b and `RESCUE.EFI` refused, `no system slot can be started`; every measurement fails → nothing starts; `EFI_VOLUME_FULL` → line, kernel-a starts; protocol without TPM present → kernel-a starts unmeasured. Gegenprobe: the same 6 checks with the laboratory loader of `main` 871a2c57e: `SECUREBOOT: FEHLER (6 of 6 checks)` (it starts kernel-a in every case). The whole `secureboot.sh` (45 + 6 checks) was not run with this change. |
| `test-authenticode.sh` (host, called by `secureboot.sh`; sbsigntool 0.9.4, OpenSSL 3.0.13, SoftHSM 2 as the token) | 2026-12-08 (branch `offen/p2-authenticode`): `AUTHENTICODE-TEST: ALLES OK (23 checks)` – `sb.sh keys` encrypts PK/KEK/db; `sb.sh sign` refuses an unencrypted key without `LABOR`; a medium laid out as `make-vmware.sh` does: Authenticode on 4 start images, then the trailers, both hold afterwards (`kern-check --lab`, `sbverify` of the PE image), the loader on it verifies with the test db and not with a foreign one; signing twice refused; trailer first → refused; Gegenprobe: `sbsign` after the trailer makes `kern-check` fail with `truncated`; db key unencrypted, laboratory certificate, wrong passphrase, key of another certificate, no key → refused; the decrypted key is gone after the run; `sign-verity.sh kernel` without db key refuses and leaves the file unchanged, with it signs Authenticode then trailer and stops only at the release roots' check (development key); db key on a PKCS#11 token signs. Gegenprobe of the test: with the refusal of `after=data` removed from `authenticode.sh` the test fails (3 failures). 2026-12-11 (branch `claude/project-thread-masay7`, Linux, OpenSSL 3.0.13): `AUTHENTICODE-TEST: ALLES OK (24 checks)` with the new check that a token key is refused with its reason where `openssl` has no engines; with an `openssl` in front of the whole test that answers `version -e` as OpenSSL 4 does: `ALLES OK (22 checks)` and the `skip` line (on the device check's build computer .68 this was `FAIL PKCS#11 token`, HW-5f70e717 C1). |
| Beelink G1, enrolment (B32; branch `offen/b32-secureboot-g1`, device 2026-12-19) | `sb-pc.sh keys`/`enrol` in Git Bash on the PC (and the same with a throw-away passphrase and keys beforehand: files as on Linux); factory keys saved; setup mode with `Factory Key Provision` off; db/dbx/KEK with `efi-updatevar -e`, PK from the firmware menu; afterwards `efi-readvar`: PK/KEK Ultar, db Ultar + Microsoft UEFI CA 2011/2023, dbx 17836 bytes; `mokutil --sb-state` enabled; Ubuntu starts; `BootNext` to an unsigned EFI program → „Secure Boot Violation“; delivery `os-v0.9.8` installed from the stick and started (`PRETTY_NAME="Ultar OS 0.9.8"` over SSH). `beelink-einschreiben.sh sichern` run on the device afterwards (lists the new keys), `schreiben` refuses in user mode; `schreiben` itself was done step by step with the same commands (first `cert-to-efi-sig-list` with a DER file gave `EINVAL` – the script converts to PEM). Not run: P-02, P-03, P-07. |
| `sb.sh enrol` (Linux, 2026-12-12, branch `claude/project-thread-s37h73`; OpenSSL 3.0.13, efitools 1.9.2) | `sb.sh keys` (passphrase) then `enrol`: PK/KEK of the key directory, db = `tools/release/keys/sb-db.crt` (SHA-256 `15:4E:37:4C:…:40:BE`), `.cer` and `.esl` for all three; `db.esl` byte for byte equal to `cert-to-efi-sig-list` of the same certificate and owner GUID; without efitools no `.auth` and a line, with efitools `db.auth`, `KEK.auth`, `PK.auth`; a laboratory key directory is refused. Not enrolled in a firmware (neither OVMF nor the Beelink). |
| `secureboot.sh`, release chain part (QEMU TCG, OVMF 4M Secure Boot, the test db of `test-authenticode.sh` enrolled) | 2026-12-08: `SECUREBOOT: ALLES OK (45 checks)` with the kernel built – the 38 below plus 7: the RELEASE loader as the release chain signed it (taken from the medium) starts under Secure Boot and refuses the development-signed kernel itself (`unknown-root`, no laboratory line, nothing started); the release loader unsigned and signed with a db that is not enrolled are refused by the firmware; the signed medium starts its kernel (`Ultar-Kern` on the serial line); the medium as built (no Authenticode) is refused; the signed medium under the laboratory db (its db not enrolled) is refused. |
| `secureboot.sh` (QEMU TCG, OVMF 4M Secure Boot build with SMM, swtpm 0.7.3, **8 cores**: `SMP=8`) | 2026-12-11 (branch `claude/project-thread-masay7`, HW-5): `SECUREBOOT: ALLES OK (45 checks)` with two lines `note  a1/a2: firmware reset before the boot option (MemoryTypeInformation), started again`. The device report HW-8d7b36cb (C1/C15: KVM, `SMP=8`) had 3 TPM checks fail with an empty serial log. Cause, reproduced here under TCG with `SMP=8` and read from the swtpm command log: with a TPM and 8 processors a start needs 154 pages of ACPI NVS memory, more than the 128 of OVMF's first `MemoryTypeInformation`; on the second start of a variable store OVMF enlarges the variable (193) and resets the machine before it loads the boot option (the last TPM command is `TPM2_Shutdown`, after the separators of PCR 0-6). QEMU runs with `-no-reboot` and ended. A real machine passes through that reset; `secureboot.py` now starts again (with the swtpm, which ends with QEMU) when QEMU ended by itself without a line of output. With 2 cores (CI) the reset does not happen. |
| `secureboot.sh` (QEMU TCG, OVMF 4M Secure Boot build with SMM, own PK/KEK/db, swtpm 0.7, 2 cores) | 2026-12-08 (branch `offen/p3-systemfloor`): `SECUREBOOT: ALLES OK (38 checks)` in 150 s with the release kernel built (the laboratory kernel built by the script, incremental) – the TPM part now checks four `EV_IPL` events in PCR 9 in the order slot entry, verity root (of a slot record written into the test disk), kernel, load options; text events' digest = SHA-256 of their event data; options carry `ultar.floor=7` and no time stamp; PCR 9 = the four replayed from 0; the same disk with floor 0 and floor 5 in the variable store: only the options event differs and PCR 9 differs; plus 3 checks of the system floor (`verity-start.md`). Earlier the same day: `SECUREBOOT: ALLES OK (29 checks)` in 87 s with the kernel built – as below, plus 1 rollback check (line without a TPM) and 10 checks of the TPM anchor and the rescue floor (swtpm state kept across starts; `boot-ab.md`). 2026-12-07: `SECUREBOOT: ALLES OK (18 checks)` in 42 s with kernel and tools already built – Secure Boot: signed loader + kernel with Authenticode and trailer start; unsigned loader refused; changed signed loader refused; kernel without Authenticode refused by the firmware (loader line, floor not raised); foreign trailer refused by the loader · rollback floor (7 checks, `boot-ab.md`) · TPM: exactly one `EV_IPL` event in PCR 9 with text `ultar:kernel-a:v7`, its digest = SHA-256 of the started image, PCR 9 = extend(0, digest) |
| `test-authenticode.sh` with `ultar-sb-sign` (Linux, 2026-12-12, branch `claude/project-thread-jorqdj`, synthetic PE images) | `AUTHENTICODE-TEST: ALLES OK (29 checks)`: in addition `ultar-sb-sign` with the stand-in signer (`ext:sb-db`) gives the same Authenticode digest as `sbsign` for the same image and key, `sbverify` accepts it, and the test writes `medium-signed-ext.img`, which `secureboot.py` starts under Secure Boot (part 7; first run in CI with the pull request). |

## Open

* OFFEN-PLAN P3.1
* OFFEN-PLAN P3.4

## History

* 2026-12-13 (device report HW-9, `main` 9acec0c0): in the whole `ci.sh` on .68 four fail-closed checks of
  `tpm_fault` failed again, without a `note` line: the retry above left out exactly the fault-injection runs, and
  the logs of the failing runs show a kernel starting where none may (the loader found no usable TPM). Since branch
  `fix/hw9-befunde` `tpm_boot` starts once more (up to twice) also in those runs when the loader prints the TPM
  anchor line – none of the injected faults touches the anchor's reads, the six fault runs alone never print it –
  and when the fault program says `TPM-FAULT: no TCG2 protocol` (the firmware saw no TPM at all); a fault run
  counts as hooked only without `TPM-FAULT: not set`. Evidence on .68 (16 cores, 13.12.): `secureboot.sh`
  alone `ALLES OK (52 checks)`, and again with 32 busy loops beside it `ALLES OK (52 checks)` – load was not it.
  The whole `ci.sh` then failed two other TPM checks: it exports `SMP=8` and KVM, and `secureboot.py` took
  that. Run alone with the kvm shim and `SMP=8`: the OVMF Secure Boot build stopped five times after its first
  escape sequences and printed nothing more (QEMU idle until the time limit), besides its resets; one check red,
  1140 s for the run (ci.sh allows 1200). With 2 processors under KVM the same: the whole `ci.sh` saw 11 silent
  TPM starts and the part ran out of its 20 minutes. Under pure emulation it never happened (all runs alone,
  and GitHub's CI). Now `secureboot.py` starts its test machines without KVM (`ULTAR_KVM=0` for the wrapper;
  `SB_KVM=1` brings KVM back) and with 2 processors (`SB_SMP`), and a start without one visible character for
  90 s is stopped and started again like a reset (`note  …: no output from the firmware for 90 s - stopped`).
* 2026-12-12 (device report HW-8): in the whole `ci.sh` on .68 the TPM part failed again – the loader wrote
  `kernel-a not started - older than the confirmed release (floor-unreadable)`: its first TPM reads failed (the swtpm
  did not answer in time on the busy machine), the floor variable of a fresh store was missing, and the loader stayed
  closed as it must (`anchor::decide`: TPM error and no variable = unreadable). `secureboot.sh` alone on the same
  machine passed 52/52. `tpm_boot` now waits up to 30 s for the swtpm's socket (5 s before) and starts once more on
  the same state when the loader prints `TPM anchor of the rollback floor not usable` outside the fault-injection
  runs (line `note  TPM: the swtpm did not answer the loader (busy machine) - started once more`).
* 2026-12-12 (device report HW-7): `tpmnv.py` waited for ever when the swtpm closed the connection or did not answer
  (`recv` returned `b""` in a loop): `SMP=8 secureboot.sh` on the build machine .68 (Ubuntu 26.10, swtpm 0.10.1)
  stood 3 h 38 min in the TPM anchor part. Now a socket time limit of 30 s, a closed connection ends the command,
  and `secureboot.py` reports `note  TPM state …: <reason>` with the swtpm's own words; the checks that needed the
  answer fail with it. The four TPM lines that failed only in `ci.sh` on .68 (the same checks passed in
  `secureboot.sh` alone on .68, on server1 and in CI) need the serial logs of those starts: `SB_KEEP=1` keeps them.

* 2026-12-12: db through a signer program (GitHub secret or AWS KMS) with `ultar-sb-sign` (own Authenticode, no OpenSSL engine or provider needed); medium `medium-signed-ext.img` in the Secure Boot test.

* 2026-12-11: fail-closed TPM measurement (B-09): with a TPM an image whose measurement failed is not started (slots and `RESCUE.EFI`), `EFI_VOLUME_FULL` goes on with a line, a protocol without TPM present counts as no TPM; test program `tpm-fault` and the part `tpm_fault` of `secureboot.py`.
* 2026-12-08: release chain with Authenticode (B-07): db key on the release server (encrypted or token), PK/KEK offline; `sign-verity.sh` signs update kernel, medium kernel, release loader, `RESCUE.EFI` and `ultar-kernel` before the trailer; release loader and medium tested under Secure Boot; keys with passphrase, laboratory keys marked, enrolment guide (B-11).

* 2026-12-08: PCR 9 also measures slot entry, verity root of the slot record and load options (audit B-09); a failed measurement prints a line.
* 2026-12-08: TPM anchor of the rollback floor (NV counter + locked base) and the rescue floor (audit B-02, B-03).
* 2026-12-07: first version (own keys, signed loader, TPM measurement of the loader, QEMU gate).
* 2026-12-08: start-image trailer `UKS2` (256 bytes, certificate chain to a start root, `boot-ab.md`); `secureboot.sh` 18/18 again.
