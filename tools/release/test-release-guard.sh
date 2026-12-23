#!/bin/bash
# Test of the publication lock (tools/release/vps/release-guard.sh, PRE-PRODUCTION-REMEDIATION-PLAN 2.2, B-08):
# a private build, a laboratory loader and a laboratory kernel are refused – as a file, inside .xz, .gz and .zip –
# and publish-release.sh and sign-verity.sh stop before they copy or sign anything. Runs in the CI (job gate).
#   bash tools/release/test-release-guard.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
G=tools/release/vps/release-guard.sh
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
FAILS=0
ok() { echo "  ok   $*"; }
bad() { echo "  FAIL $*"; FAILS=$((FAILS + 1)); }
# expect <0|1> <what> <command…>: the command must end with the given status (0 accepted, 1 refused)
expect() {
  want=$1; what=$2; shift 2
  if "$@" >"$T/out" 2>&1; then got=0; else got=1; fi
  if [ "$got" = "$want" ]; then ok "$what"; else bad "$what (status $got, wanted $want)"; sed 's/^/       /' "$T/out"; fi
}

head -c 300000 /dev/urandom >"$T/rand"
mk() { # mk <name> <mark or empty>: random bytes with the mark in the middle
  { head -c 150000 "$T/rand"; printf '%s' "$2"; tail -c 150000 "$T/rand"; } >"$T/$1"
}
mk release.efi ''
mk lader.efi 'ULTAR-KENNUNG:LADER=LABOR'
mk kern.efi 'ULTAR-KENNUNG:VERITY=LABOR'
mk konsole.efi 'ULTAR-KENNUNG:KONSOLE=AN'
mk medium.img ''
cp "$T/lader.efi" "$T/lab-medium.img"
xz -T1 -0 -k -c "$T/medium.img" >"$T/ultar-os-installer.img.xz"
xz -T1 -0 -k -c "$T/kern.efi" >"$T/ultar-os-lab-installer.img.xz"
gzip -c "$T/lader.efi" >"$T/lader.efi.gz"
(cd "$T" && mkdir z && cp medium.img z/UltarOS-medium.vmdk && cp lader.efi z/UltarOS-lab.vmdk \
  && cd z && zip -q ../ok-vmware.zip UltarOS-medium.vmdk && zip -q ../lab-vmware.zip UltarOS-medium.vmdk UltarOS-lab.vmdk)
cp "$T/ok-vmware.zip" "$T/ultar-os-1.0.0-vmware-PRIVATE.zip"
head -c 1000 "$T/ultar-os-installer.img.xz" >"$T/broken.img.xz"

echo "== release-guard.sh"
expect 0 "release build (file)" sh "$G" "$T/release.efi"
expect 0 "release medium (.img.xz)" sh "$G" "$T/ultar-os-installer.img.xz"
expect 0 "release VMware machine (.zip)" sh "$G" "$T/ok-vmware.zip"
expect 0 "several release files" sh "$G" "$T/release.efi" "$T/medium.img" "$T/ok-vmware.zip"
expect 1 "laboratory loader (file)" sh "$G" "$T/lader.efi"
expect 1 "laboratory kernel (file)" sh "$G" "$T/kern.efi"
expect 1 "test kernel with the console (file)" sh "$G" "$T/konsole.efi"
expect 1 "laboratory loader in an image" sh "$G" "$T/lab-medium.img"
expect 1 "laboratory kernel inside .img.xz" sh "$G" "$T/ultar-os-lab-installer.img.xz"
expect 1 "laboratory loader inside .gz" sh "$G" "$T/lader.efi.gz"
expect 1 "laboratory loader in a .zip member" sh "$G" "$T/lab-vmware.zip"
expect 1 "private build (name *PRIVATE*)" sh "$G" "$T/ultar-os-1.0.0-vmware-PRIVATE.zip"
expect 1 "one refused file among release files" sh "$G" "$T/release.efi" "$T/kern.efi"
expect 1 "damaged .xz" sh "$G" "$T/broken.img.xz"
expect 1 "missing file" sh "$G" "$T/nothing.efi"
expect 1 "no file" sh "$G"

echo "== sign-verity.sh stops before signing"
echo secret >"$T/update.secret"
printf '#!/bin/sh\necho SIGNED >>"%s/signed"\n' "$T" >"$T/uverity-mk"; chmod +x "$T/uverity-mk"
cp "$T/uverity-mk" "$T/uverity-sign"
expect 1 "kernel: laboratory kernel" env VERITY_SECRET="$T/update.secret" sh tools/release/vps/sign-verity.sh kernel "$T/uverity-mk" "$T/kern.efi" kernel 7
expect 1 "image: laboratory loader in the image" env VERITY_SECRET="$T/update.secret" sh tools/release/vps/sign-verity.sh image "$T/uverity-sign" "$T/uverity-mk" "$T/lab-medium.img"
expect 1 "installer: laboratory kernel in the medium" env VERITY_SECRET="$T/update.secret" sh tools/release/vps/sign-verity.sh installer "$T/uverity-sign" "$T/uverity-mk" "$T/ultar-os-lab-installer.img.xz"
if [ -e "$T/signed" ]; then bad "a signing program ran for a refused file"; else ok "no signing program ran"; fi

echo "== publish-release.sh stops before copying"
echo '{"de":"x"}' >"$T/notes.json"
expect 1 "private VMware machine" bash tools/release/vps/publish-release.sh 1.0.0 stable "$T/notes.json" "$T/ultar-os-1.0.0-vmware-PRIVATE.zip"
expect 1 "laboratory medium" bash tools/release/vps/publish-release.sh 1.0.0 stable "$T/notes.json" "$T/ultar-os-lab-installer.img.xz"
grep -q 'release-guard' "$T/out" && ok "refused by release-guard (no backup, no copy)" || bad "publish-release.sh did not stop at release-guard"

if [ "$FAILS" = 0 ]; then echo "RELEASE-GUARD-TEST: ALLES OK"; else echo "RELEASE-GUARD-TEST: FEHLER ($FAILS)"; exit 1; fi
