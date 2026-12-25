#!/usr/bin/env bash
# Staging run of the release signing chain with throw-away keys (PRE-PRODUCTION-REMEDIATION-PLAN 2.4, SECURITY-AUDIT
# B-12; docs/archiv/integration/release.md, "Staging run of the signing chain"). Runs in the CI (job sign-chain-staging).
#
# The real server scripts run in a scratch tree, against keys made for this run only:
#   * builder side: tools/release/mkverity.sh (verity area of a small ext4 system image), uupdate-sign manifest
#     (as build-release.sh), tools/release/pack-upload.sh update, an installation medium laid out as
#     tools/vm/make-vmware.sh INSTALLER_IMG=1 lays it out (tools/kern-test/gptimg.py, its VMware zip through
#     tools/vm/vmware-vm.py zip); the kernel is a small PE stand-in, not the Ultar kernel;
#   * key ceremony as release.md describes it: offline root, subkey per role, certificate per subkey
#     (uverity-mk kern-keygen / kern-cert), the update key by publish-update.sh keygen, the signing service's
#     keys by ultar-signd keygen;
#   * release server: the real ultar-signd (as an unprivileged user, socket in the scratch tree),
#     portal-publish.sh with the files install-portal-publish.sh installs → publish-update.sh → sign-verity.sh
#     kernel/image → .uup; publish-release.sh → sign-verity.sh installer (.img.xz and VMware .zip) → SSHSIG of
#     ultar-signd → releases.json. Stand-ins only for what is not part of the chain: `docker exec ultar_server …`
#     and `curl` at the end of publish-update.sh.
# Then everything published is checked independently: the bundle with uupdate-sign verify (the device's code), its
# payloads and the media with uverity-mk check / kern-check, the release files with ssh-keygen -Y verify.
#
# Which keys the checking tools trust: uverity-mk and uverity-sign trust only the keys BUILT INTO them
# (rootfs/etc/ultar/update-keys/km-code-craft.ed25519, system/core/ultar-secure/keys/boot-root.ed25519), and there is
# no switch to give them another key. For this run they are built a second time from a scratch copy of the source in
# which only those two public-key files hold the run's keys (the "staging tools", deleted at the end). Nothing in
# the release build changes; the release tools themselves are run on the results and must refuse them.
# The files carry no laboratory mark: release-guard.sh runs as on the server and must let them pass; one counter-
# check shows it still refuses a marked kernel.
#
# Counter-checks (each must be refused): verity signature with a foreign update key, a kernel certificate from a
# foreign root, the update key certifying itself (no root after the ceremony), a certificate whose versions end
# below the release, a marked laboratory kernel, the whole portal path with a foreign-root certificate (nothing
# published), a changed data block, a changed bundle, a changed release file.
#
#   bash tools/release/sign-chain-staging.sh        (repo root or anywhere; as root, or as a user with sudo without
#                                                   password; needs cargo, python3 ≥ 3.11, mkfs.ext4, mkfs.vfat,
#                                                   mtools, qemu-img, xz, unzip, ssh-keygen, setpriv when root)
# SIGND=<ultar-signd> takes a built signing service (the CI passes the one of `ci-release.sh signd`); without it
# `ci-release.sh signd` runs first.
#
# CHAIN=delivery runs the same chain as the GitHub delivery does it (docs/archiv/integration/delivery.md): the online keys
# (update, os, start subkeys, db) behind tools/release/kms-signer.sh and a stand-in `aws` (fake-aws.sh with throw-away
# keys of test-signer.sh), the offline root still a file; the certificates and the db certificate as
# kms-ceremony.sh files makes them; deliver.sh update / deliver.sh os in place of the portal and publish-release.sh;
# gh-deliver.py publish to a stand-in GitHub (fake-github.py); the independent checks then read what a device gets
# from there. The portal counter-check becomes: a delivery with a foreign-root certificate publishes nothing.
# ULTAR_TOOLS=<dir> takes the programs of `deliver.sh tools` (else they are built here).
set -euo pipefail
CHAIN=${CHAIN:-server}
case "$CHAIN" in server|delivery) ;; *) echo "CHAIN=server|delivery"; exit 2 ;; esac
cd "$(dirname "$0")/../.."
REPO=$PWD
export CARGO_INCREMENTAL=${CARGO_INCREMENTAL:-0}
TD=${CARGO_TARGET_DIR:-$REPO/target}
V=$REPO/tools/release/vps
T=$(mktemp -d); chmod 0755 "$T"
# started as root, the signing service runs as nobody (svc below), who cannot get into a TMPDIR below /root
if [ "$(id -u)" = 0 ] && ! setpriv --reuid=65534 --regid=65534 --clear-groups -- test -x "$T"; then
  rmdir "$T"; T=$(mktemp -d -p /tmp); chmod 0755 "$T"
fi
SIGND_PID=
# the Secure Boot db key of the run (SB_DB_KEY, SB_DB_CERT, SB_PASS_FILE; set below) goes along through sudo
asroot() {
  if [ "$(id -u)" = 0 ]; then "$@"
  else sudo -n env ${SB_DB_KEY:+SB_DB_KEY="$SB_DB_KEY"} ${SB_DB_CERT:+SB_DB_CERT="$SB_DB_CERT"} \
    ${SB_PASS_FILE:+SB_PASS_FILE="$SB_PASS_FILE"} ${ULTAR_SIGNER:+ULTAR_SIGNER="$ULTAR_SIGNER"} \
    ${ULTAR_TEST_SIGNER_DIR:+ULTAR_TEST_SIGNER_DIR="$ULTAR_TEST_SIGNER_DIR"} ${AWS_LOG:+AWS_LOG="$AWS_LOG"} \
    ${ULTAR_KEY_DIR:+ULTAR_KEY_DIR="$ULTAR_KEY_DIR"} \
    ${ULTAR_SB_SIGN:+ULTAR_SB_SIGN="$ULTAR_SB_SIGN"} PATH="$PATH" "$@"; fi
}
# the signing service runs as an unprivileged user, as on the server (it refuses root)
svc() { if [ "$(id -u)" = 0 ]; then setpriv --reuid=65534 --regid=65534 --clear-groups -- "$@"; else "$@"; fi; }
GH_PID=
cleanup() {
  if [ -n "$GH_PID" ]; then kill "$GH_PID" 2>/dev/null || true; fi
  if [ -n "$SIGND_PID" ]; then asroot kill "$SIGND_PID" 2>/dev/null || true; wait "$SIGND_PID" 2>/dev/null || true; fi
  asroot rm -rf "$T"
}
trap cleanup EXIT
fail() { echo "SIGN-CHAIN-STAGING: FEHLER ($*)"; exit 1; }
step() { echo "== $*"; }
ok() { echo "  ok   $*"; }
# refused <what> <expected text> <command…>: the command must fail, and for the reason named
refused() {
  local what=$1 why=$2; shift 2
  if "$@" >"$T/refused.log" 2>&1; then cat "$T/refused.log"; fail "accepted: $what"; fi
  grep -q -- "$why" "$T/refused.log" || { cat "$T/refused.log"; fail "$what failed for another reason (wanted: $why)"; }
  ok "refused: $what"
}
for t in cargo python3 mkfs.ext4 mkfs.vfat mmd mcopy qemu-img xz unzip ssh-keygen; do
  command -v "$t" >/dev/null || fail "$t missing"
done
if [ "$(id -u)" = 0 ]; then command -v setpriv >/dev/null || fail "setpriv missing"; else sudo -n true || fail "needs root or sudo without password"; fi
python3 -c 'import tomllib' 2>/dev/null || fail "python3 >= 3.11 needed"

VER=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r V_MAJ V_MIN V_PAT <<<"$VER"
RBI=$((V_MAJ * 1000000 + V_MIN * 1000 + V_PAT))
echo "SIGN-CHAIN-STAGING: version $VER, rollback_index $RBI, scratch tree $T, chain $CHAIN"

step "release tools (as build-release.sh builds them) and the signing service"
mkdir -p "$T/rel" "$T/bin"
if [ "$CHAIN" = delivery ]; then
  if [ -z "${ULTAR_TOOLS:-}" ]; then bash tools/release/deliver.sh tools "$T/dtools" >/dev/null; ULTAR_TOOLS=$T/dtools; fi
  cp "$ULTAR_TOOLS/uverity-mk" "$ULTAR_TOOLS/uverity-sign" "$ULTAR_TOOLS/uupdate-sign" "$T/rel/"
  SIGND=$ULTAR_TOOLS/ultar-signd
else
  cargo build -q --locked --release -p ultar-verity -p ultar-secure -p ultar-update --features ultar-verity/werkzeug \
    --bin uverity-mk --bin uverity-sign --bin uupdate-sign
  cp "$TD/release/uverity-mk" "$TD/release/uverity-sign" "$TD/release/uupdate-sign" "$T/rel/"
  if [ -z "${SIGND:-}" ]; then bash tools/release/ci-release.sh signd; SIGND=out/release-ci/ultar-signd; fi
fi
RMK=$T/rel/uverity-mk; RSIGN=$T/rel/uverity-sign; UUS=$T/rel/uupdate-sign
[ -x "$SIGND" ] || fail "no signing service $SIGND"
cp "$SIGND" "$T/bin/ultar-signd"; chmod 0755 "$T/bin/ultar-signd"
ok "uverity-mk, uverity-sign, uupdate-sign, ultar-signd"

step "keys of this run (key ceremony as in release.md)"
mkdir -m 0700 "$T/offline"
read -r _ ROOT_PUB _ ROOT_ID < <("$RMK" kern-keygen --out "$T/offline/root.secret")
FOREIGN_PUB=$("$RMK" kern-keygen --out "$T/offline/foreign-root.secret" | awk '{print $2}')
[[ $ROOT_PUB =~ ^[0-9a-f]{64}$ && $FOREIGN_PUB =~ ^[0-9a-f]{64}$ ]] || fail "kern-keygen"
mkdir -p "$T/srv"
UPDKEY=$T/srv/update
if [ "$CHAIN" = delivery ]; then
  # the online keys behind the delivery's signer – secret-signer.sh (keys as files, as the workflow writes the
  # environment's secrets) or, with DELIVERY_SIGNER=kms, kms-signer.sh with a stand-in aws on PATH –, the public files
  # as key-ceremony.sh / kms-ceremony.sh files makes them
  export ULTAR_TEST_SIGNER_DIR=$T/kms
  for n in update os boot-kernel boot-rescue; do sh tools/release/test-signer.sh keygen "$n" ed25519; done
  sh tools/release/test-signer.sh keygen sb-db rsa
  if [ "${DELIVERY_SIGNER:-secret}" = kms ]; then
    export ULTAR_SIGNER=$REPO/tools/release/kms-signer.sh AWS_LOG=$T/aws.log
    mkdir -p "$T/shim-aws"; ln -s "$REPO/tools/release/fake-aws.sh" "$T/shim-aws/aws"; export PATH=$T/shim-aws:$PATH
  else
    export ULTAR_SIGNER=$REPO/tools/release/secret-signer.sh ULTAR_KEY_DIR=$T/kms
  fi
  KEYS=$T/keys; TRUST=$T/anchors; mkdir -p "$KEYS" "$TRUST/update-keys" "$TRUST/trusted-keys"
  UPD_PUB=$("$ULTAR_SIGNER" public update | sed 's/^302a300506032b6570032100//')
  printf '%s\n' "$UPD_PUB" >"$TRUST/update-keys/km-code-craft.ed25519"
  for role in kernel rescue; do
    "$RMK" kern-cert --root "$T/offline/root.secret" --sub "ext:boot-$role" --roles "$role" --from "$RBI" \
      --until $((RBI + 3)) --out "$KEYS/boot-$role.cert" >/dev/null
  done
  if [ -n "${VERITY_UNTER:-}" ]; then
    # the system partitions under the offline root too (OFFEN-PLAN 7.34 b)
    sh tools/release/test-signer.sh keygen verity ed25519
    "$ULTAR_SIGNER" public verity | sed 's/^302a300506032b6570032100//' >"$KEYS/verity.ed25519"
    "$RMK" kern-cert --root "$T/offline/root.secret" --sub ext:verity --roles system --from "$RBI" \
      --until $((RBI + 3)) --out "$KEYS/verity.cert" >/dev/null
  fi
  "$ULTAR_TOOLS/ultar-sb-sign" cert --cn "Ultar OS db (staging)" --key ext:sb-db --usage signing --days 30 \
    --out "$KEYS/sb-db.crt" >/dev/null
  "$T/bin/ultar-signd" ssh-signers ext: >"$KEYS/ultar-allowed-signers"
  # what the build job hands over (nachweis.py)
  export ULTAR_BEILAGEN=$T/beilagen; mkdir -p "$ULTAR_BEILAGEN"
  printf '{"kind": "update", "channel": "beta", "commit": "%s"}\n' "${GITHUB_SHA:-$(git rev-parse HEAD)}" >"$ULTAR_BEILAGEN/ultar-build.json"
  printf '{"bomFormat": "CycloneDX"}\n' >"$ULTAR_BEILAGEN/ultar-sbom.cdx.json"
  export SB_DB_KEY=ext:sb-db SB_DB_CERT=$KEYS/sb-db.crt ULTAR_SB_SIGN=$ULTAR_TOOLS/ultar-sb-sign
  UPD_SECRET=ext:update
  ok "offline root ${ROOT_PUB:0:16}…, online keys update ${UPD_PUB:0:16}…, os, boot-kernel/boot-rescue (certificates $RBI..$((RBI + 3))), sb-db – behind ${ULTAR_SIGNER##*/}"
else
UPD_PUB=$(asroot env ULTAR_UPDATE_KEYDIR="$UPDKEY" bash "$V/publish-update.sh" keygen "$UUS" | tail -1)
[[ $UPD_PUB =~ ^[0-9a-f]{64}$ ]] || fail "publish-update.sh keygen: $UPD_PUB"
asroot install -d -m 0700 "$T/srv/boot"
for role in kernel rescue; do
  pub=$(asroot "$RMK" kern-keygen --out "$T/srv/boot/$role.secret" | awk '{print $2}')
  "$RMK" kern-cert --root "$T/offline/root.secret" --sub "$pub" --roles "$role" --from "$RBI" --until $((RBI + 3)) \
    --out "$T/offline/$role.cert" >/dev/null
  asroot install -m 0400 "$T/offline/$role.cert" "$T/srv/boot/$role.cert"
done
mkdir -p "$T/signd/keys" "$T/run"; chmod 0700 "$T/signd/keys"
[ "$(id -u)" != 0 ] || chown -R 65534:65534 "$T/signd" "$T/run"
for role in os system store; do svc "$T/bin/ultar-signd" keygen "$T/signd/keys" "$role" >/dev/null; done
# Secure Boot: PK, KEK and db of the run, encrypted with a passphrase like the owner's (tools/secureboot/sb.sh keys,
# B-11); the release server signs with db (authenticode.sh, called by sign-verity.sh) before the start-image trailers
mkdir -p "$T/offline/sb"; head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n' >"$T/offline/sb-pass"
SB_PASS_FILE="$T/offline/sb-pass" SB_CN=staging bash "$REPO/tools/secureboot/sb.sh" keys "$T/offline/sb" >/dev/null || fail "sb.sh keys"
export SB_DB_KEY="$T/offline/sb/db.key" SB_DB_CERT="$T/offline/sb/db.crt" SB_PASS_FILE="$T/offline/sb-pass"
chmod 0644 "$SB_DB_CERT"
# started directly (not through svc in a subshell): $! is then the service itself, which cleanup stops
if [ "$(id -u)" = 0 ]; then
  setpriv --reuid=65534 --regid=65534 --clear-groups -- "$T/bin/ultar-signd" serve "$T/run/sign.sock" "$T/signd/keys" \
    "$T/signd/audit.log" >"$T/signd.log" 2>&1 &
else
  "$T/bin/ultar-signd" serve "$T/run/sign.sock" "$T/signd/keys" "$T/signd/audit.log" >"$T/signd.log" 2>&1 &
fi
SIGND_PID=$!
for _ in $(seq 50); do [ -S "$T/run/sign.sock" ] && break; sleep 0.1; done
[ -S "$T/run/sign.sock" ] || fail "ultar-signd did not start"
ok "offline root ${ROOT_PUB:0:16}…, subkeys kernel/rescue with certificates $RBI..$((RBI + 3)), update key ${UPD_PUB:0:16}…, ultar-signd os/system/store"
UPD_SECRET=$UPDKEY/update.secret
fi

step "staging tools: the same source, only the two built-in public-key files hold this run's keys"
mkdir "$T/src"
git ls-files -z | tar --null -T - --ignore-failed-read -cf - | tar -xf - -C "$T/src"
printf '%s\n' "$UPD_PUB" >"$T/src/rootfs/etc/ultar/update-keys/km-code-craft.ed25519"
printf '%s\n' "$ROOT_PUB" >"$T/src/system/core/ultar-secure/keys/boot-root.ed25519"
(cd "$T/src" && CARGO_TARGET_DIR=$T/stage-target cargo build -q --locked --release -p ultar-verity -p ultar-secure \
  --features ultar-verity/werkzeug --bin uverity-mk --bin uverity-sign)
mkdir -p "$T/stage"; cp "$T/stage-target/release/uverity-mk" "$T/stage-target/release/uverity-sign" "$T/stage/"
rm -rf "$T/src" "$T/stage-target"
SMK=$T/stage/uverity-mk; SSIGN=$T/stage/uverity-sign
if cmp -s "$SMK" "$RMK"; then fail "the staging uverity-mk is the release one"; fi
if [ "$CHAIN" = delivery ]; then
  # deliver.sh's programs: the staging uverity-mk/uverity-sign, the rest as built
  DT=$T/deliver-tools; mkdir -p "$DT"
  cp "$SMK" "$SSIGN" "$DT/"; cp "$UUS" "$ULTAR_TOOLS/ultar-signd" "$ULTAR_TOOLS/ultar-sb-sign" "$ULTAR_TOOLS/catalog-check" "$ULTAR_TOOLS/ultar-modelpack" "$DT/"
fi
ok "uverity-mk, uverity-sign (trust only this run's root and update key)"

step "builder: system image with verity area, kernel, manifest, upload ZIP, installation medium"
mkdir -p "$T/tree/etc/ultar" "$T/tree/usr/bin" "$T/build/update-desktop" "$T/files"
UPD=$T/build/update-desktop
printf 'Ultar OS %s (staging of the signing chain)\n' "$VER" >"$T/tree/etc/ultar/release"
head -c 3000000 /dev/urandom >"$T/tree/usr/bin/payload"
mkfs.ext4 -q -F -b 4096 -L ultar-system -d "$T/tree" "$UPD/system.ext4" 16M
UVERITY_MK=$RMK bash tools/release/mkverity.sh "$UPD/system.ext4" "$RBI" >/dev/null
ROOT=$("$RMK" root --image "$UPD/system.ext4")
[[ $ROOT =~ ^[0-9a-f]{64}$ ]] || fail "verity root $ROOT"
cp "$UPD/system.ext4" "$T/system-unsigned.ext4"
# a PE32+ image for x86_64 (headers, one section) in place of the Ultar kernel: what is signed is its PE length
python3 - "$T/kernel.efi" <<'PY'
import os, struct, sys
hdr = bytearray(0x200)
hdr[0:2] = b"MZ"; struct.pack_into("<I", hdr, 0x3C, 0x40)
hdr[0x40:0x44] = b"PE\0\0"
coff = 0x44
struct.pack_into("<HHIIIHH", hdr, coff, 0x8664, 1, 0, 0, 0, 240, 0x22)
opt = coff + 20
struct.pack_into("<H", hdr, opt, 0x20B)
struct.pack_into("<I", hdr, opt + 60, 0x200)      # SizeOfHeaders
struct.pack_into("<I", hdr, opt + 108, 16)        # NumberOfRvaAndSizes (security directory empty)
sec = opt + 240
hdr[sec:sec + 8] = b".text\0\0\0"
struct.pack_into("<IIII", hdr, sec + 8, 0x10000, 0x1000, 0x10000, 0x200)
open(sys.argv[1], "wb").write(bytes(hdr) + os.urandom(0x10000))
PY
cp "$T/kernel.efi" "$UPD/kernel.efi"
NOW=$(date +%s)
"$UUS" manifest --out "$UPD/manifest.txt" --version "$VER" --rollback-index "$RBI" --channel stable --edition desktop \
  --arch x86_64 --devices '*' --min-version 0.8.1 --notes-key update.notes.generic \
  --created $((NOW - 600)) --expires $((NOW + 365 * 86400)) \
  --payload "kernel=$UPD/kernel.efi" --payload "system=$UPD/system.ext4:$ROOT" --lang en >/dev/null
(cd "$UPD" && xz -T0 -1 -k system.ext4 && sha256sum kernel.efi system.ext4 system.ext4.xz manifest.txt >SHA256SUMS)
PACK=$(bash tools/release/pack-upload.sh update "$UPD" | sed -n 's/^PACK-UPLOAD: OK \([^ ]*\) .*/\1/p')
[ -f "$PACK" ] || fail "pack-upload.sh update"
mv "$PACK" "$T/upload.zip"
# the medium as make-vmware.sh INSTALLER_IMG=1 lays it out: kernel and RESCUE.EFI with 256 bytes of room for the
# start-image signature, the system partition with its unsigned verity area
M=$T/medium; mkdir -p "$M"
cp "$T/kernel.efi" "$M/kernel-slot.efi"; cp "$T/kernel.efi" "$M/rescue.efi"
head -c 256 /dev/zero >>"$M/kernel-slot.efi"; head -c 256 /dev/zero >>"$M/rescue.efi"
truncate -s 16M "$M/install.fat"; mkfs.vfat --invariant -n ULTAR-INST "$M/install.fat" >/dev/null
mmd -i "$M/install.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$M/install.fat" "$T/kernel.efi" ::/EFI/BOOT/BOOTX64.EFI
truncate -s 64M "$M/esp.fat"; mkfs.vfat --invariant -F 32 -n ULTAR-EFI "$M/esp.fat" >/dev/null
mmd -i "$M/esp.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR ::/ultar
mcopy -i "$M/esp.fat" "$T/kernel.efi" ::/EFI/BOOT/BOOTX64.EFI; mcopy -i "$M/esp.fat" "$M/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI
cp "$T/system-unsigned.ext4" "$M/system.ext4"
mkfs.ext4 -q -F -b 4096 -L ultar-data "$M/data.ext4" 8M
python3 tools/kern-test/gptimg.py "$M/medium.img" "ULTAR-INSTALL:esp:$M/install.fat" "ULTAR-EFI:linux:$M/esp.fat" \
  "ultar-kernel:raw:$M/kernel-slot.efi" "ultar-compat:linux:$M/system.ext4" "ultar-data:linux:$M/data.ext4" >/dev/null
# the payload start partition parked: the firmware boot menu offers only the installer (tools/release/esp-park.py)
python3 tools/release/esp-park.py "$M/medium.img" hide >/dev/null
IMGN=ultar-os-$VER-installer-x86_64.img
xz -T0 -1 -c "$M/medium.img" >"$T/files/$IMGN.xz"
IVM=$T/vm/UltarOS-v2-installer; mkdir -p "$IVM"
qemu-img convert -f raw -O vmdk -o subformat=monolithicSparse,adapter_type=lsilogic "$M/medium.img" "$IVM/UltarOS-v2-medium.vmdk"
printf 'displayName = "Ultar OS v2 staging"\nsata0:0.fileName = "UltarOS-v2-medium.vmdk"\n' >"$IVM/UltarOS-v2-installer.vmx"
python3 tools/vm/vmware-vm.py zip "$IVM" "$T/files/${IMGN%.img}-vmware.zip"
rm -rf "$M" "$T/vm" "$T/tree"
ok "system.ext4 (root ${ROOT:0:16}…), kernel.efi, $(basename "$T/files/$IMGN.xz"), $(basename "$T/files/${IMGN%.img}-vmware.zip"), upload ZIP"
if [ "$CHAIN" = server ]; then
  # the same db key on a smartcard (SoftHSM); PFLICHT=1 in the CI: there it must not be left out
  bash tools/release/test-token.sh "$RMK" "$T/kernel.efi" "$SB_DB_KEY" "$SB_DB_CERT" "$SB_PASS_FILE" || fail "db key on a PKCS#11 token"
fi

if [ "$CHAIN" = delivery ]; then
DL=$T/web/downloads; mkdir -p "$DL" "$T/served" "$T/gh"
python3 -I tools/release/fake-github.py "$T/gh" "$T/gh.port" >"$T/gh.log" 2>&1 </dev/null &
GH_PID=$!
for _ in $(seq 50); do [ -s "$T/gh.port" ] && break; sleep 0.1; done
[ -s "$T/gh.port" ] || fail "fake-github.py did not start"
export GITHUB_API_URL=http://127.0.0.1:$(cat "$T/gh.port") ULTAR_RELEASE_REPO=owner/ultar-lieferung ULTAR_RELEASE_TOKEN=test-token
DENV=(env ULTAR_TOOLS="$DT" ULTAR_KEYS="$KEYS" ULTAR_TRUST="$TRUST")
# fetch <tag> <dir>: every own file of a release, as a device gets it (asset API, then the storage URL without token)
fetch() {
  python3 - "$1" "$2" <<'PY'
import json, os, sys, urllib.error, urllib.request
api, repo, tok = os.environ["GITHUB_API_URL"], os.environ["ULTAR_RELEASE_REPO"], os.environ["ULTAR_RELEASE_TOKEN"]
H = {"Authorization": "Bearer " + tok}
class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a): return None
op = urllib.request.build_opener(NoRedirect)
rel = json.loads(urllib.request.urlopen(urllib.request.Request(f"{api}/repos/{repo}/releases/tags/{sys.argv[1]}", headers=H)).read())
for a in rel["assets"]:
    try:
        op.open(urllib.request.Request(f"{api}/repos/{repo}/releases/assets/{a['id']}", headers={**H, "Accept": "application/octet-stream"}))
        sys.exit("no redirect")
    except urllib.error.HTTPError as e:
        data = urllib.request.urlopen(e.headers["Location"]).read()
    open(os.path.join(sys.argv[2], a["name"]), "wb").write(data)
PY
}

if [ -n "${VERITY_UNTER:-}" ]; then
  step "delivery: half of the verity subkey, or another key than the signer's, stops it"
  mv "$KEYS/verity.cert" "$T/verity.cert"
  refused "verity.ed25519 without verity.cert" "belong together" "${DENV[@]}" bash tools/release/deliver.sh update "$T/upload.zip" "$T/out-halb"
  mv "$T/verity.cert" "$KEYS/verity.cert"; cp "$KEYS/verity.ed25519" "$T/verity.pub"; printf '%064d\n' 0 >"$KEYS/verity.ed25519"
  refused "another key behind the signer" "is not" "${DENV[@]}" bash tools/release/deliver.sh update "$T/upload.zip" "$T/out-fremd"
  cp "$T/verity.pub" "$KEYS/verity.ed25519"
fi
step "delivery: system update (deliver.sh update → gh-deliver.py publish → what a device fetches)"
"${DENV[@]}" bash tools/release/deliver.sh update "$T/upload.zip" "$T/out-update" | tee "$T/deliver-update.log" | sed 's/^/     /'
grep -q '^PUBLISH-UPDATE: ALLES OK' "$T/deliver-update.log" || fail "deliver.sh update"
python3 -I tools/release/gh-deliver.py publish "$T/out-update" | sed 's/^/     /'
UTAG=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["tag"])' "$T/out-update/ultar-delivery.json")
mkdir -p "$T/got-update"; fetch "$UTAG" "$T/got-update"
cp "$T/got-update"/*.uup "$T/served/"
UUP=$(ls "$T/served"/*.uup)
python3 - "$T/got-update/ultar-delivery.json" "$UUP" <<'PY' || fail "ultar-delivery.json of the update"
import hashlib, json, os, sys
d = json.load(open(sys.argv[1])); u = d["update"]; data = open(sys.argv[2], "rb").read()
assert d["kind"] == "update" and u["channel"] == "stable" and u["edition"] == "desktop" and u["arch"] == "x86_64"
assert u["file"] == os.path.basename(sys.argv[2]) and u["size"] == len(data) and u["sha256"] == hashlib.sha256(data).hexdigest()
PY

step "delivery: installation media (deliver.sh os → gh-deliver.py publish → what the website serves)"
printf '{"ar":"تجربة","en":"staging","de":"Staging"}\n' >"$T/notes.json"
"${DENV[@]}" bash tools/release/deliver.sh os "$VER" beta "$T/notes.json" "$T/out-os" "$T/files/$IMGN.xz" \
  "$T/files/${IMGN%.img}-vmware.zip" | tee "$T/release.log" | sed 's/^/     /'
grep -q "^PUBLISH-RELEASE: OK $VER (2) files" "$T/release.log" || fail "deliver.sh os"
python3 -I tools/release/gh-deliver.py publish "$T/out-os" | sed 's/^/     /'
mkdir -p "$T/got-os" "$DL/$VER"; fetch "os-v$VER" "$T/got-os"
# the downloads tree as the portal serves it: /downloads/releases.json from the index, /downloads/<ver>/<file>
python3 - "$T/got-os" "$DL" <<'PY' || fail "the os release's index"
import json, os, shutil, sys
src, dl = sys.argv[1:3]; d = json.load(open(os.path.join(src, "ultar-delivery.json"))); o = d["os"]
files = [{"name": f["name"], "url": "/downloads/%s/%s" % (o["version"], f["name"]), "size": f["size"],
          "sha256": f["sha256"], "sig": "/downloads/%s/%s" % (o["version"], f["sig"])} for f in o["files"]]
rel = {"version": o["version"], "date": o["date"], "channel": o["channel"], "notes": o["notes"], "files": files}
json.dump({"releases": [rel]}, open(os.path.join(dl, "releases.json"), "w"))
for f in o["files"]:
    for n in (f["name"], f["sig"]):
        shutil.copyfile(os.path.join(src, d["files"][n]["asset"]), os.path.join(dl, o["version"], n))
shutil.copyfile(os.path.join(src, d["files"]["ultar-allowed-signers"]["asset"]), os.path.join(dl, "ultar-allowed-signers"))
PY
cmp -s "$DL/ultar-allowed-signers" "$KEYS/ultar-allowed-signers" || fail "the delivered allowed-signers file"
else
# the release server's tree: the portal agent's files exactly as install-portal-publish.sh installs them
P=$T/portal; mkdir -p "$P"/{queue,builds,results,work,lib} "$T/volume" "$T/served" "$T/shim" "$T/srv/lib"
LIBFILES=$(sed -n '/^install -m 0755 -o root -g root "\$D\/portal-publish.sh"/,/"\$LIB\/"$/p' "$V/install-portal-publish.sh" \
  | grep -o '"\$D/[^"]*"' | sed 's|"\$D/||; s|"$||')
[ -n "$LIBFILES" ] || fail "the file list of install-portal-publish.sh"
for f in $LIBFILES; do cp "$V/$f" "$P/lib/"; done
cp "$UUS" "$SSIGN" "$SMK" "$T/srv/lib/"
# stand-ins for ultraos-server (docker exec … admin publish-release) and the check of /v1/update/latest
cat >"$T/shim/docker" <<SH
#!/bin/sh
[ "\$1 \$2 \$3 \$4 \$5" = "exec ultar_server ultraos-server admin publish-release" ] || { echo "docker stand-in: \$*" >&2; exit 1; }
for f in "\$6" "\$7"; do
  case "\$f" in /var/lib/ultraos/incoming/*) cp "$T/volume/incoming/\${f#/var/lib/ultraos/incoming/}" "$T/served/" || exit 1 ;; *) exit 1 ;; esac
done
SH
printf '#!/bin/sh\necho "{\\"staging\\":true}"\n' >"$T/shim/curl"
chmod 0755 "$T/shim/docker" "$T/shim/curl"
# portal <id> <boot dir>: one approved update request through portal-publish.sh; prints nothing, leaves the result
portal() {
  local id=$1 boot=$2
  mkdir -p "$P/builds/$id"; cp "$T/upload.zip" "$P/builds/$id/upload.zip"
  printf '{"id":"%s","kind":"update","sha256":"%s","approved_by":"staging"}' "$id" \
    "$(sha256sum <"$T/upload.zip" | cut -d' ' -f1)" >"$P/queue/$id.json"
  asroot env -u BOOT_KEY -u BOOT_CERT PATH="$T/shim:$PATH" \
    ULTAR_PORTAL_QUEUE="$P/queue" ULTAR_PORTAL_BUILDS="$P/builds" ULTAR_PORTAL_RESULTS="$P/results" \
    ULTAR_PORTAL_WORK="$P/work" ULTAR_PORTAL_LIB="$P/lib" ULTAR_PORTAL_GROUP=root ULTAR_PORTAL_LOCK="$P/lock" \
    ULTAR_UPDATE_PUBLIC="$UPDKEY/km-code-craft.ed25519" UUPDATE_SIGN="$T/srv/lib/uupdate-sign" \
    UVERITY_SIGN="$T/srv/lib/uverity-sign" UVERITY_MK="$T/srv/lib/uverity-mk" \
    ULTAR_UPDATE_KEYDIR="$UPDKEY" ULTAR_UPDATE_VOLUME="$T/volume" BOOT_DIR="$boot" \
    bash "$P/lib/portal-publish.sh"
  asroot python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["log"]); sys.exit(0 if r["ok"] else 1)' \
    "$P/results/$id/result.json" >"$T/portal-$id.log"
}

step "release server: system update through the portal (portal-publish.sh → publish-update.sh → sign-verity.sh)"
ID=00000000-0000-7000-8000-0000000002a4
portal "$ID" "$T/srv/boot" || { cat "$T/portal-$ID.log"; fail "the portal did not publish the update"; }
sed 's/^/     /' "$T/portal-$ID.log"
grep -q '^PUBLISH-UPDATE: ALLES OK' "$T/portal-$ID.log" || fail "publish-update.sh"
UUP=$(ls "$T/served"/*.uup)
[ "$(ls "$T/served" | wc -l)" = 2 ] || fail "ultraos-server got $(ls "$T/served")"

step "release server: installation media through publish-release.sh (sign-verity.sh installer, ultar-signd)"
DL=$T/web/downloads; mkdir -p "$DL"; echo '{"releases":[]}' >"$DL/releases.json"
asroot "$T/bin/ultar-signd" ssh-signers "$T/run/sign.sock" >"$DL/ultar-allowed-signers"
printf '{"ar":"تجربة","en":"staging","de":"Staging"}\n' >"$T/notes.json"
asroot env -u BOOT_KEY -u BOOT_CERT ULTAR_SIGN_SOCK="$T/run/sign.sock" ULTAR_SIGND="$T/bin/ultar-signd" \
  ULTAR_DOWNLOADS="$DL" ULTAR_BACKUP_DIR="$T/backup" UVERITY_SIGN="$SSIGN" UVERITY_MK="$SMK" \
  VERITY_SECRET="$UPD_SECRET" BOOT_DIR="$T/srv/boot" \
  bash "$V/publish-release.sh" "$VER" beta "$T/notes.json" "$T/files/$IMGN.xz" "$T/files/${IMGN%.img}-vmware.zip" \
  | tee "$T/release.log" | sed 's/^/     /'
grep -q "^PUBLISH-RELEASE: OK $VER (2) files" "$T/release.log" || fail "publish-release.sh"
fi

# auth_ok <file> <what>: the PE image without the start-image trailer (the bytes the firmware sees) carries an
# Authenticode signature of this run's db certificate, and nothing but the trailer follows it
auth_ok() {
  local info len; info=$("$SMK" kern-len --image "$1") || fail "$2: no PE image"
  case "$info" in *authenticode=yes*) ;; *) fail "$2: no Authenticode signature ($info)" ;; esac
  len=${info%% *}; head -c "$len" "$1" >"$T/check/pe.efi"
  sbverify --cert "$SB_DB_CERT" "$T/check/pe.efi" >/dev/null 2>&1 || fail "$2: Authenticode does not verify with db"
  return 0
}
step "independent check: the update bundle (device code) and its payloads"
mkdir -p "$T/trust" "$T/check"
if [ "$CHAIN" = delivery ]; then cp "$TRUST/update-keys/km-code-craft.ed25519" "$T/trust/"
else asroot cat "$UPDKEY/km-code-craft.ed25519" >"$T/trust/km-code-craft.ed25519"; fi
# ultraos-server (here: root) keeps the bundle readable for root only; the device side reads its own copy
asroot cat "$UUP" >"$T/check/bundle.uup"; UUP=$T/check/bundle.uup
"$UUS" verify --bundle "$UUP" --keys "$T/trust" --lang en | sed 's/^/     /'
if [ "$CHAIN" = delivery ]; then
  # the signed manifest inside the bundle: "UUP1", u32 rotation section, rotations, "UUM1", u16 length, manifest
  python3 - "$UUP" "$T/check/manifest.txt" <<'PY'
import struct, sys
b = open(sys.argv[1], "rb").read(); assert b[:4] == b"UUP1"
at = 8 + struct.unpack_from("<I", b, 4)[0]; assert b[at:at + 4] == b"UUM1"
n = struct.unpack_from("<H", b, at + 4)[0]; open(sys.argv[2], "wb").write(b[at + 6:at + 6 + n])
PY
else asroot cat "$P/results/$ID/signatures/manifest.txt" >"$T/check/manifest.txt"; fi
# the payloads stand at the end of the bundle, in the order of the signed manifest
python3 - "$UUP" "$T/check/manifest.txt" "$T/check" <<'PY'
import hashlib, os, sys
uup, manifest, out = sys.argv[1:4]
rows = [l.split("=", 1)[1].split() for l in open(manifest) if l.startswith("payload=")]
data = open(uup, "rb").read()
at = len(data) - sum(int(r[1]) for r in rows)
for role, size, digest, _ in rows:
    part = data[at:at + int(size)]; at += int(size)
    assert hashlib.sha256(part).hexdigest() == digest, role
    open(os.path.join(out, role), "wb").write(part)
PY
grep -q "^payload=system [0-9]* [0-9a-f]* $ROOT\$" "$T/check/manifest.txt" || fail "the manifest's verity root"
"$SMK" check --image "$T/check/system" --record-root "$ROOT" --floor "$RBI" | tee "$T/check/system.log" | sed 's/^/     /'
grep -q "^VERITY-CHECK: OK (verified, version $RBI," "$T/check/system.log" || fail "system payload"
if [ -n "${VERITY_UNTER:-}" ]; then WANT=UVR2; else WANT=UVR1; fi
grep -aq "$WANT" "$T/check/system" || fail "system payload: signature is not of the form $WANT"
"$SMK" kern-check --image "$T/check/kernel" --role kernel | tee "$T/check/kernel.log" | sed 's/^/     /'
grep -q "^kernel ok: .* version $RBI, .*versions $RBI..=$((RBI + 3)) root $ROOT_ID\$" "$T/check/kernel.log" || fail "kernel payload"
auth_ok "$T/check/kernel" "kernel payload"
ok "bundle, system payload (verity signature + every block), kernel payload (subkey certified by the offline root, Authenticode of db)"

step "independent check: the published installation media and their release signatures"
cp "$DL/releases.json" "$T/check/releases.json"
for f in "$IMGN.xz" "${IMGN%.img}-vmware.zip"; do
  ssh-keygen -Y verify -f "$DL/ultar-allowed-signers" -I release@ultar.code-craft.tech -n ultar-release \
    -s "$DL/$VER/$f.sig" <"$DL/$VER/$f" >/dev/null || fail "SSHSIG of $f"
  python3 - "$T/check/releases.json" "$VER" "$f" "$(sha256sum <"$DL/$VER/$f" | cut -d' ' -f1)" <<'PY' || fail "releases.json: $f"
import json, sys
path, ver, name, digest = sys.argv[1:5]
rel = json.load(open(path))["releases"][0]
assert rel["version"] == ver and rel["channel"] == "beta"
assert [f["sha256"] for f in rel["files"] if f["name"] == name] == [digest]
PY
done
# medium_ok <raw medium>: system partition, kernel partition and RESCUE.EFI as the release loader/kernel check them
medium_ok() {
  local img=$1
  "$SMK" check --image "$img" --part ultar-compat --record-root "$ROOT" --floor "$RBI" | grep -q "^VERITY-CHECK: OK (verified, version $RBI," \
    || fail "$2: system partition"
  "$SMK" kern-check --image "$img" --part ultar-kernel --role kernel | grep -q "^kernel ok: .* version $RBI," || fail "$2: kernel partition"
  local off; off=$("$SMK" part --image "$img" --part ULTAR-EFI | cut -d' ' -f1)
  python3 tools/release/esp-park.py "$img" state | grep -q parked || fail "$2: ULTAR-EFI not parked"
  rm -f "$T/check/rescue.efi"; cp "$img" "$T/check/open.img"; python3 tools/release/esp-park.py "$T/check/open.img" show >/dev/null
  mcopy -i "$T/check/open.img@@$off" ::/EFI/ULTAR/RESCUE.EFI "$T/check/rescue.efi"; rm -f "$T/check/open.img"
  "$SMK" kern-check --image "$T/check/rescue.efi" --role rescue | grep -q "^rescue ok: .* version $RBI," || fail "$2: RESCUE.EFI"
  auth_ok "$T/check/rescue.efi" "$2: RESCUE.EFI"
  local part; part=$("$SMK" part --image "$img" --part ultar-kernel) || fail "$2: no ultar-kernel"
  dd if="$img" of="$T/check/kpart.efi" bs=512 iflag=skip_bytes,count_bytes skip="${part%% *}" count="$(echo "$part" | cut -d' ' -f2)" status=none
  auth_ok "$T/check/kpart.efi" "$2: kernel partition"
  ok "$2: system partition, kernel partition, RESCUE.EFI (start-image signature and Authenticode)"
}
xz -dc "$DL/$VER/$IMGN.xz" >"$T/check/medium.img"
medium_ok "$T/check/medium.img" "$IMGN.xz"
unzip -p "$DL/$VER/${IMGN%.img}-vmware.zip" '*-medium.vmdk' >"$T/check/medium.vmdk"
qemu-img convert -f vmdk -O raw "$T/check/medium.vmdk" "$T/check/vm-medium.img"; rm -f "$T/check/medium.vmdk"
medium_ok "$T/check/vm-medium.img" "${IMGN%.img}-vmware.zip"

step "the release tools refuse what the throw-away keys signed"
refused "release uverity-mk check of the staging system image" "start refused" \
  "$RMK" check --image "$T/check/system" --record-root "$ROOT" --floor "$RBI"
refused "release kern-check of the staging kernel" "kern-check:" "$RMK" kern-check --image "$T/check/kernel" --role kernel
refused "release kern-check of the medium's RESCUE.EFI" "kern-check:" "$RMK" kern-check --image "$T/check/rescue.efi" --role rescue
"$SMK" conf --image "$T/check/system" --out "$T/check/verity.conf"
asroot "$SSIGN" sign --conf "$T/check/verity.conf" --key "$UPD_SECRET" --out "$T/check/verity.sig" >/dev/null
"$SSIGN" verify --conf "$T/check/verity.conf" --sig "$T/check/verity.sig" >/dev/null || fail "staging uverity-sign verify"
refused "release uverity-sign verify of the staging verity.conf" "uverity-sign:" \
  "$RSIGN" verify --conf "$T/check/verity.conf" --sig "$T/check/verity.sig"

step "counter-checks: a wrong key or a changed file is refused"
cp "$T/system-unsigned.ext4" "$T/check/foreign.ext4"
asroot "$UUS" keygen --secret "$T/check/foreign-update.secret" --public "$T/check/foreign-update.pub" --lang en >/dev/null
refused "verity signature with a foreign update key" "does not verify with the built-in release key" \
  asroot env VERITY_SECRET="$T/check/foreign-update.secret" bash "$V/sign-verity.sh" image "$SSIGN" "$SMK" "$T/check/foreign.ext4"
cp "$T/kernel.efi" "$T/check/k.efi"
asroot "$RMK" kern-keygen --out "$T/check/sub.secret" >"$T/check/sub.pub"
"$RMK" kern-cert --root "$T/offline/foreign-root.secret" --sub "$(awk '{print $2}' "$T/check/sub.pub")" --roles kernel \
  --from "$RBI" --until "$RBI" --out "$T/check/foreign.cert" >/dev/null
refused "kernel certificate from a foreign root" "does not pass the release loader's check" \
  asroot env BOOT_KEY="$T/check/sub.secret" BOOT_CERT="$T/check/foreign.cert" VERITY_SECRET="$UPD_SECRET" \
  bash "$V/sign-verity.sh" kernel "$SMK" "$T/check/k.efi" kernel "$RBI"
cp "$T/kernel.efi" "$T/check/k.efi"; mkdir -p "$T/check/no-boot"
refused "the update key certifying itself (no root after the ceremony)" "does not pass the release loader's check" \
  asroot env -u BOOT_KEY -u BOOT_CERT BOOT_DIR="$T/check/no-boot" VERITY_SECRET="$UPD_SECRET" \
  bash "$V/sign-verity.sh" kernel "$SMK" "$T/check/k.efi" kernel "$RBI"
"$RMK" kern-cert --root "$T/offline/root.secret" --sub "$(awk '{print $2}' "$T/check/sub.pub")" --roles kernel \
  --from 1 --until $((RBI - 1)) --out "$T/check/old.cert" >/dev/null
cp "$T/kernel.efi" "$T/check/k.efi"
refused "a certificate whose versions end below the release" "start-image signature of" \
  asroot env BOOT_KEY="$T/check/sub.secret" BOOT_CERT="$T/check/old.cert" VERITY_SECRET="$UPD_SECRET" \
  bash "$V/sign-verity.sh" kernel "$SMK" "$T/check/k.efi" kernel "$RBI"
{ cat "$T/kernel.efi"; printf 'ULTAR-KENNUNG:VERITY=LABOR'; } >"$T/check/lab.efi"
refused "a laboratory kernel (release-guard.sh)" "release-guard refused" \
  asroot env VERITY_SECRET="$UPD_SECRET" BOOT_DIR="$T/srv/boot" bash "$V/sign-verity.sh" kernel "$SMK" "$T/check/lab.efi" kernel "$RBI"
if [ "$CHAIN" = delivery ]; then
# the whole delivery with a certificate from a foreign root: deliver.sh fails, nothing reaches GitHub
mkdir -p "$T/foreign-keys"; cp "$KEYS"/* "$T/foreign-keys/"
"$RMK" kern-cert --root "$T/offline/foreign-root.secret" --sub ext:boot-kernel --roles kernel --from "$RBI" --until "$RBI" \
  --out "$T/foreign-keys/boot-kernel.cert" >/dev/null
refused "the delivery with a foreign-root certificate" "does not pass the release loader's check" \
  env ULTAR_TOOLS="$DT" ULTAR_KEYS="$T/foreign-keys" ULTAR_TRUST="$TRUST" bash tools/release/deliver.sh update "$T/upload.zip" "$T/out-foreign"
[ ! -e "$T/out-foreign/ultar-delivery.json" ] || fail "an index after the refused delivery"
[ "$(python3 -c 'import json,os,sys,urllib.request; print(len(json.loads(urllib.request.urlopen(urllib.request.Request(os.environ["GITHUB_API_URL"]+"/repos/"+os.environ["ULTAR_RELEASE_REPO"]+"/releases", headers={"Authorization":"Bearer test-token"})).read())))')" = 2 ] \
  || fail "something reached GitHub after the refused delivery"
else
# the whole portal path with a certificate from a foreign root: the request fails, nothing reaches ultraos-server
asroot install -d -m 0700 "$T/srv/foreign-boot"
for role in kernel rescue; do asroot install -m 0400 "$T/srv/boot/$role.secret" "$T/srv/foreign-boot/$role.secret"; done
asroot "$RMK" kern-cert --root "$T/offline/foreign-root.secret" --sub "$T/srv/boot/kernel.secret" --roles kernel \
  --from "$RBI" --until "$RBI" --out "$T/srv/foreign-boot/kernel.cert" >/dev/null
ID2=00000000-0000-7000-8000-0000000002a5
if portal "$ID2" "$T/srv/foreign-boot"; then cat "$T/portal-$ID2.log"; fail "the portal published with a foreign root"; fi
grep -q "does not pass the release loader's check" "$T/portal-$ID2.log" || { cat "$T/portal-$ID2.log"; fail "portal: another reason"; }
[ "$(ls "$T/served" | wc -l)" = 2 ] || fail "something reached ultraos-server after the refused request"
ok "refused: the portal path with a foreign-root certificate (nothing published)"
fi
cp "$T/check/system" "$T/check/system-changed"
python3 -c 'import sys; f=open(sys.argv[1],"r+b"); f.seek(8192*2+17); b=f.read(1); f.seek(-1,1); f.write(bytes([b[0]^1]))' "$T/check/system-changed"
refused "a changed data block of the signed system image" "block " \
  "$SMK" check --image "$T/check/system-changed" --record-root "$ROOT" --floor "$RBI"
cp "$UUP" "$T/check/changed.uup"
python3 -c 'import os,sys; f=open(sys.argv[1],"r+b"); f.seek(-100,2); b=f.read(1); f.seek(-1,1); f.write(bytes([b[0]^1]))' "$T/check/changed.uup"
refused "a changed update bundle" "" "$UUS" verify --bundle "$T/check/changed.uup" --keys "$T/trust" --lang en
cp "$DL/$VER/$IMGN.xz" "$T/check/changed.img.xz"; printf 'x' >>"$T/check/changed.img.xz"
refused "a changed release file (SSHSIG)" "" ssh-keygen -Y verify -f "$DL/ultar-allowed-signers" \
  -I release@ultar.code-craft.tech -n ultar-release -s "$DL/$VER/$IMGN.xz.sig" <"$T/check/changed.img.xz"

if [ "$CHAIN" = delivery ]; then
  if [ -n "${AWS_LOG:-}" ]; then
    # which keys the key service was asked for: the online keys, each for what it signs, never a root
    for k in update os boot-kernel boot-rescue sb-db; do grep -q "^kms sign --key-id alias/ultar-$k " "$AWS_LOG" || fail "KMS: $k never signed"; done
    if grep -vE '^kms (get-public-key|sign) --key-id alias/ultar-(store|system|os|update|boot-kernel|boot-rescue|sb-db) ' "$AWS_LOG"; then
      fail "another KMS call"
    fi
  fi
else
grep -q 'op=release' "$T/signd/audit.log" 2>/dev/null || asroot grep -q 'op=release' "$T/signd/audit.log" || fail "ultar-signd audit log"
fi
[ "$CHAIN" = server ] || echo "SIGN-CHAIN-STAGING: ALLES OK ($VER, CHAIN=delivery: update and installation media through deliver.sh, ${ULTAR_SIGNER##*/} and the stand-in GitHub, every result checked as a device fetches it; release tools refuse the throw-away keys; counter-checks refused)"
[ "$CHAIN" = delivery ] || echo "SIGN-CHAIN-STAGING: ALLES OK ($VER: update through the portal, installation medium and VMware zip through publish-release.sh, every result checked; release tools refuse the throw-away keys; counter-checks refused)"
