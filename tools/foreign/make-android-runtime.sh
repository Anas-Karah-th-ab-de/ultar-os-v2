#!/bin/sh
# The component "Android apps" of the Linux area (docs/archiv/integration/ultar-foreign.md,
# docs/archiv/FREMD-APPS.md stage P5): Android Translation Layer (ATL) with its runtime – ART
# (art_standalone, with wolfSSL-JNI), the bionic shim linker (bionic_translation), wolfSSL
# and OpenSL ES – built from pinned sources in a build tree of its own (never in the area),
# packaged as ultar-android-runtime_<version>_<arch>.deb and installed into a copy of the
# Linux area.
#
#   tools/foreign/make-android-runtime.sh AREA [OUT]   (as root, on a Linux build machine)
#
#   AREA   the Linux area (OUT/linux of tools/foreign/make-linux-runtime.sh)
#   OUT    default ./out/foreign-android
#
# Environment:
#   JOBS            parallel build jobs (default: number of processors)
#   SRC             source checkouts (default OUT/src; fetched at the pinned commits)
#   ULTAR_PKG_KEY   with it OUT also gets the signed component
#                   foreign.android-runtime-<version>-<arch>.uap (ultar-pkg, kind "data") and
#                   „Android-Apps“ for the Ultar Store, locally signed: the area with the runtime
#                   as the two files foreign.linux-runtime-<area version>-android-<arch>.uap/.tar.gz
#   UPKG_SIGN       upkg-sign program (as in make-linux-runtime.sh)
#
# Output (OUT):
#   ultar-android-runtime_<version>_amd64.deb   ATL and its runtime, depending on the area's
#                                               Ubuntu libraries
#   linux/                                      the Linux area with the component installed
#   linux-android-<version>-amd64.ext4 (+.sha256)
#   SOURCES                                     what was built (repositories, commits, licences)
#   component/                                  „Android-Apps“ UNSIGNED for the Ultar Store
#                                               (tools/foreign/write-component.sh; pack it with
#                                               tools/release/pack-upload.sh components OUT/component,
#                                               the release server signs it). Only from an area
#                                               with Wine (COMPONENTS=windows) and never from a
#                                               test area (TEST_EXTRA/TEST_PACKAGE: none is written)
#
# What the component never has: Google services, real device identities (ATL answers
# fixed, neutral values), location or WebView (the start program leaves ATL's switches for
# them off; the microphone is the person's decision and the sound server's, see ultar-apk-run). Native code of the apps lies read-only in the area
# (/opt/ultar-android/apps/<package>/lib, put there by ultar-foreign), never in the app's
# writable data.
#
# Never on the VPS.
set -eu

fail() { echo "make-android-runtime: $*" >&2; exit 1; }
# A TMPDIR of the caller is no folder inside the trees: configure stops there ("cannot guess build type"), package scripts, too
chroot() { env -u TMPDIR chroot "$@"; }
[ "$(id -u)" = 0 ] || fail "run as root"
[ "$(uname -s)" = Linux ] || fail "Linux only"
case " $(hostname -I 2>/dev/null) " in *" 194.62.29.64 "*) fail "not on the VPS" ;; esac
command -v mmdebstrap >/dev/null || fail "mmdebstrap missing"
# built for the machine it is built on: amd64 (PCs) or arm64 (the phone; build on an arm64 machine –
# the build tree runs its own compilers). The arm64 build has not been run yet.
ARCH=$(dpkg --print-architecture)
case "$ARCH" in
  amd64) TRIPLET=x86_64-linux-gnu; PKG_ARCH=x86_64; LD_WORD=x86-64; ISA=x86_64 ;;
  arm64) TRIPLET=aarch64-linux-gnu; PKG_ARCH=aarch64; LD_WORD=AArch64; ISA=arm64 ;;
  *) fail "amd64 or arm64 (this machine: $ARCH)" ;;
esac

AREA=$(cd "${1:?the Linux area (OUT/linux of make-linux-runtime.sh)}" && pwd)
[ -f "$AREA/etc/ultar-runtime" ] || fail "$AREA is no Linux area"
OUT=${2:-out/foreign-android}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
SRC=${SRC:-$OUT/src}
JOBS=${JOBS:-$(nproc)}
SUITE=$(sed -n 's/^suite=//p' "$AREA/etc/ultar-runtime")
MIRROR=${MIRROR:-http://archive.ubuntu.com/ubuntu}

# --- pinned sources (reproducible) ----------------------------------------------------------
GL=https://gitlab.com/android_translation_layer
SOURCES="
android_translation_layer $GL/android_translation_layer.git b87f0455fda749b8138eba52dee45e0105861656 GPL-3.0-or-later
art_standalone $GL/art_standalone.git 381138f574985b593eaaa64ad5660cfc4040d4b4 Apache-2.0/GPL-2.0-with-classpath-exception
bionic_translation $GL/bionic_translation.git 6253dec7f24a57a94039a088cb436d880e92e3be Apache-2.0/BSD
libopensles-standalone $GL/libopensles-standalone.git c6982620c7dadeb90220b23c575b25eeffda765f Apache-2.0
wolfssl https://github.com/wolfSSL/wolfssl.git v5.8.2-stable GPL-3.0-or-later
"
# Ultar's additions to ATL (permissions asked in the system dialog, notifications through the
# system, the app's name in its window): tools/foreign/android-ultar, applied to the copy that is
# built; and the code every app needs, compiled here (boot-image.sh). Part of the pin
ULTAR_ADD=$(cd "$(dirname "$0")" && pwd)/android-ultar
[ -f "$ULTAR_ADD/apply.py" ] && [ -f "$ULTAR_ADD/UltarSystem.java" ] && [ -f "$ULTAR_ADD/UltarDevices.java" ] \
  && [ -f "$ULTAR_ADD/boot-image.sh" ] || fail "no $ULTAR_ADD"
# Where ART puts the core libraries' code: at a random place between 128 and 256 MiB, and right behind it 64 MiB of its
# heap. Its usual place around 0x60000000 belongs to the kernel on Ultar, and ART then ran without that code (OFFEN-PLAN
# 2.23); up to 0x50000000 is the programs' own, and above this the rest of the heap still fits in one piece. The upper end
# may be twice the lower one at most: ART takes a longer way down for a way up and crashes (image_space.cc, RelocateImage)
IMAGE_AT="LIBART_IMG_HOST_BASE_ADDRESS=0xc000000 LIBART_IMG_HOST_MIN_BASE_ADDRESS_DELTA=-0x4000000 LIBART_IMG_HOST_MAX_BASE_ADDRESS_DELTA=0x4000000"
additions() { echo "$IMAGE_AT"; cat "$ULTAR_ADD/apply.py" "$ULTAR_ADD"/*.java "$ULTAR_ADD/boot-image.sh"; }
PIN=$({ echo "$SOURCES"; additions; } | sha256sum | cut -c1-8)
VERSION=0.$(date -u +%Y%m%d).$PIN

fetch() { # name url commit
  dir="$SRC/$1"
  if [ ! -d "$dir/.git" ]; then
    n=0
    case "$3" in
      *[!0-9a-f]*) set -- "$1" "$2" "$3" --depth=1 --branch="$3" ;; # a tag: only it
      *) set -- "$1" "$2" "$3" ;;
    esac
    until git clone -q ${4:-} ${5:-} "$2" "$dir"; do
      n=$((n + 1)); [ $n -lt 4 ] || fail "clone $2"; rm -rf "$dir"; sleep 10
    done
  fi
  git -C "$dir" checkout -q "$3" 2>/dev/null || { git -C "$dir" fetch -q --tags origin && git -C "$dir" checkout -q "$3"; } || fail "$1 at $3"
}
mkdir -p "$SRC"
echo "$SOURCES" | while read -r name url commit licence; do
  [ -n "$name" ] || continue
  fetch "$name" "$url" "$commit"
done
{
  echo "# ultar-android-runtime $VERSION – built $(date -u +%Y-%m-%dT%H:%M:%SZ) on Ubuntu $SUITE"
  echo "$SOURCES" | while read -r name url commit licence; do
    if [ -n "$name" ]; then echo "$name $url $(git -C "$SRC/$name" rev-parse HEAD) $licence"; fi
  done
  echo "ultar-additions tools/foreign/android-ultar $(additions | sha256sum | cut -c1-16) GPL-3.0-or-later"
} >"$OUT/SOURCES"

# --- the build tree (its own Ubuntu, the same release as the area) ---------------------------
BUILD="$OUT/build"
BUILD_DEPS="apt,build-essential,meson,ninja-build,pkg-config,git,ca-certificates,autoconf,automake,libtool,python3,python-is-python3,default-jdk-headless,zip,unzip,file,libasm-java,libgetopt-java,libegl-dev,libgl-dev,libbsd-dev,libunwind-dev,libelf-dev,valgrind,libicu-dev,libssl-dev,libexpat1-dev,liblz4-dev,liblzma-dev,libcap-dev,zlib1g-dev,libasound2-dev,libavcodec-dev,libswscale-dev,libdrm-dev,libglib2.0-dev,libgtk-4-dev,libgudev-1.0-dev,libopenxr-dev,libportal-dev,libsqlite3-dev,libwebkitgtk-6.0-dev,libsecret-1-dev,libspeechd-dev,libvulkan-dev,libwayland-dev,wayland-protocols,libfontconfig-dev,libsdl2-dev,libsndfile1-dev,binutils"
# a tree without apt (an earlier list) is made again
[ -x "$BUILD/usr/bin/apt-get" ] || rm -f "$BUILD/.ready"
if [ ! -f "$BUILD/.ready" ]; then
  rm -rf "$BUILD"
  mmdebstrap --mode=root --variant=minbase --arch="$ARCH" --components=main,universe \
    --include="$BUILD_DEPS" --aptopt='APT::Install-Recommends "false"' \
    "$SUITE" "$BUILD" "deb $MIRROR $SUITE main universe" "deb $MIRROR $SUITE-updates main universe" \
    || fail "build tree"
  touch "$BUILD/.ready"
fi
# a build tree of an earlier version of this list gets what is missing
cp -L /etc/resolv.conf "$BUILD/etc/resolv.conf" 2>/dev/null || true
mount -t proc proc "$BUILD/proc"
mount --bind /dev "$BUILD/dev"
set +e
(
  set -e
  chroot "$BUILD" apt-get update -q
  # shellcheck disable=SC2046 # one word per package
  chroot "$BUILD" apt-get install -y -q --no-install-recommends $(echo "$BUILD_DEPS" | tr , ' ')
) >"$OUT/deps.log" 2>&1
deps=$?
set -e
umount "$BUILD/dev" "$BUILD/proc"
[ "$deps" = 0 ] || { tail -20 "$OUT/deps.log"; fail "build dependencies (log: $OUT/deps.log)"; }
if [ "$(cat "$BUILD/.built" 2>/dev/null)" = "$PIN" ] && [ -x "$BUILD/stage/usr/bin/android-translation-layer" ]; then
  echo "make-android-runtime: the same sources were built already ($BUILD/stage)"
else
rm -rf "$BUILD/src" "$BUILD/stage" "$BUILD/.built"
cp -a "$SRC" "$BUILD/src"
python3 "$ULTAR_ADD/apply.py" "$BUILD/src/android_translation_layer" "$BUILD/src/art_standalone" || fail "Ultar additions to ATL and ART"
cp "$ULTAR_ADD/boot-image.sh" "$BUILD/src/boot-image.sh"
cat >"$BUILD/src/build-inside.sh" <<'INSIDE'
#!/bin/sh
# Runs in the build tree: builds and installs everything into / and lists what came new.
set -eux
# The caller's JAVA_HOME (sudo -E on a GitHub runner: temurin, not in this tree) made meson's jni
# dependency point at missing headers: "jni.h: No such file or directory" in libandroid (DEMO-1, 20.12.2026).
unset JAVA_HOME JDK_HOME
J=$1
LIB=lib/$2   # the machine's library directory (x86_64-linux-gnu, aarch64-linux-gnu)
IMAGE_AT=$5
touch /.stamp
sleep 1
cd /src/wolfssl
autoreconf -i >/dev/null 2>&1
# the configuration of ATL's doc/Build.md (art_standalone builds wolfSSL-JNI against it)
./configure --prefix=/usr --libdir=/usr/$LIB --enable-shared --disable-static \
  --disable-opensslall --disable-opensslextra --enable-aescbc-length-checks --enable-curve25519 \
  --enable-ed25519 --enable-ed25519-stream --enable-oldtls --enable-base64encode --enable-tlsx \
  --enable-scrypt --disable-examples --enable-crl --enable-jni --enable-sessioncerts >/dev/null
make -j"$J" >/dev/null
make install >/dev/null
for p in bionic_translation libopensles-standalone; do
  cd /src/$p
  rm -rf builddir
  meson setup builddir --prefix=/usr --libdir=$LIB --buildtype=release
  meson compile -C builddir -j "$J" >/dev/null
  meson install -C builddir >/dev/null
done
cd /src/art_standalone
# shellcheck disable=SC2086 # one word per variable
make -j"$J" ____PREFIX=/usr ____LIBDIR=$LIB $IMAGE_AT >/tmp/art-build.log 2>&1 || { tail -40 /tmp/art-build.log; exit 1; }
# shellcheck disable=SC2086
make ____PREFIX=/usr ____LIBDIR=$LIB $IMAGE_AT install >/dev/null
ldconfig
cd /src/android_translation_layer
rm -rf builddir
meson setup builddir --prefix=/usr --libdir=$LIB --buildtype=release \
  -Dasm_jar_path=/usr/share/java/asm.jar -Dasm_tree_jar_path=/usr/share/java/asm-tree.jar \
  -Dgetopt_jar_path=/usr/share/java/gnu-getopt.jar
meson compile -C builddir -j "$J" >/tmp/atl-build.log 2>&1 || { tail -40 /tmp/atl-build.log; exit 1; }
meson install -C builddir >/dev/null
ldconfig
sh /src/boot-image.sh "/usr/$LIB" "$4"
# everything installed since the stamp (by creation time: installers keep the sources'
# modification times), without development files
mkdir -p /stage
find /usr /etc -xdev -cnewer /.stamp \( -type f -o -type l \) \
  ! -path '*/include/*' ! -name '*.a' ! -name '*.la' ! -path '*/pkgconfig/*' \
  ! -path '/etc/ld.so.cache' ! -path '/usr/share/doc/*' ! -path '/usr/share/man/*' \
  ! -path '*/__pycache__/*' \
  | while read -r f; do mkdir -p "/stage$(dirname "$f")"; cp -a "$f" "/stage$f"; done
# the Ubuntu packages the built programs need (their NEEDED libraries)
find /stage -type f | while read -r f; do
  file -b "$f" | grep -q '^ELF' || continue
  readelf -d "$f" 2>/dev/null | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'
done | sort -u | while read -r so; do
  [ -n "$(find /stage -name "$so" -print -quit)" ] && continue
  path=$(ldconfig -p | awk -v s="$so" -v w="$3" '$1 == s && index($0, w) {print $NF; exit}')
  [ -n "$path" ] || { echo "unresolved: $so" >&2; continue; }
  { dpkg -S "$path" 2>/dev/null || dpkg -S "$(readlink -f "$path")" 2>/dev/null; } \
    | grep -v '^diversion' | head -1 | cut -d: -f1 | cut -d, -f1
done | sort -u >/stage.depends
INSIDE
mount -t proc proc "$BUILD/proc"
mount --bind /dev "$BUILD/dev"
set +e
chroot "$BUILD" sh /src/build-inside.sh "$JOBS" "$TRIPLET" "$LD_WORD" "$ISA" "$IMAGE_AT" >"$OUT/build.log" 2>&1
built=$?
set -e
umount "$BUILD/dev" "$BUILD/proc"
[ "$built" = 0 ] || { tail -60 "$OUT/build.log"; fail "build failed (log: $OUT/build.log)"; }
[ -x "$BUILD/stage/usr/bin/android-translation-layer" ] || fail "no android-translation-layer built"
echo "$PIN" >"$BUILD/.built"
fi

# --- the package ------------------------------------------------------------------------------
P="$OUT/pkg"
rm -rf "$P"
cp -a "$BUILD/stage" "$P"
mkdir -p "$P/DEBIAN" "$P/opt/ultar-android/bin" "$P/opt/ultar-android/apps"
cat >"$P/opt/ultar-android/bin/ultar-apk-run" <<'RUN'
#!/bin/sh
# Starts an Android app of the Ultar Linux area in its cell (docs/archiv/integration/ultar-foreign.md):
#   ultar-apk-run <package> <activity>      (the launcher's manifest of the app gives both)
# The APK and its native libraries lie read-only in /opt/ultar-android/apps/<package>; the
# app's data (Android's /data/data and "sdcard") is $HOME/android, writable and not executable.
set -eu
pkg=${1:-}
act=${2:-}
case "$pkg" in "" | *[!A-Za-z0-9_.]*) echo "ultar-apk-run: bad package name" >&2; exit 2 ;; esac
case "$act" in "" | *[!A-Za-z0-9_/\$]*) echo "ultar-apk-run: bad activity" >&2; exit 2 ;; esac
app=/opt/ultar-android/apps/$pkg
[ -f "$app/base.apk" ] || { echo "ultar-apk-run: $pkg is not installed" >&2; exit 3; }
: "${HOME:?}"
export ANDROID_APP_DATA_DIR="$HOME/android"
data="$ANDROID_APP_DATA_DIR/base.apk_"
mkdir -p "$data"
# native code never in the writable data: the read-only copy of the area
if [ ! -L "$data/lib" ] || [ "$(readlink "$data/lib")" != "$app/lib" ]; then
  rm -rf "$data/lib"
  ln -s "$app/lib" "$data/lib"
fi
export ATL_SKIP_NATIVES_EXTRACTION=1
export ANDROID_DATA="$ANDROID_APP_DATA_DIR/art"
# ART looks for code of the app in <cache>/art/<processor>. It makes only the last two folders of that itself, and where
# there is none it ends at the app's first line (signal 11, the name of no file): the cache of an app begins empty.
case "$(uname -m)" in aarch64) isa=arm64 ;; *) isa=x86_64 ;; esac
mkdir -p "$ANDROID_DATA/dalvik-cache" "${XDG_CACHE_HOME:-$HOME/.cache}/art/$isa"
# Nothing is compiled when an app starts. What all of them need lies compiled in the component (boot-image.sh); of the
# app itself ART would make code at every start and could not use it: its data is not executable. Without a compiler it
# interprets the app and compiles in memory what runs often (OFFEN-PLAN 2.23).
set -- -X -Xcompiler:/usr/bin/false
# the language of the device (LANG as the launcher sets it, de_DE.UTF-8); without this every app spoke English
lang=${LANG:-}
lang=${lang%%[.@]*}
case "$lang" in
  "" | C | POSIX | *[!A-Za-z_]*) ;;
  *) set -- "$@" -X "-Duser.locale=$(echo "$lang" | tr _ -)" ;;
esac
# location and WebView stay off: Android apps cannot reach these on this version (the service
# answers "unavailable"; docs/archiv/integration/ultar-foreign.md)
unset ATL_UGLY_ENABLE_LOCATION ATL_UGLY_ENABLE_WEBVIEW JDWP_LISTEN
# the microphone: ATL's recording is switched on, and that decides nothing. Whether the app holds
# RECORD_AUDIO is the person's answer (the system's lines below), and the recording goes through the
# area's ALSA device to the sound server, which lets exactly the allowed app record – any other
# hears silence.
export ATL_UGLY_ENABLE_MICROPHONE=1
# as on a phone: what the speaker plays is taken out of what the microphone records
export ULTAR_MIC_ECHO=1
# permissions and notifications go to the system as lines the launcher passes on
export ULTAR_ANDROID_LINES=1
# on the Ultar kernel the room below 2 GiB is small on a machine with less than 4 GiB of memory, and ART keeps its
# heap there (twice its size, plus 64 MiB that never move): capped (docs/archiv/integration/ultar-foreign.md). With 4 GiB
# or more (/proc/ultar_low_mb) the usual 256 MiB fit.
case "$(uname -r 2>/dev/null)" in
  *ultar-kern*)
    room=$(cat /proc/ultar_low_mb 2>/dev/null || echo 0)
    case "$room" in "" | *[!0-9]*) room=0 ;; esac
    if [ "$room" -ge 1024 ]; then heap=-Xmx256m; else heap=-Xmx64m; fi
    # in the app's log: what an app that ran out of memory had (the person is told by the system)
    echo "ultar-apk-run: heap ${heap#-Xmx}, room below 2 GiB: $room MiB" >&2
    set -- "$@" -X "$heap" ;;
esac
exec /usr/bin/android-translation-layer "$@" "$app/base.apk" -l "$act"
RUN
chmod 0755 "$P/opt/ultar-android/bin/ultar-apk-run"
depends=$(grep -v '^$' "$BUILD/stage.depends" | grep -v -- '-dev$' | paste -sd, | sed 's/,/, /g')
[ -n "$depends" ] || fail "no dependencies found"
size_kb=$(du -sk "$P" | cut -f1)
cat >"$P/DEBIAN/control" <<CONTROL
Package: ultar-android-runtime
Version: $VERSION
Architecture: $ARCH
Maintainer: KM Code Craft <info@code-craft.tech>
Installed-Size: $size_kb
Depends: $depends
Description: Android apps for the Ultar Linux area (Android Translation Layer)
 ATL, ART (art_standalone), bionic_translation, wolfSSL (JNI) and OpenSL ES, built from
 the pinned sources in /opt/ultar-android/SOURCES, plus ultar-apk-run. No Google
 services; neutral device values; location and WebView off; microphone only as the person allows.
CONTROL
cp "$OUT/SOURCES" "$P/opt/ultar-android/SOURCES"
find "$P" -perm /6000 -type f -exec chmod ug-s {} +
DEB="$OUT/ultar-android-runtime_${VERSION}_${ARCH}.deb"
rm -f "$OUT"/ultar-android-runtime_*.deb
dpkg-deb --root-owner-group -Zxz --build "$P" "$DEB" >/dev/null

# --- the area with the component --------------------------------------------------------------
TREE="$OUT/linux"
rm -rf "$TREE"
cp -a "$AREA" "$TREE"
cp "$DEB" "$TREE/tmp/ultar-android-runtime.deb"
mount -t proc proc "$TREE/proc"
mount --bind /dev "$TREE/dev"
set +e
(
  set -e
  chroot "$TREE" apt-get update -q
  chroot "$TREE" apt-get install -y -q --no-install-recommends /tmp/ultar-android-runtime.deb
) >"$OUT/install.log" 2>&1
installed=$?
set -e
umount "$TREE/dev" "$TREE/proc"
[ -z "$(ls -A "$TREE/dev")" ] || fail "device nodes left in the area"
[ "$installed" = 0 ] || { tail -30 "$OUT/install.log"; fail "installing into the area"; }
rm -rf "$TREE"/tmp/* "$TREE"/var/lib/apt/lists/* "$TREE"/var/cache/apt/*.bin "$TREE"/var/cache/apt/archives/*.deb
mkdir -p "$TREE/var/lib/apt/lists/partial"
find "$TREE" -xdev -perm /6000 -type f -exec chmod ug-s {} +
[ -z "$(find "$TREE" -xdev -perm /6000 -type f | head -1)" ] || fail "set-id programs in the area"
missing=$(chroot "$TREE" sh -c 'T=$1; for f in /usr/bin/android-translation-layer /usr/bin/dalvikvm /usr/lib/$T/libbionic_translation*.so* /usr/lib/$T/java/dex/art/natives/*.so /usr/lib/$T/libwolfssl.so*; do [ -e "$f" ] && LD_LIBRARY_PATH=/usr/lib/$T/art ldd "$f" 2>&1 | grep "not found"; done' sh "$TRIPLET" || true)
# (ART's own libraries lie in lib/…/art: the programs find them by their run path, the JNI
# libraries in natives/ get them from the loaded ART)
[ -z "$missing" ] || fail "libraries missing in the area: $missing"
[ -x "$TREE/opt/ultar-android/bin/ultar-apk-run" ] || fail "no start program"
printf 'android=%s\n' "$VERSION" >>"$TREE/etc/ultar-runtime"
# The app users (the launcher's range 20000-49999, rootfs/etc/ultar/services/compositor.toml):
# ART's libcore asks for the user's name and home at its start and stops without them.
if ! grep -q '^app20000:' "$TREE/etc/passwd"; then
  seq 20000 49999 | awk '{ printf "app%d:x:%d:%d:Ultar app:/data:/usr/sbin/nologin\n", $1, $1, $1 }' >>"$TREE/etc/passwd"
fi

# ATL decodes pictures with GTK (gdk-pixbuf → glycin), whose loaders start through bwrap: the Linux
# area's own stand-in (package bubblewrap from tools/foreign/bwrap-shim.c) runs them in the app's cell.
grep -qs 'bwrap (Ultar cell)' "$TREE/usr/bin/bwrap" \
  || fail "the Linux area has no bwrap stand-in (build it with tools/foreign/make-linux-runtime.sh)"

# --- self-test: ART runs a program of its own in the area (also used on the Ultar kernel), and with
# the code the component brings instead of making its own ("ultar-art-image component") --------
H="$BUILD/hello"
rm -rf "$H"; mkdir -p "$H"
cat >"$H/Hello.java" <<'JAVA'
import java.io.BufferedReader;
import java.io.File;
import java.io.FileReader;
public class Hello {
  // Whether ART made an image itself: it lies in the cache in its home, beside the code of this program
  static boolean made(File at) {
    File[] in = at.listFiles();
    if (in == null) return at.getName().endsWith(".art");
    for (File f : in)
      if (made(f)) return true;
    return false;
  }

  public static void main(String[] args) throws Exception {
    System.out.println("ultar-art-ok " + (6 * 7));
    // The image's code lies below 2 GiB, as nothing else that is executable and private; its name stands in maps on Linux
    // only
    String image = "none";
    try (BufferedReader maps = new BufferedReader(new FileReader("/proc/self/maps"))) {
      for (String l = maps.readLine(); l != null; l = maps.readLine())
        if (l.contains(" r-xp ") && Long.parseLong(l.substring(0, l.indexOf('-')), 16) < 1L << 31) image = "component";
    }
    if (made(new File(System.getenv("HOME") + "/.cache/art"))) image = "own";
    System.out.println("ultar-art-image " + image);
  }
}
JAVA
mount -t proc proc "$BUILD/proc"
chroot "$BUILD" sh -c 'cd /hello && javac --release 8 Hello.java 2>/dev/null && dx --dex --output=hello.dex Hello.class' >"$OUT/selftest.log" 2>&1 || true
umount "$BUILD/proc"
rm -f "$OUT/hello.dex"
if [ -f "$H/hello.dex" ]; then
  cp "$H/hello.dex" "$OUT/hello.dex"
  mkdir -p "$TREE/tmp/art/dalvik-cache"
  cp "$H/hello.dex" "$TREE/tmp/art/hello.dex"
  mount -t proc proc "$TREE/proc"
  mount --bind /dev "$TREE/dev"
  chroot "$TREE" env HOME=/tmp/art ANDROID_DATA=/tmp/art /usr/bin/dalvikvm -cp /tmp/art/hello.dex Hello >>"$OUT/selftest.log" 2>&1 || true
  umount "$TREE/dev" "$TREE/proc"
  rm -rf "$TREE/tmp/art"
fi
# A red self-test (or one that could not be built) stops here, before the image, the component
# „Android-Apps“ and any signature (OFFEN-PLAN 2.18, the owner's decision of 21.12.2026; before,
# run 50640540844 said "ART self-test: FAILED" and packed anyway). tools/foreign/test-art-selftest.sh
selftest=$(sh "$(dirname "$0")/art-selftest.sh" "$OUT/selftest.log" "$OUT/hello.dex") \
  || fail "ART self-test: $selftest – nothing packed"
echo "make-android-runtime: ART self-test: $selftest"

IMAGE="$OUT/linux-android-$VERSION-$ARCH.ext4"
size_mb=$(du -sm "$TREE" | cut -f1)
size_mb=$((size_mb + size_mb / 4 + 64))
rm -f "$OUT"/linux-android-*.ext4 "$OUT"/linux-android-*.ext4.sha256
mke2fs -q -t ext4 -L ultar-linux -m 0 -E root_owner=0:0 -d "$TREE" "$IMAGE" "${size_mb}M"
(cd "$OUT" && sha256sum "$(basename "$IMAGE")" >"$(basename "$IMAGE").sha256")

# „Android-Apps“ for the Ultar Store: the area with the runtime as the two-file component the
# service installs (docs/archiv/integration/ultar-foreign.md, „Der Linux-Bereich als Komponente“) – the
# same id and layout as make-linux-runtime.sh, its own file names, and `android = <version>` in the
# manifest (the service compares it with the area's etc/ultar-runtime). The area's own version and
# components stay what its build wrote. OUT/component is the unsigned form (for the portal).
rm -rf "$OUT/component" "$OUT/component-area"
STEM=
if [ -e "$TREE/etc/ultar-test-build" ]; then
  [ -z "${ULTAR_PKG_KEY:-}" ] || fail "ULTAR_PKG_KEY with a test area (TEST_EXTRA/TEST_PACKAGE): no component from test builds"
  echo "make-android-runtime: test area (TEST_EXTRA/TEST_PACKAGE): no component written"
elif ! grep -q '^components=.*windows' "$TREE/etc/ultar-runtime"; then
  echo "make-android-runtime: the area has no Wine: no component „Android-Apps“ written (its catalogue entry describes the area with Wine)"
else
  STEM=$(sh "$(dirname "$0")/write-component.sh" "$TREE" "$OUT/component" "Linux area with Android apps" "$OUT/SOURCES")
  echo "make-android-runtime: unsigned component $OUT/component ($STEM; pack: tools/release/pack-upload.sh components $OUT/component)"
fi

if [ -n "${ULTAR_PKG_KEY:-}" ]; then
  SIGN=${UPKG_SIGN:-$(command -v upkg-sign || true)}
  [ -n "$SIGN" ] || fail "ULTAR_PKG_KEY given but no upkg-sign"
  # the runtime alone as a package of its own (not offered by the Store)
  C="$OUT/runtime-package"
  rm -rf "$C"; mkdir -p "$C/payload"
  cp "$DEB" "$C/payload/ultar-android-runtime.deb"
  cp "$OUT/SOURCES" "$C/payload/SOURCES"
  (cd "$C/payload" && sha256sum ultar-android-runtime.deb >ultar-android-runtime.deb.sha256)
  cat >"$C/manifest.toml" <<MANIFEST
id = "foreign.android-runtime"
name = "Android apps for apps from other systems (Android Translation Layer)"
version = "$VERSION"
arch = "$PKG_ARCH"
kind = "data"
publisher = "KM Code Craft"
size = $(stat -c %s "$DEB")
MANIFEST
  "$SIGN" "$C/manifest.toml" "$C/payload" "$OUT/foreign.android-runtime-$VERSION-$ARCH.uap" "$ULTAR_PKG_KEY"

  rm -f "$OUT"/foreign.linux-runtime-*-android-$ARCH.tar.gz "$OUT"/foreign.linux-runtime-*-android-$ARCH.uap
  if [ -n "$STEM" ]; then
    ARCHIVE="$OUT/$STEM.tar.gz"
    ln "$OUT/component/$STEM.tar.gz" "$ARCHIVE" 2>/dev/null || cp "$OUT/component/$STEM.tar.gz" "$ARCHIVE"
    "$SIGN" "$OUT/component/manifest.toml" "$OUT/component/payload" "$OUT/$STEM.uap" "$ULTAR_PKG_KEY"
    echo "make-android-runtime: component $STEM.uap + $STEM.tar.gz ($(stat -c %s "$ARCHIVE") bytes)"
  fi
fi

echo "make-android-runtime: $(basename "$DEB") ($(du -h "$DEB" | cut -f1)), area $(du -sh "$TREE" | cut -f1)"
echo "make-android-runtime: depends: $depends"
echo "ANDROID-RUNTIME: OK"
