#!/bin/sh
# Signs the verity configuration of a system image on the release server (docs/integration/verity-start.md).
# Run as root.
#   sign-verity.sh <uverity-sign> <verity.conf> <verity.sig>
# verity.conf must carry rollback_index= (the number build-release.sh puts into the update manifest) and
# state_dev=. The secret key stays here: it is the update key (publish-update.sh keygen), whose public half
# is built into stage0 from rootfs/etc/ultar/update-keys/. The result is checked with the keys built into
# the tool, which are the keys a shipped stage0 trusts; a signature that only a laboratory key covers fails.
set -eu
SECRET=${VERITY_SECRET:-/var/lib/ultar-sign/update/update.secret}
fail() { echo "SIGN-VERITY: FEHLER ($*)" >&2; exit 1; }

TOOL=${1:?the uverity-sign program}
CONF=${2:?the verity.conf to sign}
OUT=${3:?where to write verity.sig}
[ -x "$TOOL" ] || fail "not a program: $TOOL"
[ -r "$CONF" ] || fail "cannot read $CONF"
[ -r "$SECRET" ] || fail "no update key; run: publish-update.sh keygen <uupdate-sign>"

"$TOOL" sign --conf "$CONF" --key "$SECRET" --out "$OUT" >/dev/null || fail "signing failed"
"$TOOL" verify --conf "$CONF" --sig "$OUT" >/dev/null || fail "$OUT does not verify with the built-in release key"
echo "SIGN-VERITY: OK ($OUT)"
