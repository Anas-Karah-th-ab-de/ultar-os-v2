#!/bin/sh
# Signer program of the production path (SECURITY-AUDIT R-22, docs/archiv/integration/delivery.md "Production path"): the
# protocol of system/core/ultar-signer (public / sign / sign-digest, as secret-signer.sh), but a signature is made
# only when
#   * the computer has no network (freigabe.sh offline), and
#   * the release files in FREIGABE_DIR are exactly those of the approval list FREIGABE_LISTE and two different
#     people approved that list (freigabe.sh pruefen).
# Then the call goes to the real signer FREIGABE_INNER (default tools/release/secret-signer.sh with ULTAR_KEY_DIR on
# the encrypted offline medium; a hardware token's signer works the same). `public` needs no approval.
#   ULTAR_SIGNER=tools/release/freigabe-signer.sh FREIGABE_LISTE=<freigabe.txt> FREIGABE_DIR=<release dir> \
#     tools/release/deliver.sh …
# FREIGABE_OFFLINE=0 drops the network check (only for the staging test tools/release/test-freigabe.sh).
set -eu
here=$(cd "$(dirname "$0")" && pwd -P)
inner="${FREIGABE_INNER:-$here/secret-signer.sh}"
case "${1:-}" in
  public) exec "$inner" "$@" ;;
  sign | sign-digest)
    [ -n "${FREIGABE_LISTE:-}" ] && [ -n "${FREIGABE_DIR:-}" ] || { echo "freigabe-signer: FREIGABE_LISTE und FREIGABE_DIR fehlen" >&2; exit 1; }
    if [ "${FREIGABE_OFFLINE:-1}" != 0 ]; then "$here/freigabe.sh" offline >&2; fi
    "$here/freigabe.sh" pruefen "$FREIGABE_LISTE" "$FREIGABE_DIR" >&2
    exec "$inner" "$@"
    ;;
  *) echo "freigabe-signer: public|sign|sign-digest <name>" >&2; exit 2 ;;
esac
