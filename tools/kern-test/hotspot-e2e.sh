#!/usr/bin/env bash
# This device's internet for the devices behind one of its cards (hotspot, a shared cable; OFFEN-PLAN 8.1), with played networks
# (hotspot-e2e.py): the kernel's part (translation, who gets where, what is forged), then through the shipped network service
# (addresses, names, no second router). No root, nothing of the computer's own network. IMG=<esp image> (else
# scripts/build-kern.sh builds one); DIENSTE_BIN=<dir> with the static programs (dienste-bild.sh); TEIL=kern|dienst: only that
# one. Verdict line: "HOTSPOT-E2E: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/kern-test/dienste-bild.sh
if [ -z "${IMG:-}" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ "${TEIL:-kern}" = kern ]; then
  if ! timeout 600 python3 -B tools/kern-test/hotspot-e2e.py "$IMG"; then echo "FAIL  HOTSPOT-E2E (Kern)"; exit 1; fi
fi
if [ "${TEIL:-dienst}" = dienst ]; then
  services_build
  WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
  services_image "$WORK/esp.img"
  if ! timeout 900 python3 -B tools/kern-test/hotspot-e2e.py --dienst "$WORK/esp.img"; then echo "FAIL  HOTSPOT-E2E (Dienst)"; exit 1; fi
fi
echo "ok    HOTSPOT-E2E: ALLES OK"
