#!/usr/bin/env bash
# Sums up the shares of the kernel gates (job `kernel` of ci.yml; docs/archiv/integration/ci.md "Tore"):
#   kern-teile.sh --holen <folder>    the artefacts kernel-logs-<n> of this run, the newest of each name: after "Re-run failed
#                                     jobs" there are two of one share (gh, GH_TOKEN, GITHUB_REPOSITORY, GITHUB_RUN_ID)
#   kern-teile.sh <folder with kernel-logs-1 …> <number of shares>
# Each share left either its results (tore/ergebnis.json, ci-kern.log; also when it had passed on that computer before,
# bestanden.sh keeps them) or, when the merged train had passed it for the same tree, the train's address in
# uebernommen.txt - the train summed itself up. A share with neither is red: until 24.12.2026 a protocol that was missing
# only switched these checks off. Then: every gate of ci.sh ran in exactly one share and is green (tore.py --deckung),
# every share has its verdict, and in full depth every PASS of the readiness table is backed by its gate (nachweise.py;
# NACHWEISE=0: without).
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 2
holen() {
  local id name; rm -rf "$1"; mkdir -p "$1"
  gh api "repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/artifacts?per_page=100" \
    --jq '.artifacts | sort_by(.id) | map({(.name): .id}) | add // {} | to_entries[] | select(.key | startswith("kernel-logs-")) | "\(.value) \(.key)"' > "$1/liste" || return
  while read -r id name; do
    gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$id/zip" > "$1/$name.zip" && mkdir -p "$1/$name" && unzip -qo "$1/$name.zip" -d "$1/$name" || return
    echo "$name: artefact $id"
  done < "$1/liste"
}
if [ "${1:-}" = --holen ]; then
  source tools/ci/umgebung.sh
  mit_wiederholung "Protokolle der Teile (GitHub)" - holen "${2:?folder}"; exit
fi
ordner=${1:?folder} zahl=${2:?number of shares}
schlecht=0 fremd=0 ergebnisse=()
log=$(mktemp); trap 'rm -f "$log"' EXIT
fehl() { echo "::error title=Kern-Tore::$*"; schlecht=1; }
for t in $(seq "$zahl"); do
  d=$ordner/kernel-logs-$t
  if [ -f "$d/tore/ergebnis.json" ]; then
    ergebnisse+=("$d/tore/ergebnis.json"); cat "$d/ci-kern.log" >> "$log"
    grep -q "^CI-KERN-TEIL $t: ALLES OK" "$d/ci-kern.log" || fehl "share $t without its verdict"
  elif grep -q "im Merge-Zug bestanden: https://" "$d/uebernommen.txt" 2>/dev/null; then
    fremd=$((fremd + 1)); echo "info  Teil $t: $(cat "$d/uebernommen.txt")"
  else fehl "share $t left neither results nor the run it was taken from"; fi
done
if [ "${#ergebnisse[@]}" -gt 0 ]; then
  bash tools/kern-test/ci.sh --deckung --uebernommen "$fremd" "${ergebnisse[@]}" || schlecht=1
  if [ "${NACHWEISE:-1}" != 0 ]; then python3 -I tools/ci/nachweise.py --lauf "$log" || schlecht=1; fi
fi
[ "$schlecht" = 0 ] && echo "KERN-TEILE: ALLES OK ($zahl shares, $fremd from the merged train)" || { echo "KERN-TEILE: FEHLER"; exit 1; }
