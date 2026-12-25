#!/usr/bin/env bash
# The device identity on the Ultar kernel with a TPM 2.0 (swtpm), start by start on one data disk (OFFEN-PLAN 7.17;
# docs/archiv/DEVICE-IDENTITY.md §12): an installation without a TPM keeps its code when it gets one, the plain secret goes from the disk
# at the second start; the same disk in a machine with another TPM gets an identity of its own and the first machine keeps
# hers; without the TPM the sealed identity is neither shown nor replaced; the kernel's key stays the same over all starts of
# one TPM and never reaches the log. Then the manufacturer's certificate: requested by the machine, given by a production
# line with throw-away keys, kept, shown at the next start, worth nothing on the other machine.
# Verdict line: "IDENT-TPM: ALLES OK (<n> checks)".
# IDENT=<static ultar-ident>, FERTIGUNG=<ultar-fertigung for this computer>: already built. IMG: the test image.
# Needs: swtpm, mke2fs, debugfs, mtools, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v swtpm >/dev/null || { echo "skip  IDENT-TPM (swtpm missing)"; exit 0; }
T=${CARGO_TARGET_DIR:-target}
if [ -z "${IDENT:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-ident --bin ultar-ident --target x86_64-unknown-linux-gnu
  IDENT=$T/x86_64-unknown-linux-gnu/release/ultar-ident
fi
if [ -z "${FERTIGUNG:-}" ]; then
  cargo build -q --release --locked -p ultar-fertigung
  FERTIGUNG=$T/release/ultar-fertigung
fi
W=$(mktemp -d); SW=
trap '[ -z "$SW" ] || kill "$SW" 2>/dev/null; rm -rf "$W"' EXIT
fail=0 n=0
check() { n=$((n + 1)); if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: '$2', not '$3'"; fail=1; fi; }
hat() { n=$((n + 1)); if grep -aqF -- "$2" "$L"; then echo "ok    $1"; else echo "FAIL  $1: no \"$2\""; fail=1; tail -5 "$L"; fi; }

cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/winetest ::/bin/zellbind ::/bin/zellnetz 2>/dev/null || true   # room
mcopy -o -i "$W/esp.img" "$IDENT" ::/bin/ultar-ident
mmd -i "$W/esp.img" ::/km ::/km/roots
mkdir -p "$W/roots" "$W/a" "$W/b"
"$FERTIGUNG" keygen --out "$W/root.secret" | sed -n 's/^public //p' >"$W/roots/test.ed25519"
mcopy -i "$W/esp.img" "$W/roots/test.ed25519" ::/km/roots/
mke2fs -q -t ext4 "$W/data" 32M
python3 tools/kern-test/gptimg.py "$W/disk" "ultar-data:linux:$W/data"

start=0
machine() { # <a|b|none> <command…>: one start with this TPM; the log in $L
  local q=""; start=$((start + 1)); L=$W/log$start
  if [ "$1" != none ]; then
    rm -f "$W/sock"
    swtpm socket --tpm2 --tpmstate "dir=$W/$1" --ctrl "type=unixio,path=$W/sock" --flags startup-clear --terminate >/dev/null 2>&1 & SW=$!
    for _ in $(seq 100); do [ ! -S "$W/sock" ] || break; sleep 0.1; done
    q="-chardev socket,id=chrtpm,path=$W/sock -tpmdev emulator,id=tpm0,chardev=chrtpm -device tpm-tis,tpmdev=tpm0"
  fi
  QARGS="$q -drive file=$W/disk,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" WAIT="${WAIT:-60}" \
    timeout 240 python3 tools/kern-test/qtest.py "$W/esp.img" "${@:2}" >"$L" 2>&1 || true
  [ -z "$SW" ] || { wait "$SW" 2>/dev/null || true; SW=; }
  if grep -aqiE "kernel panic|PANIK" "$L"; then echo "FAIL  kernel panic (start $start)"; fail=1; fi
}
I="/bin/ultar-ident"; O="--state /data/ident --run /tmp/ident --kernel /dev/null --roots /km/roots"
wort() { grep -a "^$1=" "$L" | tail -1 | tr -d '\r' | cut -d= -f2-; }
# what lies on the disk, the TPMs' names shortened
platte() {
  python3 - "$W/disk" "$W/data" <<'PY'
import os, sys
with open(sys.argv[1], "rb") as d, open(sys.argv[2], "r+b") as p:
    d.seek(1 << 20)
    p.write(d.read(os.path.getsize(sys.argv[2])))
PY
  e2fsck -y -E journal_only "$W/data" >/dev/null 2>&1 || true
  debugfs -R "ls -p /ident" "$W/data" 2>/dev/null | cut -d/ -f6 | grep -vxE '|\.|\.\.' | sed -E 's/[0-9a-f]{16}/T/' | sort | tr '\n' ' '
}

machine none "$I publish $O" "$I show $O" "zeige /proc/ultar/ident_key"
CODE=$(wort code); check "without a TPM: the plain file" "$(wort secret) $(platte)" "plain secret "
check "… a device code" "${CODE%%-*}" UGK

machine a "$I publish $O" "$I show $O" "zeige /proc/ultar/ident_key" "protokoll"
KEY_A=$(grep -aoE '^[0-9a-f]{64}' "$L" | tail -1); check "the TPM gives a key" "${#KEY_A}" 64
check "the installation gets a TPM: same code" "$(wort secret) $(wort code)" "tpm $CODE"
check "… sealed, the plain file still there for the other slot" "$(platte)" "secret secret.T.tpm "
hat "the kernel says that there is one" "[tpm] device key for the installation secret"
check "… never the key itself" "$(grep -ac "$KEY_A" "$L")" 1

machine a "$I publish $O" "$I show $O" "zeige /proc/ultar/ident_key"
check "next start: same key, same code" "$(grep -aoE '^[0-9a-f]{64}' "$L" | tail -1) $(wort code)" "$KEY_A $CODE"
check "… only the sealed secret is left" "$(platte)" "secret.T.tpm "

machine b "$I publish $O" "$I show $O" "zeige /proc/ultar/ident_key"
hat "the disk in another machine: said" "sealed for another TPM"
B=$(wort code); check "… an identity of its own" "$([ "$B" != "$CODE" ] && [ -n "$B" ] && echo own)" own
check "… another key" "$([ "$(grep -aoE '^[0-9a-f]{64}' "$L" | tail -1)" != "$KEY_A" ] && echo other)" other

machine none "$I publish --boot $O" "$I show $O"
hat "TPM switched off: said" "does not answer at this start"
check "… no code, nothing replaced" "$(wort code)$(platte)" "secret.T.tpm secret.T.tpm "

machine a "$I publish $O" "$I show $O" "$I request --tpm-key /proc/ultar/ident_key"
check "back in the first machine: its own code" "$(wort code)" "$CODE"
grep -a '^ultar-km-request-v1 ' "$L" | tail -1 | tr -d '\r' >"$W/request"
LINE=$("$FERTIGUNG" keygen --out "$W/line.secret" | sed -n 's/^public //p')
"$FERTIGUNG" line --root "$W/root.secret" --key "$LINE" --model KM1 --from 1 --until 9 --days 1 --out "$W/line.cert" >/dev/null
check "the production line certifies what the machine asked for" "$("$FERTIGUNG" device --line "$W/line.secret" --cert "$W/line.cert" \
  --roots "$W/roots" --revision A0 --book "$W/book" --request "$W/request" --out "$W/device.km" | cut -c1-28)" "FERTIGUNG: OK (KM1-A0-000001"
SERIAL=$(cut -d' ' -f2 <(sed -n 2p "$W/device.km"))
mcopy -i "$W/esp.img" "$W/device.km" ::/km/

machine a "$I publish $O" "$I accept /km/device.km $O" "$I prove kauf-4711 $O"
check "the machine takes its certificate" "$(wort serial)" "$SERIAL"
grep -aoE '^[0-9a-f]{128}' "$L" | tail -1 >"$W/proof"
check "… and proves itself to a buyer" "$("$FERTIGUNG" check --roots "$W/roots" --certificate "$W/device.km" --question kauf-4711 \
  --proof "$(cat "$W/proof")")" "FERTIGUNG: OK ($SERIAL: from KM, and this is the device)"
machine a "$I publish $O" "$I show $O"
check "the serial number at every start" "$(wort serial)" "$SERIAL"
machine b "$I publish $O" "$I show $O"
hat "the certificate in the other machine: refused" "belongs to another device"
check "… no serial number there" "$(wort serial)" ""
[ "$fail" = 0 ] || exit 1
echo "IDENT-TPM: ALLES OK ($n checks, $start starts)"
