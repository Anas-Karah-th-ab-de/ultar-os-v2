#!/usr/bin/env bash
# Secure Boot with own keys, TPM measurement and the loader's rollback floor in QEMU (OFFEN-PLAN P3.1, P3.3;
# docs/archiv/integration/secure-boot.md, docs/archiv/integration/boot-ab.md):
#   Secure Boot (OVMF_CODE_4M.secboot.fd, own PK/KEK/db enrolled, no Microsoft keys): the db-signed loader starts
#   and starts a kernel carrying Authenticode + start-image signature · an unsigned and a changed loader are
#   refused by the firmware · a kernel without Authenticode is refused by the firmware · a kernel with
#   Authenticode but a foreign start-image key is refused by the loader ·
#   rollback floor (one writable copy of the variable store across starts): a confirmed start raises the
#   UEFI variable UltarKernelFloor (NV|BS, no runtime access), an older signed kernel is refused and the
#   confirmed other slot starts, a trial does not raise it, a variable made at runtime is replaced ·
#   system floor (B-04; laboratory kernel, built here in its own target directory or KERN_LAB=<efi>): with the floor
#   copies on ultar-data gone, the loader's floor (ultar.floor=) still refuses an older system ·
#   TPM (swtpm; skipped without it): the loader measures slot entry, verity root, the started image and the load
#   options into PCR 9 (EV_IPL), checked by the test program tpm-probe against the event log, SHA-256 of the image and
#   the PCR value; another floor in the options gives another PCR 9 (B-09) · fail-closed (B-09; the test program
#   tpm-fault makes the firmware's TCG2 protocol fail, then starts the unchanged loader): an image whose measurement
#   failed is not started, the other slot and RESCUE.EFI are tried, a full event log and firmware without a TPM
#   present start · TPM anchor of the floor (one
#   swtpm state across starts, read and changed between them by tpmnv.py): a confirmed start raises the NV
#   counter too, a cleared variable store or removed TPM indices alone do not let an older kernel start and are
#   restored · rescue floor: RESCUE.EFI raises it at a confirmed start, an older signed RESCUE.EFI is refused.
# Verdict line: "SECUREBOOT: ALLES OK (<n> checks)" or "SECUREBOOT: FEHLER …". Exit code 0 only when all passed.
# Needs: rustc/cargo 1.97 (+ rust-src), qemu-system-x86, ovmf, mtools, dosfstools, python3, openssl, sbsigntool,
# python3-virt-firmware, e2fsprogs; swtpm for the TPM part. About 24 starts (about 2 minutes under TCG, plus the build
# of the laboratory kernel).
# Release chain (B-07): tools/release/test-authenticode.sh signs a medium as the release server does (host checks), then
#   under Secure Boot with that test db enrolled: the db-signed RELEASE loader starts (and refuses the development-
#   signed kernel itself), an unsigned and a foreign-db-signed release loader are refused by the firmware, the signed
#   medium starts its kernel, the medium as built (no Authenticode) is refused.
# KERN=<ultar-kern.efi> takes a kernel already built. SB_NUR=<part,…> (secure_boot, sb_lebenszyklus, sb_auth, release_chain, rollback,
# system_floor, tpm, tpm_fault, tpm_anchor, floor_cut) runs only these parts – for a local run; the CI runs all. SB_KEYS=<dir>: laboratory keys (default
# target/secureboot-lab, sb.sh lab-keys, made on first use, never committed). SB_WORK=<dir>, SB_KEEP=1 as in startbild-signatur.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
for tool in qemu-system-x86_64 mkfs.vfat mcopy mmd mke2fs python3 cargo openssl sbsign sbverify virt-fw-vars; do
  command -v "$tool" >/dev/null || { echo "SECUREBOOT: FEHLER (tool missing: $tool)"; exit 1; }
done
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE_4M.secboot.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do
  [ -f "$f" ] || { echo "SECUREBOOT: FEHLER (firmware missing: $f)"; exit 1; }
done
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export CARGO_INCREMENTAL=0 RUSTC_BOOTSTRAP=1
mkdir -p "${SB_WORK:-${TMPDIR:-/tmp}}"
W=$(mktemp -d "${SB_WORK:-${TMPDIR:-/tmp}}/secureboot.XXXXXX")
cleanup() { [ -n "${SB_KEEP:-}" ] || rm -rf "$W"; }
trap cleanup EXIT

if [ -z "${KERN:-}" ]; then
  env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 \
    || { tail -20 "$W/build-kern.log"; echo "SECUREBOOT: FEHLER (kernel build)"; exit 1; }
  KERN=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
fi
cp "$KERN" "$W/kernel.efi"
# laboratory kernel of the verified start (feature verity-labor: trusts the development key the system images of the
# system floor runs are signed with, B-04), in its own target directory so that the release kernel above stays
if [ -z "${KERN_LAB:-}" ]; then
  # shellcheck source=../../scripts/baupfad.sh
  ( source scripts/baupfad.sh
    CARGO_TARGET_DIR=$PWD/kernel/ultar-kern/target/verity-labor \
      baupfad_cargo kernel/ultar-kern build --locked --release --features verity-labor ) >"$W/build-kern-lab.log" 2>&1 \
    || { tail -20 "$W/build-kern-lab.log"; echo "SECUREBOOT: FEHLER (laboratory kernel build)"; exit 1; }
  KERN_LAB=kernel/ultar-kern/target/verity-labor/x86_64-unknown-uefi/release/ultar-kern.efi
fi
cp "$KERN_LAB" "$W/kernel-lab.efi"
# LADER=<folder> with release.efi, labor.efi, tpm-probe.efi, tpm-fault.efi, sb-auth.efi (vorbau.sh lader): already built
if [ -n "${LADER:-}" ]; then
  cp "$LADER/release.efi" "$W/loader-release.efi"; cp "$LADER/labor.efi" "$W/loader-labor.efi"
  cp "$LADER/tpm-probe.efi" "$LADER/tpm-fault.efi" "$LADER/sb-auth.efi" "$W/"
else
  OUT=kernel/ultar-loader/target/x86_64-unknown-uefi/release
  # the RELEASE loader first (same output path as the laboratory loader below)
  bash scripts/build-loader.sh >"$W/build-loader-release.log" 2>&1 \
    || { tail -20 "$W/build-loader-release.log"; echo "SECUREBOOT: FEHLER (release loader build)"; exit 1; }
  cp "$OUT/ultar-loader.efi" "$W/loader-release.efi"
  LOADER_FEATURES=labor bash scripts/build-loader.sh >"$W/build-loader.log" 2>&1 \
    || { tail -20 "$W/build-loader.log"; echo "SECUREBOOT: FEHLER (laboratory loader build)"; exit 1; }
  cp "$OUT/ultar-loader.efi" "$W/loader-labor.efi"
  (cd kernel/ultar-loader && env -u CARGO_TARGET_DIR cargo build --release -q --features probe --bin tpm-probe --bin tpm-fault --bin sb-auth) \
    >>"$W/build-loader.log" 2>&1 || { tail -20 "$W/build-loader.log"; echo "SECUREBOOT: FEHLER (tpm-probe build)"; exit 1; }
  cp "$OUT/tpm-probe.efi" "$OUT/tpm-fault.efi" "$OUT/sb-auth.efi" "$W/"
fi
MK=${UVERITY_MK:-}
[ -n "$MK" ] || { cargo build --release -q -p ultar-verity --features werkzeug --bin uverity-mk; MK=${CARGO_TARGET_DIR:-target}/release/uverity-mk; }
KEYS=${SB_KEYS:-target/secureboot-lab}
[ -f "$KEYS/db.key" ] || bash tools/secureboot/sb.sh lab-keys "$KEYS"
# the release chain's Authenticode step on the host (medium with the release loader, encrypted test db key; B-07)
bash tools/release/test-authenticode.sh "$MK" "$W/kernel.efi" "$W/loader-release.efi" "$W/rel" >"$W/authenticode.log" 2>&1 \
  || { cat "$W/authenticode.log"; echo "SECUREBOOT: FEHLER (release chain, test-authenticode.sh)"; exit 1; }
cat "$W/authenticode.log"

# the reader of the anchor, here and on a real computer (tpmnv.py --geraet)
if command -v swtpm >/dev/null; then
  python3 tools/kern-test/tpmnv.py --selbsttest >"$W/tpmnv.log" 2>&1 || { cat "$W/tpmnv.log"; echo "SECUREBOOT: FEHLER (tpmnv.py --selbsttest)"; exit 1; }
fi
python3 tools/kern-test/secureboot.py "$W" "$MK" "$KEYS"
