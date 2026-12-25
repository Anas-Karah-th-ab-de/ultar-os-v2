#!/usr/bin/env bash
# Public OS release files from a clean checkout (run on builder B2 through rb.sh, see docs/archiv/integration/release.md §3):
#   out/release/ultar-os-<ver>-installer-x86_64.img.xz   USB installer (raw UEFI GPT image, xz), graphical installer
#                                                       session; NO preset account or password (installer's
#                                                       account step + ultar-firstboot)
#   out/release/ultar-os-<ver>-installer-x86_64-vmware.zip  the same installer as a VMware machine (no account)
#   out/release/update-<edition>/                        system update: kernel.efi, system.ext4(.xz), manifest.txt
#                                                       (unsigned), uupdate-sign, uverity-mk, uverity-sign; system.ext4 carries the
#                                                       verity area (hash tree, unsigned verity.conf), its root is in
#                                                       the manifest; signed + bundled by publish-update.sh
#   out/release/*.sha256, installer-screen.png           digest, screenshot of the QEMU start (INSTALLER-CHECK)
# VMWARE=1 also builds the VMware zip (tools/vm/make-vmware.sh). That image has a preset account with a random
# per-build password (out/vmware/UltarOS-v2.password) and no first-start account setup: it is for the owner's
# tests and is NOT published (docs/archiv/integration/release.md, open points).
# Signing and publishing happen on the release server (publish-release.sh); nothing here holds a release key.
set -euo pipefail
cd "$(dirname "$0")/../.."
VER=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "$VER" ] || { echo "BUILD-RELEASE: FEHLER (workspace version)"; exit 1; }
# the release is built from a commit: its time stamps every file, its id is named in them (HW-8d7b36cb ZB9: a copied
# tree without .git ended with status 2 and no word)
git rev-parse --verify -q HEAD >/dev/null 2>&1 || {
  echo "BUILD-RELEASE: FEHLER (no git checkout here - clone the repository, a copied tree without .git cannot be built)"
  exit 1
}
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  echo "BUILD-RELEASE: FEHLER (checkout not clean)"; git status --short | head; exit 1
fi
# reproducible release files (P7.1, docs/archiv/integration/release.md "Reproducible builds"): the time of the commit for
# every time stamp, no build paths in the programs (make-vmware.sh sets the rest); tools/ci/reproduzierbar.sh compares
umask 022
export ULTAR_BAUPFAD_FEST=1   # the fixed build path or none (scripts/baupfad.sh)
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
source scripts/baupfad.sh; baupfad_umgebung
REL=out/release; [ -n "${KEEP_RELEASE:-}" ] || rm -rf "$REL"; mkdir -p "$REL"
echo "== Ultar OS $VER from $(git rev-parse --short HEAD)"
# EDITION=phone: the phone edition on the Ultar kernel (x86_64 phones/tablets, QEMU)
EDITION=${EDITION:-desktop}
if [ "$EDITION" = phone ]; then N=UltarOS-v2-phone; IMG=ultar-os-$VER-phone-installer-x86_64.img; SHOT=phone-installer-screen
else N=UltarOS-v2; IMG=ultar-os-$VER-installer-x86_64.img; SHOT=installer-screen; fi
# The same kernel and system tree also become the system update (online and from a stick): payloads plus the
# unsigned manifest; publish-update.sh signs it on the release server and builds the .uup there.
UPD=$REL/update-$EDITION; rm -rf "$UPD"
# a release carries the Intel GuC/NPU/WLAN firmware: a missing file stops the build (OFFEN-PLAN 4.21)
# The build of ultar-llm for the graphics unit (OFFEN-PLAN 5.1d): without it the image computes the helper's
# model on the processor only, and Qwen4 (tier gross) not at all. Own compute path infer (Vulkan, MTP) beside
# llama.cpp; its kernels need glslc – a release without them would silently fall back, so it stops here.
command -v glslc >/dev/null || { echo "BUILD-RELEASE: FEHLER (glslc missing for the graphics build of ultar-llm)"; exit 1; }
LLM_GPU_FEATURES=infer bash scripts/build-ultar-llm-gpu.sh out/llm-gpu >"$REL/build-llm-gpu.log" 2>&1 || { tail -20 "$REL/build-llm-gpu.log"; echo "BUILD-RELEASE: FEHLER (llm-gpu)"; exit 1; }
# The static ultar-llm for processors with AVX2 (OFFEN-PLAN 3.17): the one for every PC computes with SSE2 only.
bash scripts/build-ultar-llm-avx2.sh out/llm-avx2 >"$REL/build-llm-avx2.log" 2>&1 || { tail -20 "$REL/build-llm-avx2.log"; echo "BUILD-RELEASE: FEHLER (llm-avx2)"; exit 1; }
# Ultar Office, the desktop's office suite (external/ibis-office): its package is built here from the parts
# tools/release/office-teile.sh made (ULTAR_OFFICE_BIN, ULTAR_OFFICE_RUNTIME, ULTAR_OFFICE_RUNTIME_LICENSES) and goes
# into the image (make-vmware.sh OFFICE_STAGING). A desktop release without it would ship no app for documents and
# workbooks (the small apps doc and sheet are the phone's only, tools/vm/system-apps.sh), so it stops here.
if [ "$EDITION" = desktop ]; then
  [ -n "${ULTAR_OFFICE_BIN:-}" ] || { echo "BUILD-RELEASE: FEHLER (ULTAR_OFFICE_BIN missing: Ultar Office, tools/release/office-teile.sh)"; exit 1; }
  bash tools/release/build-apps.sh out/office-staging ultar-office-suite >"$REL/build-office.log" 2>&1 || { tail -20 "$REL/build-office.log"; echo "BUILD-RELEASE: FEHLER (office-suite)"; exit 1; }
  grep -q '^office-suite' out/office-staging/apps.tsv || { tail -5 "$REL/build-office.log"; echo "BUILD-RELEASE: FEHLER (office-suite not packed)"; exit 1; }
  export OFFICE_STAGING=$PWD/out/office-staging
  # the runtime of the graphics build above comes from the same parts; without it no device would ever use that build
  for d in ${ULTAR_OFFICE_RUNTIME:-}; do [ "${d##*/}" != grafik-laufzeit ] || export GPU_RUNTIME=$d; done
  [ -n "${GPU_RUNTIME:-}" ] || { echo "BUILD-RELEASE: FEHLER (no grafik-laufzeit in ULTAR_OFFICE_RUNTIME)"; exit 1; }
  export GPU_RUNTIME_LICENSES=${ULTAR_OFFICE_RUNTIME_LICENSES:?}
fi
LLM_GPU_DIR=$PWD/out/llm-gpu LLM_AVX2_DIR=$PWD/out/llm-avx2 INTEL_FIRMWARE=${INTEL_FIRMWARE:-1} LICENCE_TEXTS=${LICENCE_TEXTS:-1} EDITION=$EDITION INSTALLER_IMG=1 UPDATE_OUT=$UPD bash tools/vm/make-vmware.sh
# the published kernel was built without the laboratory feature ferntest (mark in the kernel, OFFEN-PLAN 7.1b)
FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$UPD/kernel.efi" || { echo "BUILD-RELEASE: FEHLER (kernel with ferntest)"; exit 1; }
# ... and without the laboratory feature of the verified start (mark in the kernel, OFFEN-PLAN 7.3a)
VERITY_LABOR=0 bash tools/release/check-kern-verity.sh "$UPD/kernel.efi" || { echo "BUILD-RELEASE: FEHLER (kernel with verity-labor)"; exit 1; }
# ... and without the GPL-2.0 DisplayLink driver (mark in the kernel)
DISPLAYLINK_LABOR=0 bash tools/release/check-kern-gpl.sh "$UPD/kernel.efi" || { echo "BUILD-RELEASE: FEHLER (kernel with displaylink, GPL)"; exit 1; }
# the system image carries its verity area (tools/release/mkverity.sh, called by make-vmware.sh); its root goes
# into the manifest, the updater writes it into the slot record, the kernel compares it at start
MK=${CARGO_TARGET_DIR:-target}/release/uverity-mk
ROOT=$("$MK" root --image "$UPD/system.ext4") || { echo "BUILD-RELEASE: FEHLER (system.ext4 without verity area)"; exit 1; }
[[ "$ROOT" =~ ^[0-9a-f]{64}$ ]] || { echo "BUILD-RELEASE: FEHLER (verity root $ROOT)"; exit 1; }
# the licence texts of every part of others are in the finished image (OFFEN-PLAN 7.34 f), read back from its file system
if [ "${LICENCE_TEXTS:-1}" = 1 ]; then
  TREE=$(mktemp -d); /usr/sbin/debugfs -R "rdump / $TREE" "$UPD/system.ext4" >/dev/null 2>&1 || true
  python3 -I tools/ci/lieferkette.py --pruefe-abbild "$TREE" || { rm -rf "$TREE"; echo "BUILD-RELEASE: FEHLER (licence texts in system.ext4)"; exit 1; }
  rm -rf "$TREE"
fi
IFS=. read -r V_MAJ V_MIN V_PAT <<<"$VER"
# validity of the manifest from the commit time, not the build time (the release server signs it with its own times)
NOW=$SOURCE_DATE_EPOCH
SIGNER=${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/uupdate-sign
[ -x "$SIGNER" ] || { echo "BUILD-RELEASE: FEHLER (uupdate-sign missing)"; exit 1; }
"$SIGNER" manifest --out "$UPD/manifest.txt" --version "$VER" --rollback-index $((V_MAJ * 1000000 + V_MIN * 1000 + V_PAT)) \
  --channel "${UPDATE_CHANNEL:-stable}" --edition "$EDITION" --arch x86_64 --devices '*' \
  --min-version "${UPDATE_MIN_VERSION:-0.8.1}" --notes-key update.notes.generic \
  --created $((NOW - 600)) --expires $((NOW + 365 * 86400)) \
  --payload "kernel=$UPD/kernel.efi" --payload "system=$UPD/system.ext4:$ROOT" --lang en >/dev/null
cp "$SIGNER" "$UPD/uupdate-sign"; cp "$MK" "$UPD/uverity-mk"
# the release server signs the verity.conf with uverity-sign (sign-verity.sh image, called by publish-update.sh)
cargo build -q --locked --release -p ultar-secure --bin uverity-sign || { echo "BUILD-RELEASE: FEHLER (uverity-sign)"; exit 1; }
cp "${CARGO_TARGET_DIR:-target}/release/uverity-sign" "$UPD/uverity-sign"
(cd "$UPD" && xz -T0 -6 -k system.ext4 && sha256sum kernel.efi system.ext4 system.ext4.xz manifest.txt uupdate-sign uverity-mk uverity-sign >SHA256SUMS)
echo "== update payloads and manifest: $UPD"; cat "$UPD/manifest.txt"
xz -T0 -6 -c "out/vmware/$N-installer.img" >"$REL/$IMG.xz"
cp "out/vmware/$N-installer.png" "$REL/$SHOT.png" 2>/dev/null || cp "out/vmware/$N-installer.ppm" "$REL/$SHOT.ppm"
rm -f "out/vmware/$N-installer.img"
# The VMware machine of the installer (medium as SATA disk, empty NVMe target, no account): public as well.
cp "out/vmware/$N-installer.zip" "$REL/${IMG%.img}-vmware.zip"
if [ -n "${VMWARE:-}" ]; then
  bash tools/vm/make-vmware.sh
  cp out/vmware/UltarOS-v2.zip "$REL/ultar-os-$VER-vmware-PRIVATE.zip"
fi
(cd "$REL" && for f in *.xz *.zip; do [ -f "$f" ] && sha256sum "$f" >"$f.sha256"; done; ls -la; cat ./*.sha256)
echo "BUILD-RELEASE: ALLES OK ($VER)"
