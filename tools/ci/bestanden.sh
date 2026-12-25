#!/usr/bin/env bash
# Result cache of the QEMU jobs on the owner's permanent runners (docs/archiv/integration/ci.md "Result cache"): a job that
# already passed on this computer with exactly this source tree and exactly these tools does not run again - the
# same inputs give the same result. Typical case: the merge of a pull request into main gives the tree the pull
# request's run already tested. Never on a hosted runner (nothing persists), never in the nightly run or a manual
# "Run workflow" (they run every job in full, also to catch a flaky pass), and only a passed run is remembered.
#   bestanden.sh pruefen <job>   writes treffer=true|false to $GITHUB_OUTPUT
#   bestanden.sh merken <job>    remembers the pass of <job> for this tree
# A hit leaves out/ci-logs/uebernommen.txt (where the pass comes from) and, from this computer's store, the results the
# passed job had there (tore/ergebnis.json, *.log of its top folder): the job that sums up the kernel shares needs them.
# A merge onto main (23.12.2026): when the merged branch was a merge train (`offen/zug-*`, full depth) and the merge gives
# exactly its tree, a job that passed in the train's CI run passed for this tree too, whichever computer it ran on
# (`zug_bestanden`, GitHub API): main does not test the same bytes a second time.
# pruefen first asks GitHub whether this run is still wanted: a job of a run that was cancelled (GitHub has handed such
# jobs to the runners after the cancel, 17.12.2026) fails at once instead of holding a runner for an hour (needs
# GH_TOKEN with actions:read; when GitHub does not answer, the job runs).
# The key: the job, the tree of HEAD (every file of the checkout), the Rust toolchain, QEMU, OVMF and the kernel of
# the runner (KVM). Stored in $ULTAR_CI_BESTANDEN (default ~/.cache/ultar-ci-bestanden), shared by the runners of
# one user on one computer, entries older than 30 days are dropped.
set -euo pipefail
cmd=${1:?"pruefen|merken <job>"} job=${2:?"<job>"}
dir=${ULTAR_CI_BESTANDEN:-$HOME/.cache/ultar-ci-bestanden}
out=${GITHUB_OUTPUT:-/dev/null}

# a job of a cancelled run: stop before it builds anything
if [ "$cmd" = pruefen ] && [ -n "${GH_TOKEN:-}" ] && [ -n "${GITHUB_RUN_ID:-}" ]; then
  stand=$(curl -fsS --max-time 20 -H "Authorization: Bearer $GH_TOKEN" -H "Accept: application/vnd.github+json" \
    "${GITHUB_API_URL:-https://api.github.com}/repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" 2>/dev/null |
    python3 -c 'import json,sys; r=json.load(sys.stdin); print(r.get("status",""), r.get("conclusion") or "")' 2>/dev/null || true)
  if [ "$stand" = "completed cancelled" ]; then
    echo "BESTANDEN: Lauf $GITHUB_RUN_ID ist schon abgebrochen - der Job endet sofort und gibt den Runner frei"
    exit 1
  fi
fi

aus() {
  echo "BESTANDEN: aus ($1) - der Job läuft"
  [ "$cmd" != pruefen ] || echo "treffer=false" >>"$out"
  exit 0
}
[ "${RUNNER_ENVIRONMENT:-}" != github-hosted ] || aus "gehosteter Runner"
case "${GITHUB_EVENT_NAME:-}" in schedule|workflow_dispatch) aus "Lauf $GITHUB_EVENT_NAME prüft alles" ;; esac
[ "${ULTAR_CI_BESTANDEN_AUS:-0}" = 0 ] || aus "ULTAR_CI_BESTANDEN_AUS"

tree=$(git rev-parse 'HEAD^{tree}')
tools=$( {
  { /usr/lib/rust-1.97/bin/rustc --version 2>/dev/null || rustc --version; } | head -1
  qemu-system-x86_64 --version 2>/dev/null | head -1
  dpkg-query -W -f='${Package} ${Version}\n' ovmf qemu-system-x86 2>/dev/null || true
  uname -r
} )
key=$(printf '%s\n%s\n%s\n' "$job" "$tree" "$tools" | sha256sum | cut -c1-40)
mark=$dir/$job-$key
# the fast lane (<job>-schnell) is also satisfied by a full pass of the same tree
voll=""
case "$job" in *-schnell)
  voll=$dir/${job%-schnell}-$(printf '%s\n%s\n%s\n' "${job%-schnell}" "$tree" "$tools" | sha256sum | cut -c1-40) ;;
esac

# the job's name in ci.yml, as the API lists it
job_name() {
  case "$1" in
    kernel-[1-5]) echo "Kernel gates in QEMU (part ${1#kernel-} of 5)" ;;
    installer) echo "Graphical installation on the Ultar kernel (QEMU, A to Z)" ;;
    vmware) echo "VMware disk driven by emulated input (QEMU, lock screen to apps)" ;;
    apps_kern) echo "Every system app on the Ultar kernel (QEMU, launcher to window)" ;;
  esac
}
# prints the train's run when this push merged a train with the same tree in which <job> passed
zug_bestanden() {
  local name; name=$(job_name "$1")
  [ -n "$name" ] && [ "${GITHUB_EVENT_NAME:-}" = push ] && [ "${GITHUB_REF:-}" = refs/heads/main ] && [ -n "${GH_TOKEN:-}" ] || return 1
  JOB_NAME=$name TREE=$tree timeout 90 python3 -I "$(dirname "${BASH_SOURCE[0]}")/zug_bestanden.py"
}

uebernommen() { rm -rf out/ci-logs; mkdir -p out/ci-logs; echo "$1" > out/ci-logs/uebernommen.txt; }

case "$cmd" in
  pruefen)
    [ -f "$mark" ] || { [ -n "$voll" ] && [ -f "$voll" ] && mark=$voll; }
    if [ -f "$mark" ]; then
      echo "BESTANDEN: Treffer - $job hat mit Baum $tree und diesen Werkzeugen hier schon bestanden:"
      sed 's/^/  /' "$mark"
      echo "treffer=true" >>"$out"
      uebernommen "auf $(hostname) bestanden: $(head -1 "$mark")"
      [ ! -d "$mark.d" ] || cp -r "$mark.d/." out/ci-logs/
      { echo "### $job: schon bestanden"; echo; echo "Gleicher Quellbaum \`$tree\`, gleiche Werkzeuge, auf $(hostname):"; echo; sed 's/^/    /' "$mark"; } \
        >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
    elif zug=$(zug_bestanden "$job"); then
      echo "BESTANDEN: Treffer - $job hat mit Baum $tree im Merge-Zug bestanden: $zug"
      uebernommen "im Merge-Zug bestanden: $zug"
      echo "treffer=true" >>"$out"
      printf '### %s: im Merge-Zug bestanden\n\nGleicher Quellbaum `%s`: %s\n' "$job" "$tree" "$zug" >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
    else
      echo "BESTANDEN: kein Treffer ($job, Baum $tree) - der Job läuft"
      echo "treffer=false" >>"$out"
    fi ;;
  merken)
    mkdir -p "$dir"
    find "$dir" -type f -mtime +30 -delete 2>/dev/null || true
    find "$dir" -mindepth 1 -type d -empty -delete 2>/dev/null || true
    rm -rf "$mark.d"
    if [ -d out/ci-logs ]; then
      mkdir -p "$mark.d/tore"
      cp out/ci-logs/*.log "$mark.d/" 2>/dev/null || true; cp out/ci-logs/tore/ergebnis.json "$mark.d/tore/" 2>/dev/null || true
    fi
    printf 'Lauf %s/%s/actions/runs/%s (Versuch %s), Commit %s, %s\n%s\n' "${GITHUB_SERVER_URL:-}" "${GITHUB_REPOSITORY:-}" \
      "${GITHUB_RUN_ID:-?}" "${GITHUB_RUN_ATTEMPT:-?}" "$(git rev-parse HEAD)" "$(date -u +%FT%TZ)" "$tools" >"$mark.tmp"
    mv "$mark.tmp" "$mark"
    echo "BESTANDEN: gemerkt ($job, Baum $tree)" ;;
  *) echo "bestanden.sh pruefen|merken <job>" >&2; exit 2 ;;
esac
