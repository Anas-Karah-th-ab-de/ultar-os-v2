#!/usr/bin/env bash
# Prüft, dass der Helfer ohne eingerichtete Cloud keinerlei Verbindung nach außen versucht: echte Dienste
# (ultar-agentd, ultar-llm-bus, ultar-llm-cloud, ultar-llm mit Test-Engine) in einem eigenen Netz-Namensraum, dessen
# Standardweg in „lo“ endet – so zählt der Kern jeden Versuch (TCP-Verbindung, UDP-Paket), auch den gescheiterten.
# Danach die Gegenprobe mit eingetragener Cloud. Letzte Zeile: „DATENSCHUTZ: ALLES OK“.
# Einzelheiten: system/services/ultar-agentd/examples/datenschutz.rs
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --quiet --locked -p ultar-agentd -p ultar-llm-bus -p ultar-llm-cloud --bins
cargo build --quiet --locked -p ultar-llm --no-default-features --bins
cargo build --quiet --locked -p ultar-agentd --example datenschutz
ns=(unshare --net); [ "$(id -u)" = 0 ] || ns=(unshare --user --map-root-user --net)
exec "${ns[@]}" bash -c 'ip link set lo up && ip route add default dev lo && exec target/debug/examples/datenschutz'
