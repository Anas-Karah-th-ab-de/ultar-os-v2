#!/bin/sh
# Signs the verity configuration of a system image on the release server (docs/archiv/integration/verity-start.md).
# Run as root.
#   sign-verity.sh <uverity-sign> <verity.conf> <verity.sig>                       a verity.conf as a file (stage0)
#   sign-verity.sh image <uverity-sign> <uverity-mk> <file> [<byte offset>]        the verity area of a system image
#                                                                                   (Ultar kernel, OFFEN-PLAN 7.3)
#   sign-verity.sh installer <uverity-sign> <uverity-mk> <medium>                   the system of an installation medium:
#                                                                                   .img, .img.xz or the VMware .zip; also
#                                                                                   its kernel and its RESCUE.EFI (below)
#   sign-verity.sh kernel <uverity-mk> <file> <kernel|rescue> <version>             start-image signature of a kernel file
#                                                                                   (kernel.efi of an update; P3.2/P3.5)
# verity.conf must carry rollback_index= (the number build-release.sh puts into the update manifest) and
# state_dev=. The secret key stays here: it is the update key (publish-update.sh keygen), whose public half
# is built into stage0 and the Ultar kernel from rootfs/etc/ultar/update-keys/. The result is checked with the keys
# built into the tool, which are the keys a shipped stage0 / release kernel trusts; a signature that only a
# laboratory key covers fails.
# `image`: the verity.conf is taken from the image's verity area (tools/release/mkverity.sh wrote it, unsigned),
# signed, the signature written into the area, and the whole image checked the way the release kernel will check
# it (signature with the built-in keys, every data block against the hash tree). <file> is system.ext4 of the
# update (or a partition at a byte offset). `installer`: the same for the partition ultar-compat of an installation
# medium (publish-release.sh calls it for the installer .img.xz and its VMware .zip). The bytes of the file change:
# the update manifest's digest must be made afterwards (publish-update.sh does that).
# Under the offline root (OFFEN-PLAN 7.34 b): with VERITY_KEY=<secret|ext:name> VERITY_CERT=<verity.cert> the verity
# area of `image` and `installer` is signed by that subkey with its certificate (form UVR2) instead of by the update key.
# Off by default: only kernels from 23.12.2026 on read it, so the image must come with its own kernel (a full
# system update or a medium; never a system partition alone).
# Start images (docs/archiv/integration/boot-ab.md, "Start-image signature"): the A/B loader starts a slot's kernel and
# \EFI\ULTAR\RESCUE.EFI only with a valid start-image signature (uverity-mk kern-sign: a 256-byte trailer UKS2
# behind the PE image, signed by a subkey whose certificate chains to a root built into the loader). `kernel` signs
# a kernel file (the file grows by 256 bytes; publish-update.sh makes the manifest's size and digest anew);
# `installer` signs the medium's partition ultar-kernel (copied into slot A) and RESCUE.EFI on its ULTAR-EFI (copied
# to the installed start partition; needs mtools). Each is checked with the roots built into the tool afterwards
# (`kern-check`), the roots a release loader trusts.
# Start-image key per role (<role> = kernel or rescue; docs/archiv/integration/secure-boot.md, "Key ceremony"):
#   BOOT_KEY=<secret> BOOT_CERT=<128-byte certificate>   explicitly (both roles of one run);
#   else $BOOT_DIR/<role>.secret + $BOOT_DIR/<role>.cert when both are there (BOOT_DIR default /var/lib/ultar-sign/boot:
#   the subkey and the certificate the offline root issued; the root never comes onto this server);
#   else, as before, the update key certifying itself – valid only while it is itself a root (boot-root.ed25519).
# A key may also be `ext:<name>` (a key service; ULTAR_SIGNER names the signer program, system/core/ultar-signer):
# VERITY_SECRET=ext:update; BOOT_KEY=ext:boot-{role} BOOT_CERT=<dir>/{role}.cert – `{role}` stands for kernel or rescue
# (the GitHub delivery, docs/archiv/integration/delivery.md).
# Secure Boot (docs/archiv/integration/secure-boot.md, "Release chain"; audit B-07): BEFORE its trailer every start image
# gets Authenticode with the db key (authenticode.sh beside this script: SB_DB_KEY, SB_DB_CERT, SB_PASS_FILE; an
# encrypted key or a PKCS#11 token, never the update key). `kernel` signs the kernel file; `installer` signs the
# medium's own kernel (ULTAR-INSTALL \EFI\BOOT\BOOTX64.EFI), the release loader and RESCUE.EFI on ULTAR-EFI and the
# kernel of ultar-kernel. Afterwards every one is checked again (sbverify of the PE image without the trailer, the
# bytes the firmware checks). Without the db key nothing is signed: a release start image without Authenticode is
# not published.
set -eu
SECRET=${VERITY_SECRET:-/var/lib/ultar-sign/update/update.secret}
fail() { echo "SIGN-VERITY: FEHLER ($*)" >&2; exit 1; }
# key_ok <key>: a readable key file, or ext:<name> with a signer program
key_ok() {
  case "$1" in
  ext:?*) [ -n "${ULTAR_SIGNER:-}" ] || fail "$1 needs ULTAR_SIGNER (the signer program)" ;;
  *) [ -r "$1" ] ;;
  esac
}
key_ok "$SECRET" || fail "no update key; run: publish-update.sh keygen <uupdate-sign>"
# publication lock (release-guard.sh): a private build, a laboratory loader or kernel is never signed
guard() { sh "$(dirname "$0")/release-guard.sh" "$@" >/dev/null || fail "release-guard refused $*"; }
# Authenticode with the Secure Boot db key (sb_open, sb_file, sb_medium, sb_check, …)
# shellcheck source=authenticode.sh
. "$(dirname "$0")/authenticode.sh"

# sign_area <image> <where…>: signs the verity area of the system partition at <where> (--offset <n> or --part <name>)
sign_area() {
  AREA=$1; shift
  [ -w "$AREA" ] || fail "cannot write $AREA"
  if [ -n "${VERITY_CERT:-}" ]; then
    [ -r "$VERITY_CERT" ] || fail "no certificate $VERITY_CERT"
    key_ok "${VERITY_KEY:?VERITY_CERT needs VERITY_KEY}" || fail "no verity key $VERITY_KEY"
    "$MK" sign --image "$AREA" "$@" --key "$VERITY_KEY" --cert "$VERITY_CERT" >/dev/null || fail "signing with the certificate $VERITY_CERT"
    "$MK" check --image "$AREA" "$@" >"$T/check" || { cat "$T/check" >&2; fail "$AREA does not pass the release kernel's check"; }
    echo "SIGN-VERITY: OK ($AREA: $(cat "$T/check"), certificate)"
    return 0
  fi
  "$MK" conf --image "$AREA" "$@" --out "$T/verity.conf" || fail "$AREA has no verity area (tools/release/mkverity.sh)"
  "$TOOL" sign --conf "$T/verity.conf" --key "$SECRET" --out "$T/verity.sig" >/dev/null || fail "signing failed"
  "$TOOL" verify --conf "$T/verity.conf" --sig "$T/verity.sig" >/dev/null || fail "the signature does not verify with the built-in release key"
  "$MK" embed --image "$AREA" "$@" --sig "$T/verity.sig" || fail "embedding the signature"
  "$MK" check --image "$AREA" "$@" >"$T/check" || { cat "$T/check" >&2; fail "$AREA does not pass the release kernel's check"; }
  echo "SIGN-VERITY: OK ($AREA: $(cat "$T/check"))"
}

# sign_start <uverity-mk> <file> <role> <version> [--part <name>]: start-image signature, then the loader's check
sign_start() {
  SMK=$1; SF=$2; SROLE=$3; SVER=$4; shift 4
  SKEY=$(printf '%s' "${BOOT_KEY:-}" | sed "s/{role}/$SROLE/g"); SCERT=$(printf '%s' "${BOOT_CERT:-}" | sed "s/{role}/$SROLE/g")
  BD=${BOOT_DIR:-/var/lib/ultar-sign/boot}
  if [ -z "$SKEY$SCERT" ] && [ -r "$BD/$SROLE.secret" ] && [ -r "$BD/$SROLE.cert" ]; then SKEY=$BD/$SROLE.secret; SCERT=$BD/$SROLE.cert; fi
  [ -n "$SKEY" ] || SKEY=$SECRET
  key_ok "$SKEY" || fail "no start-image key $SKEY"
  if [ -n "$SCERT" ]; then
    [ -r "$SCERT" ] || fail "no certificate $SCERT"
    "$SMK" kern-sign --image "$SF" "$@" --role "$SROLE" --version "$SVER" --key "$SKEY" --cert "$SCERT" >/dev/null || fail "start-image signature of $SF ($SROLE, certificate $SCERT)"
  else
    "$SMK" kern-sign --image "$SF" "$@" --role "$SROLE" --version "$SVER" --key "$SKEY" >/dev/null || fail "start-image signature of $SF ($SROLE)"
  fi
  "$SMK" kern-check --image "$SF" "$@" --role "$SROLE" >"$T/kcheck" || fail "$SF ($SROLE) does not pass the release loader's check"
  echo "SIGN-VERITY: OK ($SF: $(cat "$T/kcheck"))"
}

# sign_medium_start <medium.img>: the kernel partition and RESCUE.EFI of an installation medium; the version is the
# rollback_index of the medium's verity.conf
sign_medium_start() {
  MI=$1
  "$MK" conf --image "$MI" --part ultar-compat --out "$T/medium.conf" || fail "$MI has no verity area"
  MVER=$(sed -n 's/^rollback_index=//p' "$T/medium.conf")
  case "$MVER" in ''|*[!0-9]*) fail "$MI: no rollback_index in verity.conf" ;; esac
  sign_start "$MK" "$MI" kernel "$MVER" --part ultar-kernel
  command -v mcopy >/dev/null || fail "mtools missing (RESCUE.EFI on the medium's ULTAR-EFI)"
  EOFF=$("$MK" part --image "$MI" --part ULTAR-EFI | cut -d' ' -f1) || fail "$MI has no ULTAR-EFI"
  EPARK=$(sb_esp_open "$MI" "$EOFF")
  mcopy -n -i "$MI@@$EOFF" ::/EFI/ULTAR/RESCUE.EFI "$T/rescue.efi" 2>/dev/null || fail "$MI has no \\EFI\\ULTAR\\RESCUE.EFI"
  sign_start "$MK" "$T/rescue.efi" rescue "$MVER"
  mcopy -o -i "$MI@@$EOFF" "$T/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI || fail "writing RESCUE.EFI back"
  sb_esp_close "$MI" "$EOFF" "$EPARK"
}

case "${1:-}" in
kernel)
  MK=${2:?the uverity-mk program}; KF=${3:?the kernel file}; KROLE=${4:?kernel or rescue}; KVER=${5:?the version number}
  [ -x "$MK" ] || fail "not a program: $MK"
  guard "$KF"
  T=$(mktemp -d); trap 'sb_close; rm -rf "$T"' EXIT
  sb_open
  sb_file "$MK" "$KF"
  sign_start "$MK" "$KF" "$KROLE" "$KVER"
  sb_check "$MK" "$KF"
  exit 0 ;;
image|installer)
  MODE=$1; TOOL=${2:?the uverity-sign program}; MK=${3:?the uverity-mk program}; IMG=${4:?the image}
  [ -x "$TOOL" ] || fail "not a program: $TOOL"
  [ -x "$MK" ] || fail "not a program: $MK"
  guard "$IMG"
  T=$(mktemp -d); trap 'sb_close; rm -rf "$T"' EXIT
  if [ "$MODE" = image ]; then
    sign_area "$IMG" --offset "${5:-0}"
    exit 0
  fi
  # installation medium: the installer copies its partition ultar-compat into slot A, which the release kernel
  # mounts only with a signature; the medium is changed in place (its .sha256 must be made afterwards). Its start
  # images: Authenticode first, then the trailers, then Authenticode checked again.
  sb_open
  case "$IMG" in
  *.img) sign_area "$IMG" --part ultar-compat; sb_medium "$MK" "$IMG"; sign_medium_start "$IMG"; sb_medium_check "$MK" "$IMG" ;;
  *.img.xz)
    xz -dc "$IMG" >"$T/medium.img" || fail "unpacking $IMG"
    sign_area "$T/medium.img" --part ultar-compat; sb_medium "$MK" "$T/medium.img"; sign_medium_start "$T/medium.img"; sb_medium_check "$MK" "$T/medium.img"
    xz -T0 -6 -c "$T/medium.img" >"$IMG.new" && mv "$IMG.new" "$IMG" || fail "packing $IMG" ;;
  *.zip)
    # the VMware machine (tools/vm/make-vmware.sh): the medium is the one *-medium.vmdk in it
    command -v qemu-img >/dev/null || fail "qemu-img missing (needed for the VMware medium)"
    M=$(python3 -c 'import sys,zipfile; n=[x for x in zipfile.ZipFile(sys.argv[1]).namelist() if x.endswith("-medium.vmdk")]; print(n[0] if len(n)==1 else "")' "$IMG")
    [ -n "$M" ] || fail "$IMG holds no single *-medium.vmdk"
    python3 -c 'import sys,zipfile,shutil; shutil.copyfileobj(zipfile.ZipFile(sys.argv[1]).open(sys.argv[2]), open(sys.argv[3],"wb"))' "$IMG" "$M" "$T/medium.vmdk" || fail "unpacking $M"
    qemu-img convert -f vmdk -O raw "$T/medium.vmdk" "$T/medium.img" || fail "vmdk to raw"
    sign_area "$T/medium.img" --part ultar-compat; sb_medium "$MK" "$T/medium.img"; sign_medium_start "$T/medium.img"; sb_medium_check "$MK" "$T/medium.img"
    rm -f "$T/medium.vmdk"
    qemu-img convert -f raw -O vmdk -o subformat=monolithicSparse,adapter_type=lsilogic "$T/medium.img" "$T/medium.vmdk" || fail "raw to vmdk"
    python3 - "$IMG" "$M" "$T/medium.vmdk" "$IMG.new" <<'PY' || fail "packing $IMG"
import shutil, sys, zipfile
src, member, vmdk, out = sys.argv[1:5]
with zipfile.ZipFile(src) as a, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as b:
    for i in a.infolist():
        if i.filename == member:
            b.write(vmdk, member)
        else:
            with a.open(i) as r, b.open(i, "w") as w:
                shutil.copyfileobj(r, w)
PY
    mv "$IMG.new" "$IMG" ;;
  *) fail "not an installation medium (.img, .img.xz, .zip): $IMG" ;;
  esac
  exit 0 ;;
esac

TOOL=${1:?the uverity-sign program}
CONF=${2:?the verity.conf to sign}
OUT=${3:?where to write verity.sig}
[ -x "$TOOL" ] || fail "not a program: $TOOL"
[ -r "$CONF" ] || fail "cannot read $CONF"

"$TOOL" sign --conf "$CONF" --key "$SECRET" --out "$OUT" >/dev/null || fail "signing failed"
"$TOOL" verify --conf "$CONF" --sig "$OUT" >/dev/null || fail "$OUT does not verify with the built-in release key"
echo "SIGN-VERITY: OK ($OUT)"
