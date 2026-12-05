#!/usr/bin/env bash
# Bauschritt des geprüften Starts (OFFEN-PLAN 7.3c): hängt an ein ext4-Systemabbild den Verity-Bereich an –
# Kopf (16 KiB) mit der noch unsignierten verity.conf, dann den Hash-Baum (dm-verity Format 1, SHA-256, Blöcke
# 4 KiB, Salz aus /dev/urandom; Aufbau docs/integration/verity-start.md). Gibt die Wurzel aus (Zeile roothash=…).
#   bash tools/release/mkverity.sh <system.ext4> <rollback_index> [--sign-lab]
# rollback_index: dieselbe Zahl wie im Update-Manifest (major·1 000 000 + minor·1 000 + patch).
# Signiert wird auf dem Release-Server (tools/release/vps/sign-verity.sh image …). --sign-lab signiert sofort mit
# dem OFFENEN Entwicklungsschlüssel (system/core/ultar-secure/keys/verity-dev.secret) – nur Laborkerne
# (Feature verity-labor) vertrauen ihm. UVERITY_MK=<Programm> nimmt ein schon gebautes uverity-mk.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG=${1:?Aufruf: mkverity.sh <system.ext4> <rollback_index> [--sign-lab]}
IDX=${2:?rollback_index fehlt}
MK=${UVERITY_MK:-${CARGO_TARGET_DIR:-target}/release/uverity-mk}
if [ -z "${UVERITY_MK:-}" ]; then
  cargo build -q --release -p ultar-verity --features werkzeug --bin uverity-mk || { echo "MKVERITY: FEHLER (uverity-mk bauen)"; exit 1; }
fi
[ -x "$MK" ] || { echo "MKVERITY: FEHLER ($MK fehlt)"; exit 1; }
SALT=$(od -An -tx1 -N32 /dev/urandom | tr -d ' \n')
"$MK" format --image "$IMG" --rollback-index "$IDX" --salt "$SALT" || { echo "MKVERITY: FEHLER (format $IMG)"; exit 1; }
if [ "${3:-}" = --sign-lab ]; then
  "$MK" sign-lab --image "$IMG" --key system/core/ultar-secure/keys/verity-dev.secret || { echo "MKVERITY: FEHLER (sign-lab)"; exit 1; }
  "$MK" check --image "$IMG" --lab >/dev/null || { echo "MKVERITY: FEHLER (Prüfung nach sign-lab)"; exit 1; }
fi
