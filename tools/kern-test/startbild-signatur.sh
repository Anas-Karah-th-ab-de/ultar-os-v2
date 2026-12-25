#!/usr/bin/env bash
# Start-image signature in QEMU (OFFEN-PLAN P3.2, P3.5, P3.7; docs/archiv/integration/boot-ab.md):
# the A/B loader starts a slot's kernel and \EFI\ULTAR\RESCUE.EFI only with a valid start-image signature
# (uverity-mk kern-sign: trailer UKS2, Ed25519 of a subkey whose certificate chains to a built-in root; the
# laboratory loader also trusts the development key as a root; P3.4).
#   good kernel → starts · changed kernel → refused, the confirmed other slot starts · both slots refused →
#   RESCUE.EFI starts (kernel in rescue mode) · rescue image changed too → message, back to the firmware ·
#   changed kernel of a trial → its 3 attempts are spent, the old slot starts, the trial slot is given up ·
#   the release loader refuses an image signed with the development key · a kernel of a certified subkey starts ·
#   a subkey outside its version range and the certificate of a foreign root are refused.
# Verdict line: "STARTBILD: ALLES OK (<n> checks)" or "STARTBILD: FEHLER …". Exit code 0 only when all passed.
# Needs: rustc/cargo 1.97 (+ rust-src), qemu-system-x86, ovmf, mtools, dosfstools, python3. No system partition is
# built: each start is followed up to the kernel's first line about the slot (about 1 minute under TCG).
# KERN=<ultar-kern.efi> takes a kernel already built (else scripts/build-kern.sh builds one).
# SB_WORK=<dir>: where the work directory is made (default $TMPDIR or /tmp); SB_KEEP=1 keeps it (serial logs).
set -euo pipefail
cd "$(dirname "$0")/../.."
for tool in qemu-system-x86_64 mkfs.vfat mcopy mmd python3 cargo; do
  command -v "$tool" >/dev/null || { echo "STARTBILD: FEHLER (tool missing: $tool)"; exit 1; }
done
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do
  [ -f "$f" ] || { echo "STARTBILD: FEHLER (firmware missing: $f)"; exit 1; }
done
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export CARGO_INCREMENTAL=0
mkdir -p "${SB_WORK:-${TMPDIR:-/tmp}}"
W=$(mktemp -d "${SB_WORK:-${TMPDIR:-/tmp}}/startbild.XXXXXX")
cleanup() { [ -n "${SB_KEEP:-}" ] || rm -rf "$W"; }
trap cleanup EXIT

# 1) kernel, laboratory and release loader, signing tool
if [ -z "${KERN:-}" ]; then
  env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 \
    || { tail -20 "$W/build-kern.log"; echo "STARTBILD: FEHLER (kernel build)"; exit 1; }
  KERN=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
fi
cp "$KERN" "$W/kernel.efi"
# LOADER_RELEASE, LOADER_LABOR (vorbau.sh lader): the two loaders already built
if [ -n "${LOADER_RELEASE:-}" ] && [ -n "${LOADER_LABOR:-}" ]; then
  cp "$LOADER_RELEASE" "$W/loader-release.efi"; cp "$LOADER_LABOR" "$W/loader-labor.efi"
else
  LOADER=kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
  bash scripts/build-loader.sh >"$W/build-loader.log" 2>&1 || { tail -20 "$W/build-loader.log"; echo "STARTBILD: FEHLER (loader build)"; exit 1; }
  cp "$LOADER" "$W/loader-release.efi"
  LOADER_FEATURES=labor bash scripts/build-loader.sh >>"$W/build-loader.log" 2>&1 \
    || { tail -20 "$W/build-loader.log"; echo "STARTBILD: FEHLER (laboratory loader build)"; exit 1; }
  cp "$LOADER" "$W/loader-labor.efi"
fi
MK=${UVERITY_MK:-}
[ -n "$MK" ] || { cargo build --release -q -p ultar-verity --features werkzeug --bin uverity-mk; MK=${CARGO_TARGET_DIR:-target}/release/uverity-mk; }

python3 tools/kern-test/startbild.py "$W" "$MK"
