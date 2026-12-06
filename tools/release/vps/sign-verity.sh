#!/bin/sh
# Signs the verity configuration of a system image on the release server (docs/integration/verity-start.md).
# Run as root.
#   sign-verity.sh <uverity-sign> <verity.conf> <verity.sig>                       a verity.conf as a file (stage0)
#   sign-verity.sh image <uverity-sign> <uverity-mk> <file> [<byte offset>]        the verity area of a system image
#                                                                                   (Ultar kernel, OFFEN-PLAN 7.3)
#   sign-verity.sh installer <uverity-sign> <uverity-mk> <medium>                   the system of an installation medium:
#                                                                                   .img, .img.xz or the VMware .zip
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
set -eu
SECRET=${VERITY_SECRET:-/var/lib/ultar-sign/update/update.secret}
fail() { echo "SIGN-VERITY: FEHLER ($*)" >&2; exit 1; }
[ -r "$SECRET" ] || fail "no update key; run: publish-update.sh keygen <uupdate-sign>"

# sign_area <image> <where…>: signs the verity area of the system partition at <where> (--offset <n> or --part <name>)
sign_area() {
  AREA=$1; shift
  [ -w "$AREA" ] || fail "cannot write $AREA"
  "$MK" conf --image "$AREA" "$@" --out "$T/verity.conf" || fail "$AREA has no verity area (tools/release/mkverity.sh)"
  "$TOOL" sign --conf "$T/verity.conf" --key "$SECRET" --out "$T/verity.sig" >/dev/null || fail "signing failed"
  "$TOOL" verify --conf "$T/verity.conf" --sig "$T/verity.sig" >/dev/null || fail "the signature does not verify with the built-in release key"
  "$MK" embed --image "$AREA" "$@" --sig "$T/verity.sig" || fail "embedding the signature"
  "$MK" check --image "$AREA" "$@" >"$T/check" || { cat "$T/check" >&2; fail "$AREA does not pass the release kernel's check"; }
  echo "SIGN-VERITY: OK ($AREA: $(cat "$T/check"))"
}

case "${1:-}" in
image|installer)
  MODE=$1; TOOL=${2:?the uverity-sign program}; MK=${3:?the uverity-mk program}; IMG=${4:?the image}
  [ -x "$TOOL" ] || fail "not a program: $TOOL"
  [ -x "$MK" ] || fail "not a program: $MK"
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  if [ "$MODE" = image ]; then
    sign_area "$IMG" --offset "${5:-0}"
    exit 0
  fi
  # installation medium: the installer copies its partition ultar-compat into slot A, which the release kernel
  # mounts only with a signature; the medium is changed in place (its .sha256 must be made afterwards)
  case "$IMG" in
  *.img) sign_area "$IMG" --part ultar-compat ;;
  *.img.xz)
    xz -dc "$IMG" >"$T/medium.img" || fail "unpacking $IMG"
    sign_area "$T/medium.img" --part ultar-compat
    xz -T0 -6 -c "$T/medium.img" >"$IMG.new" && mv "$IMG.new" "$IMG" || fail "packing $IMG" ;;
  *.zip)
    # the VMware machine (tools/vm/make-vmware.sh): the medium is the one *-medium.vmdk in it
    command -v qemu-img >/dev/null || fail "qemu-img missing (needed for the VMware medium)"
    M=$(python3 -c 'import sys,zipfile; n=[x for x in zipfile.ZipFile(sys.argv[1]).namelist() if x.endswith("-medium.vmdk")]; print(n[0] if len(n)==1 else "")' "$IMG")
    [ -n "$M" ] || fail "$IMG holds no single *-medium.vmdk"
    python3 -c 'import sys,zipfile,shutil; shutil.copyfileobj(zipfile.ZipFile(sys.argv[1]).open(sys.argv[2]), open(sys.argv[3],"wb"))' "$IMG" "$M" "$T/medium.vmdk" || fail "unpacking $M"
    qemu-img convert -f vmdk -O raw "$T/medium.vmdk" "$T/medium.img" || fail "vmdk to raw"
    sign_area "$T/medium.img" --part ultar-compat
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
