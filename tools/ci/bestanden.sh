#!/usr/bin/env bash
# Result cache of the QEMU jobs on the owner's permanent runners (docs/integration/ci.md "Result cache"): a job that
# already passed on this computer with exactly this source tree and exactly these tools does not run again - the
# same inputs give the same result. Typical case: the merge of a pull request into main gives the tree the pull
# request's run already tested. Never on a hosted runner (nothing persists), never in the nightly run or a manual
# "Run workflow" (they run every job in full, also to catch a flaky pass), and only a passed run is remembered.
#   bestanden.sh pruefen <job>   writes treffer=true|false to $GITHUB_OUTPUT
#   bestanden.sh merken <job>    remembers the pass of <job> for this tree
# The key: the job, the tree of HEAD (every file of the checkout), the Rust toolchain, QEMU, OVMF and the kernel of
# the runner (KVM). Stored in $ULTAR_CI_BESTANDEN (default ~/.cache/ultar-ci-bestanden), shared by the runners of
# one user on one computer, entries older than 30 days are dropped.
set -euo pipefail
cmd=${1:?"pruefen|merken <job>"} job=${2:?"<job>"}
dir=${ULTAR_CI_BESTANDEN:-$HOME/.cache/ultar-ci-bestanden}
out=${GITHUB_OUTPUT:-/dev/null}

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

case "$cmd" in
  pruefen)
    if [ -f "$mark" ]; then
      echo "BESTANDEN: Treffer - $job hat mit Baum $tree und diesen Werkzeugen hier schon bestanden:"
      sed 's/^/  /' "$mark"
      echo "treffer=true" >>"$out"
      { echo "### $job: schon bestanden"; echo; echo "Gleicher Quellbaum \`$tree\`, gleiche Werkzeuge, auf $(hostname):"; echo; sed 's/^/    /' "$mark"; } \
        >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
    else
      echo "BESTANDEN: kein Treffer ($job, Baum $tree) - der Job läuft"
      echo "treffer=false" >>"$out"
    fi ;;
  merken)
    mkdir -p "$dir"
    find "$dir" -type f -mtime +30 -delete 2>/dev/null || true
    printf 'Lauf %s/%s/actions/runs/%s (Versuch %s), Commit %s, %s\n%s\n' "${GITHUB_SERVER_URL:-}" "${GITHUB_REPOSITORY:-}" \
      "${GITHUB_RUN_ID:-?}" "${GITHUB_RUN_ATTEMPT:-?}" "$(git rev-parse HEAD)" "$(date -u +%FT%TZ)" "$tools" >"$mark.tmp"
    mv "$mark.tmp" "$mark"
    echo "BESTANDEN: gemerkt ($job, Baum $tree)" ;;
  *) echo "bestanden.sh pruefen|merken <job>" >&2; exit 2 ;;
esac
