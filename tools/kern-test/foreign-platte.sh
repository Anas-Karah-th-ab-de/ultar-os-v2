#!/usr/bin/env bash
# The data disk of a run in QEMU with the Linux area on it (foreign-app-kern.sh, apps-funktion.sh part "fremd"):
#   foreign-platte.sh <disk.img> <folder on the disk> <area> [file for the disk's root]
# <folder>/linux is a copy of <area>/linux with its owners; with AREA_TAR=<dir> what <dir>/linux.tar holds (vorbau.sh
# fremdbereich). OVERLAY=<dir>: files laid over the copy.
# The area's files belong to root (make-linux-runtime.sh builds it with mmdebstrap as root): the copy runs through
# `sudo -n` when the caller is not root (CI runner).
set -euo pipefail
cd "$(dirname "$0")/../.."
disk=$1 folder=$2 area=$3 file=${4:-}
AS_ROOT=()
[ "$(id -u)" = 0 ] || AS_ROOT=(sudo -n)
W=$(mktemp -d "$disk.XXXXXX"); trap '"${AS_ROOT[@]}" rm -rf "$W"' EXIT
mkdir -p "$W/data/$folder"
if [ -n "${AREA_TAR:-}" ]; then "${AS_ROOT[@]}" tar -C "$W/data/$folder" --numeric-owner -xpf "$AREA_TAR/linux.tar"
else "${AS_ROOT[@]}" cp -a "$area/linux" "$W/data/$folder/linux"; fi
[ -z "${OVERLAY:-}" ] || "${AS_ROOT[@]}" cp -a --no-preserve=ownership "$OVERLAY/." "$W/data/$folder/linux/"
[ -z "$file" ] || cp "$file" "$W/data/"
# as on a device, the service's area and the package belong to root: the service runs as root without
# FILE_ADMIN (no DAC override), so a directory owned by the runner's user would refuse its inbox (EACCES)
"${AS_ROOT[@]}" chown -R -h --from="$(id -u)" 0:0 "$W/data"
size=$(( $("${AS_ROOT[@]}" du -sm "$W/data" | cut -f1) * 3 / 2 + 512 ))
# every block group initialised (no uninit_bg/metadata_csum): the kernel's allocator takes free blocks
# from initialised groups only, and `-d` fills the first ones
"${AS_ROOT[@]}" mke2fs -q -t ext4 -O ^metadata_csum,^uninit_bg -m 0 -E root_owner=0:0 -d "$W/data" "$W/data.ext4" "${size}M"
"${AS_ROOT[@]}" rm -rf "$W/data"
python3 tools/kern-test/gptimg.py "$disk" "ultar-data:linux:$W/data.ext4"
