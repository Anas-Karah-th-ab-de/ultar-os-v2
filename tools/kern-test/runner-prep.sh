#!/usr/bin/env bash
# Prepares the owner's permanent runner (labels self-hosted, ultar-kvm; Linux X64 with KVM) for the QEMU
# jobs of .github/workflows/ci.yml and says plainly what is missing, before an hour of tests starts:
#   0. whether this computer can do such a job at all: x86-64 Linux with apt, KVM, passwordless sudo where the tests need
#      it (NEED_SUDO=1: the Linux area via mmdebstrap, the LUKS test via cryptsetup). What it lacks here no package mends:
#      a job that landed on the wrong runner says so in its first seconds (OFFEN-PLAN 7.28);
#   1. leftovers of an earlier run: scripts of a job that is gone (tools/ci/reste-beenden.sh), QEMU processes
#      started from this workspace, the LUKS test mappings of
#      crypt-data.sh and luks-interop.sh, untracked files and out/ (cleared here at the start, never at the end of a job: the
#      logs of a failed run stay in out/ until the next run), build directories (target/) only when they
#      have grown beyond TARGET_MAX_GB together;
#   2. the Ubuntu packages named as arguments: only the missing ones are installed (needs `sudo -n`); a mirror that does
#      not answer is tried again and then named as such, exit 75 (tools/ci/umgebung.sh);
#   3. tools, the OVMF firmware, free disk space.
# Usage: [NEED_SUDO=1] tools/kern-test/runner-prep.sh [PACKAGE...]
#   Without packages: the list of the kernel job (ci.sh with every part: Secure Boot needs virt-fw-vars
#   and swtpm, the token check softhsm2 and opensc) – also what the device check list A3 runs. Before
#   11.12.2026 no list meant no package checked: "all 0 packages present", then ci.sh stopped at
#   SECUREBOOT with "tool missing: virt-fw-vars" (device report HW-3 C1/C15).
# Exit 1 with one "::error::" line per problem; the job then stops before the tests.
#   runner-prep.sh --selbsttest   the decisions of step 0 with stand-ins
set -uo pipefail
cd "$(dirname "$0")/../.."
ws=$PWD
problems=()
KVM=${PREP_KVM:-/dev/kvm}
source tools/ci/umgebung.sh
have_sudo=0
sudo -n true 2>/dev/null && have_sudo=1

# 0. can this computer do such a job? One line per reason in $falsch
rechner_pruefen() {
  falsch=()
  [ "$(uname -s) $(uname -m)" = "Linux x86_64" ] || falsch+=("it is $(uname -s) $(uname -m), these jobs need Linux on x86-64")
  command -v apt-get >/dev/null && command -v dpkg-query >/dev/null || falsch+=("no apt: these jobs need Ubuntu")
  if [ ! -e "$KVM" ]; then
    falsch+=("$KVM missing: no KVM on this machine (virtualisation off in the firmware, or module kvm_intel/kvm_amd not loaded)")
  elif { [ ! -r "$KVM" ] || [ ! -w "$KVM" ]; } && [ "$have_sudo" = 1 ] && command -v setfacl >/dev/null \
      && sudo -n setfacl -m "u:$(id -un):rw" "$KVM" 2>/dev/null && [ -r "$KVM" ] && [ -w "$KVM" ]; then
    # the runner service started before its user joined group kvm (or never did): a file ACL for this user
    # takes effect at once; it lasts until the next reboot, the lasting fix is the group (see the message below)
    echo "prep: $KVM opened for $(id -un) with an ACL (lasting: sudo usermod -aG kvm $(id -un), restart the runner)"
  elif [ ! -r "$KVM" ] || [ ! -w "$KVM" ]; then
    falsch+=("$KVM not readable and writable for $(id -un): sudo usermod -aG kvm $(id -un), then restart the runner service")
  fi
  if [ "${NEED_SUDO:-0}" = 1 ] && [ "$have_sudo" = 0 ]; then
    falsch+=("no passwordless sudo for $(id -un): the Linux area (mmdebstrap) and the LUKS test (cryptsetup) run with sudo -n")
  fi
  [ "${#falsch[@]}" = 0 ]
}
melden() { # <title> <line>…
  local t=$1 z; shift
  for z in "$@"; do echo "::error title=$t::$(uname -n) (${RUNNER_NAME:-no runner name}): $z"; done
}
if [ "${1:-}" = --selbsttest ]; then
  W=$(mktemp -d); trap 'rm -rf "$W"' EXIT; gut=1
  fall() { # <what> <expected number of reasons> <text>
    rechner_pruefen > /dev/null; [ "${#falsch[@]}" = "$2" ] && { [ "$2" = 0 ] || grep -qF -- "$3" <<<"${falsch[*]}"; } \
      && echo "ok    $1" || { echo "FAIL  $1: ${#falsch[@]} reasons: ${falsch[*]}"; gut=0; }
  }
  touch "$W/kvm"; have_sudo=1
  KVM=$W/kvm NEED_SUDO=1 fall "a computer that can" 0
  KVM=$W/keins fall "no KVM" 1 "keins missing"
  have_sudo=0; KVM=$W/kvm NEED_SUDO=1 fall "no sudo where a test needs it" 1 "no passwordless sudo"
  KVM=$W/kvm fall "no sudo, and no test needs it" 0
  uname() { case "$1" in -s) echo Darwin ;; *) echo arm64 ;; esac; }
  KVM=$W/keins NEED_SUDO=1 fall "the wrong computer altogether" 3 "it is Darwin arm64"
  [ "$gut" = 1 ] && echo "RUNNER-PREP-SELBSTTEST: ALLES OK"; exit $((1 - gut))
fi
rechner_pruefen || { melden "Falscher Runner für diesen Job" "${falsch[@]}"; exit 1; }

# 1. leftovers
# scripts of a cancelled job that go on in this workspace (24.12.2026: they formatted the image the next job was filling)
bash tools/ci/reste-beenden.sh "${GITHUB_WORKSPACE:-$ws}" \
  || problems+=("processes of an earlier job still run in $ws and would write into this job's files")
if pgrep -f "qemu-system-x86_64.*$ws/" >/dev/null 2>&1; then
  pkill -f "qemu-system-x86_64.*$ws/" || true
  sleep 2
  pkill -9 -f "qemu-system-x86_64.*$ws/" || true
  echo "prep: ended QEMU processes of an earlier run"
fi
# another runner of this computer may be using them right now: crypt-data.sh and luks-interop.sh hold this lock
if [ "$have_sudo" = 1 ] && command -v cryptsetup >/dev/null; then
  for m in ultar-crypt-t ultar-luks-t1 ultar-luks-t2; do
    [ -e "/dev/mapper/$m" ] || continue
    ( flock -n 7 || { echo "prep: $m belongs to a gate of another runner, left alone"; exit; }
      sudo -n cryptsetup close "$m" 2>/dev/null && echo "prep: closed the LUKS test mapping $m of an earlier run" ) 7<"$(command -v cryptsetup)"
  done
fi
# untracked files of earlier checkouts go; the build directories stay (they make the next build fast)
# out/foreign-linux is built as root (mmdebstrap, foreign-e2e.sh): on the own (self-hosted) runners the files of an
# earlier run stay root-owned and `rm -rf out` could not remove them (CI 21.12.2026: thousands of "Permission denied",
# out/ not clean) – take them over first. The build directories too: one gate built as root, and no job could renew those
# parts any more (CI 25.12.2026: "failed to write …/.fingerprint/…: Permission denied")
if [ "${RUNNER_ENVIRONMENT:-self-hosted}" = self-hosted ] && [ "$have_sudo" = 1 ]; then
  for d in out target kernel/ultar-kern/target; do
    if [ -d "$d" ] && [ -n "$(find "$d" -xdev ! -user "$(id -u)" -print -quit 2>/dev/null)" ]; then
      sudo -n chown -hR "$(id -u):$(id -g)" "$d" && echo "prep: took over root-owned files under $d/ of an earlier run"
    fi
  done
fi
git clean -ffdxq -e target -e '/kernel/ultar-kern/target' 2>/dev/null || true
rm -rf out
[ ! -e out ] || echo "prep: warning - out/ not fully removed (files of another user, e.g. $(find out ! -user "$(id -u)" -print -quit 2>/dev/null))"
mkdir -p out/tmp
limit_gb=${TARGET_MAX_GB:-80}
used_gb=$(du -sk target kernel/ultar-kern/target drivers/kernel/*/target 2>/dev/null | awk '{s+=$1} END {print int(s/1048576)}')
if [ "${used_gb:-0}" -gt "$limit_gb" ]; then
  echo "prep: build directories hold ${used_gb} GiB (more than $limit_gb) - removed, the next build starts cold"
  rm -rf target kernel/ultar-kern/target drivers/kernel/*/target
fi

# 2. packages: only what is missing
KERN_PAKETE="rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools exfatprogs gdisk ntfs-3g qemu-utils e2fsprogs tesseract-ocr tesseract-ocr-ara python3-pil mmdebstrap cryptsetup build-essential acl openssl sbsigntool osslsigncode python3-virt-firmware swtpm tpm2-tools wpasupplicant iproute2 softhsm2 opensc libengine-pkcs11-openssl"
if [ "$#" -eq 0 ]; then
  # shellcheck disable=SC2086 # the list is words
  set -- $KERN_PAKETE
  echo "prep: no packages named - the kernel job's list ($# packages)"
fi
rc=0; pakete_holen "$@" || rc=$?
[ "$rc" != 75 ] || { melden "Umgebung, nicht der Code" "the package mirror does not answer (see UMGEBUNG above); run the failed jobs again when it does"; exit 75; }
[ "$rc" = 0 ] || problems+=("packages could not be installed (see above): $*")

# 3. tools, firmware, disk
for c in qemu-system-x86_64 qemu-img mcopy mkfs.vfat mke2fs python3 gcc make git; do
  command -v "$c" >/dev/null 2>&1 || problems+=("command $c not found")
done
[ -x /usr/lib/rust-1.97/bin/cargo ] || problems+=("/usr/lib/rust-1.97/bin/cargo missing (packages rustc-1.97 cargo-1.97 rust-1.97-src)")
[ -f /usr/share/OVMF/OVMF_CODE_4M.fd ] || problems+=("UEFI firmware /usr/share/OVMF/OVMF_CODE_4M.fd missing (package ovmf)")
free_gb=$(df -Pk "$ws" | awk 'NR == 2 {print int($4 / 1048576)}')
[ "${free_gb:-0}" -ge 25 ] || problems+=("only ${free_gb:-0} GiB free under $ws (the images and builds need about 25)")

if [ "${#problems[@]}" -gt 0 ]; then
  melden "Runner unvollständig" "${problems[@]}"
  exit 1
fi
echo "prep: ok - KVM usable, $(nproc) processors, ${free_gb} GiB free, build directories ${used_gb:-0} GiB"
