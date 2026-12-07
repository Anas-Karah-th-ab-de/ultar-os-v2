#!/usr/bin/env bash
# Secure Boot with Ultar's own keys (OFFEN-PLAN P3.1, ROADMAP-SECURITY S8; docs/integration/secure-boot.md).
#
#   sb.sh keys <dir>                    makes PK, KEK and db (RSA 2048, X.509, 10 years) and an owner GUID in <dir>
#   sb.sh sign <dir> <in.efi> <out.efi> signs a UEFI program with the db key (Authenticode, sbsign) and checks it
#   sb.sh vars <dir> <out-vars.fd> [<in-vars.fd>]
#                                       an OVMF variable store with PK/KEK/db enrolled and Secure Boot on
#                                       (no Microsoft keys; default input /usr/share/OVMF/OVMF_VARS_4M.fd)
#
# Development keys: made per build tree under target/ (never committed: target/ is ignored), e.g.
#   bash tools/secureboot/sb.sh keys target/secureboot-dev
# Release keys: made and kept OFFLINE (ARCHITECTURE-DECISION-SECURITY: master key offline); only the three
# certificates (*.crt / *.pem, public) leave that machine for enrolment on a device. The loader is signed there.
# Order for a start image under Secure Boot: first `sign` (Authenticode for the firmware), then
# `uverity-mk kern-sign` (the 128-byte start-image trailer behind the signed PE image, for the loader).
# Needs: openssl, sbsigntool (sbsign, sbverify), python3-virt-firmware (virt-fw-vars).
set -euo pipefail
die() { echo "SB: FEHLER ($*)" >&2; exit 1; }
need() { command -v "$1" >/dev/null || die "tool missing: $1"; }

keys() {
  local d=$1
  need openssl
  [ -e "$d/db.key" ] && die "$d already holds keys; not overwritten"
  mkdir -p "$d"
  ( umask 077
    for k in PK KEK db; do
      openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 3650 -subj "/CN=Ultar OS $k (${SB_CN:-development})/" \
        -keyout "$d/$k.key" -out "$d/$k.crt" 2>/dev/null || die "openssl $k"
    done )
  python3 -c 'import uuid; print(uuid.uuid4())' >"$d/owner.guid"
  echo "SB: keys PK, KEK, db in $d (owner $(cat "$d/owner.guid"))"
}

sign() {
  local d=$1 in=$2 out=$3
  need sbsign; need sbverify
  [ -f "$d/db.key" ] || die "no db key in $d"
  sbsign --key "$d/db.key" --cert "$d/db.crt" --output "$out" "$in" 2>/dev/null || die "sbsign $in"
  sbverify --cert "$d/db.crt" "$out" >/dev/null 2>&1 || die "sbverify $out"
  echo "SB: $out signed with db"
}

vars() {
  local d=$1 out=$2 in=${3:-/usr/share/OVMF/OVMF_VARS_4M.fd}
  need virt-fw-vars
  local g; g=$(cat "$d/owner.guid")
  virt-fw-vars -i "$in" -o "$out" --no-microsoft --set-pk "$g" "$d/PK.crt" --add-kek "$g" "$d/KEK.crt" \
    --add-db "$g" "$d/db.crt" --secure-boot >/dev/null 2>&1 || die "virt-fw-vars"
  echo "SB: $out with PK/KEK/db of $d, Secure Boot on"
}

case "${1:-}" in
  keys) [ $# = 2 ] || die "usage: sb.sh keys <dir>"; keys "$2" ;;
  sign) [ $# = 4 ] || die "usage: sb.sh sign <dir> <in.efi> <out.efi>"; sign "$2" "$3" "$4" ;;
  vars) [ $# -ge 3 ] || die "usage: sb.sh vars <dir> <out-vars.fd> [<in-vars.fd>]"; vars "$2" "$3" "${4:-}" ;;
  *) sed -n '2,20p' "$0"; exit 2 ;;
esac
