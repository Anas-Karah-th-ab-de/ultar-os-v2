#!/usr/bin/env bash
# The protocols of a QEMU job, gathered in out/ci-logs for its artefact (docs/archiv/integration/ci.md "Protokolle"; one script
# since 24.12.2026, before that four steps with four lists of names).
#   protokolle.sh <outcome of the job: success|failure|cancelled> [folder with pictures…]
# Text only, no images: every *.log, *.txt, *.out, *.json and tmp.* below out/ up to 64 MiB. A job that did not pass keeps
# them whole - what a red gate wrote is all there under tore/<gate>/ -, a green one their last 4 MiB (the private repository
# has 500 MB for all artefacts together). Pictures (PNG below 2 MiB) of the named folders come along.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 2
ende=${1:?outcome}; shift
ziel=out/ci-logs; rm -rf "$ziel"; mkdir -p "$ziel"
# nothing of an earlier run: a job that ended before it cleared out/ (wrong runner) would hand those over as its own
neu=(); [ -z "${GITHUB_ACTIONS:-}" ] || [ ! -f .git/FETCH_HEAD ] || neu=(-newer .git/FETCH_HEAD)
[ "$ende" = success ] && rest=4194304 || rest=67108864
n=0
while IFS= read -r -d '' f; do
  grep -Iq . "$f" 2>/dev/null || continue    # empty, or no text
  mkdir -p "$ziel/$(dirname "${f#out/}")"
  tail -c "$rest" "$f" > "$ziel/${f#out/}" && n=$((n + 1))
done < <(find out \( -path "$ziel" -o -path out/vorbau -o -path out/tmp/ultar-os-bau \) -prune -o -type f -size -65536k "${neu[@]}" \
  \( -name '*.log' -o -name '*.log.*' -o -name '*.txt' -o -name '*.out' -o -name '*.err' -o -name 'ergebnis.json' -o -name 'tmp.*' -o -name 'installer-e2e*' \
     -o -path 'out/tore/*/protokolle/*' \) -print0)
b=0
for ordner in "$@"; do
  while IFS= read -r -d '' f; do
    mkdir -p "$ziel/$(dirname "${f#out/}")"; cp "$f" "$ziel/${f#out/}" && b=$((b + 1))
  done < <(find "$ordner" -type f -name '*.png' -size -2048k "${neu[@]}" -print0 2>/dev/null | head -z -n 1500)
done
echo "protokolle: $n text files, $b pictures, $(du -sh "$ziel" | cut -f1)"
