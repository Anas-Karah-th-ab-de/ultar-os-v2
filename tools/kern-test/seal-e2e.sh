#!/usr/bin/env bash
# The data key sealed in the TPM (VS-1) through the real start chain in QEMU: OVMF + swtpm + laboratory loader +
# kernel + LUKS2 data partition (docs/archiv/integration/installer-boot.md, "Sealed data key"). Steps in seal-e2e.py:
# enrolment record sealed and cleared, /data opened without passphrase · PIN prompt (wrong refused, right opens) ·
# another boot program first (other PCR 4): TPM refuses, no PIN asked · tpm2-tools as another OS: refused ·
# Escape at the PIN: /data stays locked. Verdict: "SEAL-E2E: ALLES OK (<n> checks)" or "SEAL-E2E: FEHLER …".
# Needs: qemu-system-x86, ovmf, swtpm, mtools, dosfstools, e2fsprogs, cryptsetup (luksFormat on a file only),
# python3-cryptography; tpm2-tools for step 4 (skipped without). KERN=<ultar-kern.efi> takes a test
# kernel already built (feature konsole: the gate types `aus` at its console).
# SB_WORK=<dir>, SB_KEEP=1 as in startbild-signatur.sh. About 5 starts, 3–5 minutes under TCG.
set -euo pipefail
cd "$(dirname "$0")/../.."
for tool in qemu-system-x86_64 swtpm mkfs.vfat mcopy mmd mke2fs cryptsetup python3 cargo; do
  command -v "$tool" >/dev/null || { echo "SEAL-E2E: FEHLER (tool missing: $tool)"; exit 1; }
done
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export CARGO_INCREMENTAL=0
mkdir -p "${SB_WORK:-${TMPDIR:-/tmp}}"
W=$(mktemp -d "${SB_WORK:-${TMPDIR:-/tmp}}/seal.XXXXXX")
cleanup() { [ -n "${SB_KEEP:-}" ] || rm -rf "$W"; }
trap cleanup EXIT
if [ -z "${KERN:-}" ]; then
  KERN_KONSOLE=1 env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 \
    || { tail -20 "$W/build-kern.log"; echo "SEAL-E2E: FEHLER (kernel build)"; exit 1; }
  KERN=kernel/ultar-kern/target/konsole/ultar-kern.efi
fi
cp "$KERN" "$W/kernel.efi"
# LOADER_RELEASE, LOADER_LABOR (vorbau.sh lader): the two loaders already built
if [ -n "${LOADER_RELEASE:-}" ] && [ -n "${LOADER_LABOR:-}" ]; then
  cp "$LOADER_RELEASE" "$W/loader-release.efi"; cp "$LOADER_LABOR" "$W/loader-labor.efi"
else
  LOADER=kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
  bash scripts/build-loader.sh >"$W/build-loader.log" 2>&1 || { tail -20 "$W/build-loader.log"; echo "SEAL-E2E: FEHLER (loader build)"; exit 1; }
  cp "$LOADER" "$W/loader-release.efi"
  LOADER_FEATURES=labor bash scripts/build-loader.sh >>"$W/build-loader.log" 2>&1 \
    || { tail -20 "$W/build-loader.log"; echo "SEAL-E2E: FEHLER (laboratory loader build)"; exit 1; }
  cp "$LOADER" "$W/loader-labor.efi"
fi
MK=${UVERITY_MK:-}
[ -n "$MK" ] || { cargo build --release -q -p ultar-verity --features werkzeug --bin uverity-mk; MK=${CARGO_TARGET_DIR:-target}/release/uverity-mk; }
PYTHONPATH=tools/kern-test python3 tools/kern-test/seal-e2e.py "$W" "$MK"
