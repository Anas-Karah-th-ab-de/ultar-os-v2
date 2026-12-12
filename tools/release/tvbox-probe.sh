#!/bin/sh
# What the TV box offers for a fast picture: the graphics chip's kernel driver, the hardware video decoder and the
# display layers – read under the box's own Android (or in a shell of Ultar on it). Nothing is changed.
#
#   adb shell sh < tools/release/tvbox-probe.sh > tvbox-probe.txt
#
# The answers decide how Ultar uses the same kernel drivers Android uses (docs/integration/tv-box-rk3128.md,
# "Volle Engine und schnelles Bild"): which Mali user-space library fits the kernel driver, how the decoder is
# opened, and which layer of the display takes the video.
say() { echo; echo "== $*"; }
say "kernel"; uname -a; cat /proc/version 2>/dev/null
say "cpu"; grep -m1 -i 'hardware' /proc/cpuinfo; grep -m1 -i 'features' /proc/cpuinfo; grep -c '^processor' /proc/cpuinfo
say "memory"; grep -E 'MemTotal|MemFree|CmaTotal|CmaFree' /proc/meminfo
say "android"; for p in ro.build.version.release ro.build.version.sdk ro.board.platform ro.hardware ro.product.model ro.build.fingerprint; do echo "$p=$(getprop $p 2>/dev/null)"; done
say "device nodes"
for n in /dev/mali /dev/mali0 /dev/ump /dev/ion /dev/vpu_service /dev/vpu-service /dev/hevc_service /dev/hevc-service \
  /dev/rkvdec /dev/mpp_service /dev/rga /dev/fb0 /dev/fb1 /dev/fb2 /dev/fb3 /dev/graphics/fb0 /dev/graphics/fb1 \
  /dev/graphics/fb2 /dev/graphics/fb3 /dev/dri/card0 /dev/snd/pcmC0D0p /dev/video0; do
  [ -e "$n" ] && ls -l "$n"
done
say "mali kernel driver"
cat /sys/module/mali/version 2>/dev/null
cat /proc/mali/version 2>/dev/null
ls /sys/module 2>/dev/null | grep -i -E 'mali|ump|rga|vcodec|vpu|rk_fb|rockchip' | tr '\n' ' '; echo
ls -d /sys/devices/*.gpu /sys/devices/platform/*gpu* /sys/devices/*/*.gpu 2>/dev/null
dmesg 2>/dev/null | grep -i -E 'mali|ump[ :]' | head -12
say "video decoder"
ls -d /sys/devices/*vpu* /sys/devices/*hevc* /sys/devices/platform/*vpu* /sys/devices/platform/*hevc* /sys/devices/*/*vpu* 2>/dev/null
dmesg 2>/dev/null | grep -i -E 'vpu|vcodec|hevc|rkvdec' | head -12
say "display layers"
for f in /sys/class/graphics/fb*; do
  [ -d "$f" ] || continue
  echo "$f: name=$(cat $f/name 2>/dev/null) size=$(cat $f/virtual_size 2>/dev/null) bpp=$(cat $f/bits_per_pixel 2>/dev/null) mode=$(cat $f/mode 2>/dev/null)"
  for a in win_property disp_info map screen_info enable; do
    [ -r "$f/$a" ] && { echo "  $a:"; head -c 600 "$f/$a" 2>/dev/null | sed 's/^/    /'; echo; }
  done
done
say "kernel features"
if [ -r /proc/config.gz ]; then
  (zcat /proc/config.gz 2>/dev/null || gzip -dc /proc/config.gz) | grep -E '^CONFIG_(MALI|UMP|ION|ROCKCHIP_RGA|RK_VCODEC|ROCKCHIP_MPP|FB_ROCKCHIP|LCDC_RK|USER_NS|PID_NS|NET_NS|SECCOMP|CGROUPS|MEMCG|TMPFS|SHMEM|ASHMEM|ANDROID_BINDER|DEVTMPFS|EPOLL|EVENTFD|TIMERFD|SIGNALFD|INOTIFY|FHANDLE|FUTEX|SND_SOC_ROCKCHIP|HDMI|RK_HDMI)'
else
  echo "no /proc/config.gz"
fi
cat /proc/cgroups 2>/dev/null
# without /proc/config.gz: the line exists only in a kernel built with seccomp
grep -i '^Seccomp' /proc/self/status 2>/dev/null || echo "no Seccomp line in /proc/self/status"
say "android graphics and video libraries (they stay on the box; only their names and versions are read)"
for d in /system/lib/egl /vendor/lib/egl /system/vendor/lib/egl /system/lib/hw /vendor/lib/hw /system/vendor/lib/hw; do
  [ -d "$d" ] && { echo "$d:"; ls -l "$d" 2>/dev/null | grep -i -E 'mali|gles|egl|gralloc|hwcomposer' | sed 's/^/  /'; }
done
for l in libmpp.so libvpu.so librk_vpuapi.so libstagefrighthw.so librga.so libion.so libUMP.so libMali.so; do
  for d in /system/lib /vendor/lib /system/vendor/lib; do [ -e "$d/$l" ] && ls -l "$d/$l"; done
done
for l in /system/lib/egl/libGLES_mali.so /vendor/lib/egl/libGLES_mali.so /system/vendor/lib/egl/libGLES_mali.so /system/lib/libMali.so /vendor/lib/libMali.so; do
  [ -r "$l" ] && { echo "$l:"; grep -a -o -E 'r[0-9]+p[0-9]+-[0-9]+rel[0-9]+|API_VERSION[ =:]*[0-9]+' "$l" 2>/dev/null | sort -u | head -6 | sed 's/^/  /'; }
done
say "end"
