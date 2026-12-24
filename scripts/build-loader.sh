#!/usr/bin/env bash
# Builds the Ultar A/B loader (kernel/ultar-loader, UEFI) → kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
# It is \EFI\BOOT\BOOTX64.EFI on ULTAR-EFI of an installed system: it chooses the slot and starts that slot's kernel
# – only with a valid start-image signature (docs/archiv/integration/boot-ab.md).
#   LOADER_FEATURES=labor …   laboratory loader: trusts the open development key as a root besides boot-root.ed25519 (images
#                             signed with `uverity-mk kern-sign --key system/core/ultar-secure/keys/verity-dev.secret`);
#                             says so at every start; never for a release (tools/release/check-loader.sh)
set -euo pipefail
cd "$(dirname "$0")/../kernel/ultar-loader"
# RUST_PAKET=0: rustup's toolchain although Ubuntu's package is there (tools/ci/reproduzierbar.sh)
[ "${RUST_PAKET:-1}" != 0 ] && [ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export RUSTC_BOOTSTRAP=1
# through the fixed build path (reproducible, scripts/baupfad.sh)
source ../../scripts/baupfad.sh
(unset CARGO_TARGET_DIR; baupfad_cargo kernel/ultar-loader build --locked --release ${LOADER_FEATURES:+--features "$LOADER_FEATURES"})
EFI=target/x86_64-unknown-uefi/release/ultar-loader.efi
ls -la "$EFI"
case " ${LOADER_FEATURES:-} " in *labor*) LADER_LABOR=1 ;; *) LADER_LABOR=0 ;; esac
LADER_LABOR=$LADER_LABOR bash ../../tools/release/check-loader.sh "$EFI"
