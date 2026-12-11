#!/usr/bin/env bash
# Puts the Ultar TV image next to Android on the MXQ box (docs/integration/tv-box-rk3128.md), over adb with root
# on the box (Android's /system/xbin/su: `su 0 <cmd>`):
#   /data/ultar-tv/system.img          the system image from tools/release/build-tvbox.sh
#   /data/ultar-tv/recovery-backup.img the box's recovery partition before the first install (kept, never overwritten)
#   recovery partition (mmcblk0p7)     out/tvbox/recovery-ultar.img
# Android keeps the normal start; `tvbox-install.sh --start` (adb reboot recovery) starts Ultar once.
# --restore writes the saved recovery partition back. ADB_SERIAL selects the box when several are attached.
set -euo pipefail
cd "$(dirname "$0")/../.."
W=out/tvbox
ADB=(adb ${ADB_SERIAL:+-s "$ADB_SERIAL"})
fail() { echo "TVBOX-INSTALL: FEHLER ($*)"; exit 1; }
REC=/dev/block/mmcblk0p7
sh_root() { "${ADB[@]}" shell "su 0 sh -c '$1'"; }
[ "$("${ADB[@]}" shell su 0 id -u | tr -d '\r')" = 0 ] || fail "no root through su on the box"
# the recovery partition must be the box's (name, size of the ZQ01F layout: 0x10000 sectors)
[ "$("${ADB[@]}" shell readlink /dev/block/platform/1021c000.rksdmmc/by-name/recovery | tr -d '\r')" = "$REC" ] \
  || fail "recovery is not $REC on this box"
case "${1:-}" in
  --restore)
    sh_root "test -s /data/ultar-tv/recovery-backup.img && dd if=/data/ultar-tv/recovery-backup.img of=$REC bs=1M && sync" \
      || fail "restore"
    echo "TVBOX-INSTALL: Recovery wiederhergestellt"; exit 0 ;;
  --start) "${ADB[@]}" reboot recovery; exit 0 ;;
esac
for f in ultar-system.img recovery-ultar.img; do [ -s "$W/$f" ] || fail "missing $W/$f (build-tvbox.sh)"; done
"${ADB[@]}" push "$W/ultar-system.img" /data/local/tmp/ultar-system.img >/dev/null
"${ADB[@]}" push "$W/recovery-ultar.img" /data/local/tmp/recovery-ultar.img >/dev/null
sh_root "mkdir -p /data/ultar-tv/data && \
  { test -s /data/ultar-tv/recovery-backup.img || dd if=$REC of=/data/ultar-tv/recovery-backup.img bs=1M; } && \
  mv /data/local/tmp/ultar-system.img /data/ultar-tv/system.img && \
  dd if=/data/local/tmp/recovery-ultar.img of=$REC bs=1M && rm /data/local/tmp/recovery-ultar.img && sync" \
  || fail "install"
echo "TVBOX-INSTALL: ALLES OK (Start: $0 --start; Android wieder: Box aus- und einschalten)"
