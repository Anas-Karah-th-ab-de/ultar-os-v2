#!/usr/bin/env bash
# Prepares the owner's permanent runner (labels self-hosted, ultar-kvm; Linux X64 with KVM) for the QEMU
# jobs of .github/workflows/ci.yml and says plainly what is missing, before an hour of tests starts:
#   1. leftovers of an earlier run: scripts of a job that is gone (tools/ci/reste-beenden.sh), QEMU processes
#      started from this workspace, the LUKS test mappings of
#      crypt-data.sh and luks-interop.sh, untracked files and out/ (cleared here at the start, never at the end of a job: the
#      logs of a failed run stay in out/ until the next run), build directories (target/) only when they
#      have grown beyond TARGET_MAX_GB together;
#   2. the Ubuntu packages named as arguments: only the missing ones are installed (needs `sudo -n`);
#   3. tools, the OVMF firmware, KVM (/dev/kvm readable and writable for the runner's user), passwordless
#      sudo where the tests need it (NEED_SUDO=1: the Linux area via mmdebstrap, the LUKS test via
#      cryptsetup), free disk space.
# Usage: [NEED_SUDO=1] tools/kern-test/runner-prep.sh [PACKAGE...]
#   Without packages: the list of the kernel job (ci.sh with every part: Secure Boot needs virt-fw-vars
#   and swtpm, the token check softhsm2 and opensc) – also what the device check list A3 runs. Before
#   11.12.2026 no list meant no package checked: "all 0 packages present", then ci.sh stopped at
#   SECUREBOOT with "tool missing: virt-fw-vars" (device report HW-3 C1/C15).
# Exit 1 with one "::error::" line per problem; the job then stops before the tests.
set -uo pipefail
cd "$(dirname "$0")/../.."
ws=$PWD
problems=()
have_sudo=0
sudo -n true 2>/dev/null && have_sudo=1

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
# out/ not clean) – take them over first
if [ "${RUNNER_ENVIRONMENT:-self-hosted}" = self-hosted ] && [ "$have_sudo" = 1 ] && [ -d out ] \
    && [ -n "$(find out ! -user "$(id -u)" -print -quit 2>/dev/null)" ]; then
  sudo -n chown -R "$(id -u):$(id -g)" out && echo "prep: took over root-owned files under out/ of an earlier run"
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
KERN_PAKETE="rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools exfatprogs ntfs-3g qemu-utils e2fsprogs tesseract-ocr tesseract-ocr-ara python3-pil mmdebstrap cryptsetup build-essential acl openssl sbsigntool osslsigncode python3-virt-firmware swtpm softhsm2 opensc libengine-pkcs11-openssl"
if [ "$#" -eq 0 ]; then
  # shellcheck disable=SC2086 # the list is words
  set -- $KERN_PAKETE
  echo "prep: no packages named - the kernel job's list ($# packages)"
fi
missing=()
for p in "$@"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || missing+=("$p")
done
if [ "${#missing[@]}" -gt 0 ]; then
  if [ "$have_sudo" = 1 ]; then
    echo "prep: installing ${missing[*]}"
    # a stalled mirror connection hung a hosted runner here for 44 minutes without a line (07.12.2026,
    # job vmware-input on main, cut by its time limit): give up on a stalled download after 60 s, retry
    # it, wait at most 5 minutes for the dpkg lock, and try the whole step twice, each at most 15 minutes
    apt_opts=(-o Acquire::Retries=5 -o Acquire::http::Timeout=60 -o Acquire::https::Timeout=60 -o DPkg::Lock::Timeout=300)
    installed=0
    for attempt in 1 2; do
      # `update` fails as a whole when one source does not answer (device check HW-5f70e717 A3: a foreign
      # source without a Release file on the build computer), although the lists of all others are fresh:
      # the install decides, with the lists there are
      sudo -n timeout 900 apt-get "${apt_opts[@]}" update -qq \
        || echo "prep: apt-get update reported a problem (a package source that does not answer?) - installing with the lists there are"
      if sudo -n env DEBIAN_FRONTEND=noninteractive \
          timeout 900 apt-get "${apt_opts[@]}" install -y -qq --no-install-recommends "${missing[@]}"; then
        installed=1; break
      fi
      echo "prep: apt-get attempt $attempt failed or timed out"
    done
    [ "$installed" = 1 ] || problems+=("apt-get could not install: ${missing[*]}")
  else
    problems+=("packages missing and no passwordless sudo to install them: ${missing[*]} (install them once by hand: sudo apt-get install ${missing[*]})")
  fi
else
  echo "prep: all ${#} packages present"
fi

# 3. tools, firmware, KVM, sudo, disk
for c in qemu-system-x86_64 qemu-img mcopy mkfs.vfat mke2fs python3 gcc make git; do
  command -v "$c" >/dev/null 2>&1 || problems+=("command $c not found")
done
[ -x /usr/lib/rust-1.97/bin/cargo ] || problems+=("/usr/lib/rust-1.97/bin/cargo missing (packages rustc-1.97 cargo-1.97 rust-1.97-src)")
[ -f /usr/share/OVMF/OVMF_CODE_4M.fd ] || problems+=("UEFI firmware /usr/share/OVMF/OVMF_CODE_4M.fd missing (package ovmf)")
if [ ! -e /dev/kvm ]; then
  problems+=("/dev/kvm missing: no KVM on this machine (virtualisation off in the firmware, or module kvm_intel/kvm_amd not loaded)")
elif { [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; } && [ "$have_sudo" = 1 ] \
    && sudo -n setfacl -m "u:$(id -un):rw" /dev/kvm 2>/dev/null && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
  # the runner service started before its user joined group kvm (or never did): a file ACL for this user
  # takes effect at once; it lasts until the next reboot, the lasting fix is the group (see the message below)
  echo "prep: /dev/kvm opened for $(id -un) with an ACL (lasting: sudo usermod -aG kvm $(id -un), restart the runner)"
elif [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
  problems+=("/dev/kvm not readable and writable for $(id -un): sudo usermod -aG kvm $(id -un), then restart the runner service")
fi
if [ "${NEED_SUDO:-0}" = 1 ] && [ "$have_sudo" = 0 ]; then
  problems+=("no passwordless sudo for $(id -un): the Linux area (mmdebstrap) and the LUKS test (cryptsetup) run with sudo -n")
fi
free_gb=$(df -Pk "$ws" | awk 'NR == 2 {print int($4 / 1048576)}')
[ "${free_gb:-0}" -ge 25 ] || problems+=("only ${free_gb:-0} GiB free under $ws (the images and builds need about 25)")

if [ "${#problems[@]}" -gt 0 ]; then
  for p in "${problems[@]}"; do echo "::error::runner: $p"; done
  exit 1
fi
echo "prep: ok - KVM usable, $(nproc) processors, ${free_gb} GiB free, build directories ${used_gb:-0} GiB"
