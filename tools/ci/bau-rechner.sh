#!/usr/bin/env bash
# Prepares the computer of a CI job that needs no QEMU (docs/archiv/integration/ci.md „Eigene Bau-Runner“): the owner's own
# build runners (variables ULTAR_BAU_RUNNER, ULTAR_BAU2_RUNNER, ULTAR_STABIL_RUNNER) or, without them, a hosted one.
#   bau-rechner.sh [PACKAGE…]      the Ubuntu packages the job needs
# On an own runner: stops on the signing computer (it does no more than today: no build job is added next to the keys),
# removes the leftovers of the last job (target/ stays: the next build is fast), installs only missing packages.
# On a hosted runner: installs the missing packages.
# Exit 1 with one "::error::" line per problem.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
fail() { echo "::error::bau-rechner: $*"; exit 1; }

if [ "${RUNNER_ENVIRONMENT:-self-hosted}" != github-hosted ]; then
  # the signing service and its key volume (tools/release/sign-dienst-einrichten.sh, sign-schluessel.sh)
  for p in ${BAU_RECHNER_SIGNIER:-/run/ultar-sign /etc/ultar-sign /opt/ultar/schluessel}; do
    [ ! -e "$p" ] || fail "$(hostname) is the signing computer ($p): take the label of ULTAR_BAU_RUNNER off its runner"
  done
  if [ -n "${GITHUB_WORKSPACE:-}" ]; then   # never in somebody's own checkout
    # the nightly kernel chain (stabilitaet.yml) runs on these runners too and builds out/foreign-linux as root: take it
    # over first, `git clean` could not remove it (24.12.2026: every job red until then); as runner-prep.sh does
    if [ -d out ] && [ -n "$(find out ! -user "$(id -u)" -print -quit 2>/dev/null)" ]; then
      sudo -n chown -hR "$(id -u):$(id -g)" out && echo "bau-rechner: took over root-owned files under out/"
    fi
    git clean -ffdxq -e target -e '/kernel/ultar-kern/target' 2>/dev/null || true
    rm -rf out
    [ ! -e out ] || fail "out/ of an earlier run cannot be removed"
    limit=${TARGET_MAX_GB:-80}
    used=$(du -sk target kernel/ultar-kern/target 2>/dev/null | awk '{s+=$1} END {print int(s/1048576)}')
    if [ "${used:-0}" -gt "$limit" ]; then
      echo "bau-rechner: build directories hold ${used} GiB (more than $limit) - removed"; rm -rf target kernel/ultar-kern/target
    fi
  fi
  # what the steps of these jobs call and a hosted runner has anyway
  for c in git gh curl unzip python3 gcc rustup; do command -v "$c" >/dev/null || fail "command $c missing on $(hostname) (docs/archiv/integration/ci.md)"; done
  # cargo and rustc of rustup (it has the pinned version and the extra targets), not another one earlier in PATH
  # (server1: /usr/local/bin has Ubuntu's, "can't find crate for core" in the aarch64 build)
  if [ -n "${GITHUB_PATH:-}" ]; then
    d=$HOME/.cache/ultar-rustup-bin; mkdir -p "$d"
    for c in cargo rustc rustdoc rustfmt cargo-fmt cargo-clippy clippy-driver; do ln -sfn "$(command -v rustup)" "$d/$c"; done
    echo "$d" >> "$GITHUB_PATH"
  fi
fi

missing=()
for p in "$@"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || missing+=("$p")
done
if [ "${#missing[@]}" -gt 0 ]; then
  sudo -n true 2>/dev/null || fail "packages missing and no passwordless sudo: sudo apt-get install ${missing[*]}"
  [ "${RUNNER_ENVIRONMENT:-self-hosted}" != github-hosted ] || sudo rm -f /etc/apt/sources.list.d/microsoft-prod.*
  opts=(-o Acquire::Retries=5 -o Acquire::http::Timeout=60 -o Acquire::https::Timeout=60 -o DPkg::Lock::Timeout=300)
  sudo -n timeout 900 apt-get "${opts[@]}" update -qq || echo "bau-rechner: apt-get update reported a problem - installing with the lists there are"
  sudo -n env DEBIAN_FRONTEND=noninteractive timeout 900 apt-get "${opts[@]}" install -y -qq --no-install-recommends "${missing[@]}" \
    || fail "apt-get could not install: ${missing[*]}"
fi
echo "bau-rechner: ok - $(hostname), $(nproc) processors, $(df -Pk . | awk 'NR == 2 {print int($4 / 1048576)}') GiB free"
