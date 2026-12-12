#!/usr/bin/env bash
# Mesa with the lima driver (Mali-400) and softpipe (the CPU path of WebKit still needs an EGL display) for the TV box, cross-built on an Ubuntu 24.04 host in about a
# minute – faster than the whole Buildroot runtime (tvbox-web) when the driver is being worked on. It runs on the
# box with the bundle's C library over Ultar's own driver (system/hal/ultar-hal-mali, docs/integration/mali-utgard.md).
#
#   tools/release/tvbox-mesa.sh <mesa-25.2.8.tar.xz> <out.tgz>
#
# Needs: arm-linux-gnueabihf-gcc/g++, patchelf, meson >= 1.4, ninja, python3-mako/yaml/packaging, bison, flex, glslang-tools,
# and libdrm-dev:armhf (multiarch). The archive holds libEGL, libGLESv2, libgbm, libgallium, gbm/dri_gbm.so and
# libdrm.so.2, stripped.
set -euo pipefail
src=${1:?mesa source archive}; out=${2:?output archive}
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
tar xf "$src" -C "$w"; cd "$w"/mesa-*
cat > cross.txt <<X
[binaries]
c = 'arm-linux-gnueabihf-gcc'
cpp = 'arm-linux-gnueabihf-g++'
ar = 'arm-linux-gnueabihf-ar'
strip = 'arm-linux-gnueabihf-strip'
pkg-config = 'pkg-config'
[properties]
pkg_config_libdir = '/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig'
[host_machine]
system = 'linux'
cpu_family = 'arm'
cpu = 'cortex-a7'
endian = 'little'
X
PKG_CONFIG_LIBDIR=/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig meson setup build --cross-file cross.txt \
  --prefix=/usr --libdir=lib -Dbuildtype=release -Dgallium-drivers=lima,softpipe -Dvulkan-drivers= -Dplatforms= -Degl=enabled \
  -Dgbm=enabled -Dglx=disabled -Dgles1=disabled -Dgles2=enabled -Dopengl=true -Dllvm=disabled -Dshared-llvm=disabled \
  -Dzstd=disabled -Dvalgrind=disabled -Dlibunwind=disabled -Dlmsensors=disabled -Dxmlconfig=disabled -Dexpat=disabled \
  -Dtools= -Dbuild-tests=false -Dgallium-va=disabled -Dgallium-vdpau=disabled -Dgallium-extra-hud=false \
  -Dgallium-rusticl=false >/dev/null
ninja -C build >/dev/null
DESTDIR="$w/inst" ninja -C build install >/dev/null
cd "$w/inst/usr/lib"
arm-linux-gnueabihf-strip libgallium-*.so libEGL.so.1.0.0 libGLESv2.so.2.0.0 libgbm.so.1.0.0 gbm/dri_gbm.so
# each library finds the others beside it (WebKit loads libEGL by name from the bundle's lib/)
for f in libEGL.so.1.0.0 libGLESv2.so.2.0.0 libgbm.so.1.0.0 libgallium-*.so; do patchelf --set-rpath '$ORIGIN' "$f"; done
patchelf --set-rpath '$ORIGIN/..' gbm/dri_gbm.so
cp -L /usr/lib/arm-linux-gnueabihf/libdrm.so.2 .
tar czf "$out" .
echo "$out: $(du -h "$out" | cut -f1)"
