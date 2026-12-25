#!/usr/bin/env bash
# Die Prüfprogramme für geraet-verbund.sh und geraet-gegenstelle.sh: die Prüfungen selbst, statisch gebaut, ohne Zeilen- und
# Namensangaben, in einem Archiv (sie laufen in Ultar gegen die Programme des Abbilds). Dazu „anrufleitung“, die Telefonleitung
# für den Anruf zwischen zwei Geräten (tools/geraet-oberflaeche/ablaeufe/zweigeraete.txt, 6.8).
#   tools/kern-test/verbund-proben.sh <Ziel.tgz>
# Gebaut wird mit eigenen Einstellungen (schnell statt klein); der übrige Bau bleibt davon unberührt.
set -euo pipefail
cd "$(dirname "$0")/../.."
Z=$(realpath -m "${1:?Ziel}"); T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
export RUSTFLAGS="-C target-feature=+crt-static" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=1
bau() { cargo "$@" --locked --release --target x86_64-unknown-linux-gnu --message-format=json 2>"$T/bau.log" >>"$T/bau.json" || { tail -20 "$T/bau.log"; exit 1; }; }
bau test --no-run -p ultar-launcher --test handover --test handover_apps --test jobs
bau test --no-run -p ultar-mesh --test files_gate --test files_gate_ends --test real_launcher --test clip_e2e
bau build -p ultar-mesh --example verbundchaos
bau build -p ultar-launcher --example zellverweis
bau build -p calls-e2e --example anrufleitung
python3 -I - "$T" <<'PY'
import json, shutil, sys
T = sys.argv[1]
namen = {"handover": "starter-uebergabe", "handover_apps": "starter-speichern", "jobs": "starter-aufgaben", "files_gate": "verbund-dateien",
         "files_gate_ends": "verbund-dateien-ende", "real_launcher": "verbund-starter", "clip_e2e": "verbund-ablage", "verbundchaos": "gegenstelle", "zellverweis": "zellverweis",
         "anrufleitung": "anrufleitung"}
da = set()
for zeile in open(f"{T}/bau.json", encoding="utf-8"):
    e = json.loads(zeile) if zeile.startswith("{") else {}
    name = namen.get(e.get("target", {}).get("name"))
    if name and e.get("executable"):
        shutil.copy(e["executable"], f"{T}/{name}"); da.add(name)
fehlt = set(namen.values()) - da
sys.exit(f"nicht gebaut: {sorted(fehlt)}" if fehlt else 0)
PY
(cd "$T" && strip starter-* verbund-* gegenstelle zellverweis anrufleitung && tar czf "$Z" starter-* verbund-* gegenstelle zellverweis anrufleitung)
echo "ok    $(basename "$Z"): $(tar tzf "$Z" | wc -l) Programme, $(($(stat -c %s "$Z") >> 20)) MiB"
