#!/bin/sh
# The Linux area of the apps from other systems (docs/archiv/integration/ultar-foreign.md,
# docs/archiv/FREMD-APPS.md stage P2): a minimal Ubuntu tree whose programs run in the cells of
# profile app.foreign (read-only, nosuid, nodev as their root) and whose package manager
# runs only in ultar-foreign's installation cell.
#
#   tools/foreign/make-linux-runtime.sh [OUT]          (as root, on a Linux build machine)
#
# Environment:
#   SUITE          Ubuntu release (default resolute = 26.04; noble = 24.04 when resolute
#                  cannot be reached, with the reason printed)
#   ARCH           amd64 or arm64 (default: this machine's)
#   MIRROR         default archive.ubuntu.com (amd64) or ports.ubuntu.com (arm64)
#   TEST_PACKAGE   e.g. mousepad: its dependencies are installed into the area and the
#                  package itself is saved as OUT/<package>.deb (offline end-to-end test:
#                  the installation cell has no network until stage P0)
#   COMPONENTS     optional parts of the area, space-separated: "windows" adds Wine (Ubuntu's
#                  wine 10, 64 bit with WoW64 for 32-bit programs, the Wayland driver), its
#                  fonts and the app wrapper /usr/lib/ultar/wine/ultar-wine-app
#   TEST_EXTRA     tests only, never shipped: more packages (e.g. "xvfb x11-apps" for the
#                  Windows end to end's screenshot)
#   ULTAR_PKG_KEY  file with the hex private key: OUT also gets the locally signed component, two
#                  files: foreign.linux-runtime-<version>-<arch>.uap (ultar-pkg, kind "data",
#                  small: pins the archive) and foreign.linux-runtime-<version>-<arch>.tar.gz
#   UPKG_SIGN      upkg-sign program (default: target/release/upkg-sign, then PATH)
#
# Output (OUT, default ./out/foreign-linux):
#   linux/                       the tree (what ultar-foreign keeps at /data/ultar/foreign/linux)
#   linux-<version>-<arch>.ext4  the same as an ext4 image, and its .sha256
#   component/                   the UNSIGNED component for the Ultar Store (tools/foreign/write-component.sh:
#                                manifest, payload, archive, catalogue table) – packed for the portal with
#                                tools/release/pack-upload.sh components OUT/component; the release
#                                server signs it (docs/archiv/integration/portal-publish.md)
#   foreign.linux-runtime-*.uap  the signed component and its archive (*.tar.gz, with ULTAR_PKG_KEY)
#
# Test builds: with TEST_EXTRA or TEST_PACKAGE the area gets etc/ultar-test-build and NO component is
# written (with ULTAR_PKG_KEY the build fails): test packages must never reach a device.
#
# What the area has: apt/dpkg, GTK 3 and 4, the Qt 6 Wayland plugin and its way to the file chooser
# portal, Xwayland (the bridge starts one for a program that knows only X11), Mesa (llvmpipe),
# Noto fonts with Arabic, CA certificates, the locales ar/en/de with the words of GTK, ALSA devices that play and record
# through the Ultar sound server, PulseAudio as a per-app daemon on top of them and a replacement for
# xdg-utils (no bus in the cells: it says so and fails). What it never has: systemd, an SSH
# server, set-id programs (removed here and after every dpkg run, and the area is mounted
# nosuid everywhere anyway).
#
# Never on the VPS (it builds a whole distribution tree).
set -eu

fail() { echo "make-linux-runtime: $*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || fail "run as root (the tree's files belong to root)"
[ "$(uname -s)" = Linux ] || fail "Linux only"
case " $(hostname -I 2>/dev/null) " in
  *" 194.62.29.64 "*) fail "not on the VPS" ;;
esac
command -v mmdebstrap >/dev/null || fail "mmdebstrap missing (apt-get install mmdebstrap)"
command -v mke2fs >/dev/null || fail "mke2fs missing (e2fsprogs)"

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
OUT=${1:-out/foreign-linux}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
ARCH=${ARCH:-$(dpkg --print-architecture)}
case "$ARCH" in
  amd64) MIRROR=${MIRROR:-http://archive.ubuntu.com/ubuntu}; PKG_ARCH=x86_64; TRIPLET=x86_64-linux-gnu ;;
  arm64) MIRROR=${MIRROR:-http://ports.ubuntu.com/ubuntu-ports}; PKG_ARCH=aarch64; TRIPLET=aarch64-linux-gnu ;;
  *) fail "ARCH $ARCH: amd64 or arm64" ;;
esac

SUITE=${SUITE:-resolute}
if ! curl -fsS -o /dev/null --max-time 20 "$MIRROR/dists/$SUITE/Release"; then
  [ "$SUITE" = resolute ] || fail "$MIRROR/dists/$SUITE not reachable"
  echo "make-linux-runtime: $MIRROR/dists/resolute (26.04) not reachable from here; using noble (24.04 LTS)" >&2
  SUITE=noble
fi
case "$SUITE" in resolute) RELEASE=26.04 ;; noble) RELEASE=24.04 ;; *) RELEASE=$SUITE ;; esac
VERSION=${VERSION:-$RELEASE.$(date -u +%Y%m%d)}
TREE="$OUT/linux"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# --- the xdg-utils replacement (a package, so that nothing pulls the real one) -----------
X="$WORK/xdg-utils"
mkdir -p "$X/DEBIAN" "$X/usr/bin"
cat >"$X/DEBIAN/control" <<CONTROL
Package: xdg-utils
Version: 99:1.0-ultar1
Architecture: all
Maintainer: KM Code Craft <info@code-craft.tech>
Description: replacement for xdg-utils in the Ultar Linux area
 The apps of the Linux area run in their own cells without the desktop's bus: opening
 a link or a file in another app is not available there. Each command says so and fails.
CONTROL
for tool in xdg-open xdg-mime xdg-settings xdg-email xdg-screensaver xdg-desktop-menu xdg-desktop-icon xdg-icon-resource; do
  cat >"$X/usr/bin/$tool" <<'TOOL'
#!/bin/sh
echo "$(basename "$0"): not available in an Ultar cell (apps from other systems cannot open other apps)" >&2
exit 3
TOOL
  chmod 0755 "$X/usr/bin/$tool"
done
dpkg-deb --root-owner-group -Zxz --build "$X" "$WORK/xdg-utils.deb" >/dev/null

# --- the bwrap replacement: the app's cell is the sandbox (tools/foreign/bwrap-shim.c) ---------
# GTK's image loader glycin starts its loaders through bwrap, which needs user namespaces (the Ultar
# kernel has none). The replacement starts the program in the same cell with the same user.
B="$WORK/bubblewrap"
mkdir -p "$B/DEBIAN" "$B/usr/bin"
${CC:-gcc} -Os -static -Wall -Wextra -o "$B/usr/bin/bwrap" "$(dirname "$0")/bwrap-shim.c" || fail "bwrap-shim.c does not build"
strip "$B/usr/bin/bwrap"
cat >"$B/DEBIAN/control" <<CONTROL
Package: bubblewrap
Version: 99:0.11-ultar1
Architecture: $ARCH
Maintainer: KM Code Craft <info@code-craft.tech>
Description: bwrap for the Ultar Linux area (no namespaces: the app's cell is the sandbox)
 Understands bwrap's command line and starts the program in the same cell with the same user;
 namespace, mount and capability requests are ignored.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$B" "$WORK/bubblewrap.deb" >/dev/null

# --- the tree ----------------------------------------------------------------------------
COMPONENTS=${COMPONENTS:-}
for c in $COMPONENTS; do
  case "$c" in windows) ;; *) fail "COMPONENTS: unknown part $c (windows)" ;; esac
  [ "$c:$ARCH" != windows:arm64 ] || fail "COMPONENTS windows: amd64 only (Windows programs are x86)"
done
PACKAGES="apt,dpkg,ca-certificates,locales,libasound2t64,pulseaudio,libgtk-3-0t64,libgtk-4-1,qt6-wayland,qt6-xdgdesktopportal-platformtheme,xwayland,libgl1-mesa-dri,libegl-mesa0,libegl1,libgles2,fonts-noto-core,fonts-dejavu-core,gsettings-desktop-schemas,adwaita-icon-theme,hicolor-icon-theme,shared-mime-info,libglib2.0-bin"
# Ubuntu keeps the words of its own packages in packages of their own. Without them GTK speaks English inside an Arabic
# program and, worse, lays its window out from left to right: it takes the direction from its Arabic translation.
PACKAGES="$PACKAGES,language-pack-ar,language-pack-gnome-ar,language-pack-de,language-pack-gnome-de"
rm -rf "$TREE"
mmdebstrap --mode=root --variant=minbase --arch="$ARCH" --components=main,universe \
  --skip=cleanup/apt/lists \
  --include="$PACKAGES" \
  --aptopt='APT::Install-Recommends "false"' \
  --aptopt='APT::Install-Suggests "false"' \
  --dpkgopt='path-exclude=/usr/share/doc/*' \
  --dpkgopt='path-include=/usr/share/doc/*/copyright' \
  --dpkgopt='path-exclude=/usr/share/man/*' \
  --dpkgopt='path-exclude=/usr/share/info/*' \
  --dpkgopt='path-exclude=/usr/share/lintian/*' \
  --dpkgopt='path-exclude=/usr/share/locale/*' \
  --dpkgopt='path-include=/usr/share/locale/ar/*' \
  --dpkgopt='path-include=/usr/share/locale/en*/*' \
  --dpkgopt='path-include=/usr/share/locale/de/*' \
  --dpkgopt='path-include=/usr/share/locale/locale.alias' \
  --setup-hook='mkdir -p "$1/etc/apt/preferences.d"' \
  --setup-hook="cat >\"\$1/etc/apt/preferences.d/ultar\" <<'PIN'
# The Ultar Linux area never gets an init system, a login or SSH server, or the real
# xdg-utils (its replacement is installed: there is no bus in the cells).
Package: systemd systemd-sysv systemd-resolved systemd-timesyncd udev init openssh-server dropbear-bin snapd policykit-1 polkitd dbus-user-session
Pin: version *
Pin-Priority: -1

Package: xdg-utils bubblewrap
Pin: version 99:*
Pin-Priority: 1001
PIN" \
  --customize-hook="copy-in $WORK/xdg-utils.deb /tmp" \
  --customize-hook='chroot "$1" dpkg --purge --force-depends xdg-utils >/dev/null 2>&1 || true' \
  --customize-hook='chroot "$1" dpkg -i /tmp/xdg-utils.deb' \
  --customize-hook='rm -f "$1/tmp/xdg-utils.deb"' \
  --customize-hook="copy-in $WORK/bubblewrap.deb /tmp" \
  --customize-hook='chroot "$1" dpkg --purge --force-depends bubblewrap >/dev/null 2>&1 || true' \
  --customize-hook='chroot "$1" dpkg -i /tmp/bubblewrap.deb' \
  --customize-hook='rm -f "$1/tmp/bubblewrap.deb"' \
  --customize-hook='printf "ar_SY.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\nde_DE.UTF-8 UTF-8\n" >"$1/etc/locale.gen"' \
  --customize-hook='chroot "$1" locale-gen >/dev/null' \
  "$SUITE" "$TREE" "deb $MIRROR $SUITE main universe" "deb $MIRROR $SUITE-updates main universe" "deb $MIRROR $SUITE-security main universe"

# --- the component "Windows programs" (Ubuntu's own Wine, checked by apt's signatures) ------
# Wine 10 of Ubuntu 26.04 runs 32-bit Windows programs in WoW64 mode (its i386-windows
# libraries need no 32-bit Linux libraries) and has the Wayland driver; no WineHQ repository
# (one key fewer to trust).
in_chroot() {
  mount -t proc proc "$TREE/proc"
  set +e
  # a TMPDIR of the build machine does not exist in there (package scripts stop at it)
  ( set -e; unset TMPDIR; "$@" )
  result=$?
  set -e
  umount "$TREE/proc"
  return "$result"
}
case " $COMPONENTS " in
  *" windows "*)
    in_chroot chroot "$TREE" apt-get install -y -q --no-install-recommends wine wine64 fonts-wine \
      >"$OUT/windows.log" 2>&1 || { tail -20 "$OUT/windows.log"; fail "component windows"; }
    # LF only (a checkout on Windows may have given the script CR LF: its #! would not run)
    mkdir -p "$TREE/usr/lib/ultar/wine"
    tr -d '\r' <"$HERE/wine/ultar-wine-app" >"$TREE/usr/lib/ultar/wine/ultar-wine-app"
    chmod 0755 "$TREE/usr/lib/ultar/wine/ultar-wine-app"
    # the prefix every Windows program starts from (else each one carries 1.2 GB of its own)
    in_chroot sh "$HERE/wine/make-prefix.sh" "$TREE" >"$OUT/wine-prefix.log" 2>&1 \
      || { tail -20 "$OUT/wine-prefix.log"; fail "the Wine prefix template"; }
    cat "$OUT/wine-prefix.log"
    # the file dialog of Windows programs (wine/pick/comdlg32.c), built against the area's own Wine;
    # the compiler leaves the area again
    mkdir -p "$TREE/tmp/pick-ultar/pick"
    for f in make-pick.sh pick/comdlg32.c pick/picktest.c; do tr -d '\r' <"$HERE/wine/$f" >"$TREE/tmp/pick-ultar/$f"; done
    in_chroot chroot "$TREE" /usr/bin/env PICKTEST="${TEST_EXTRA:-}${TEST_PACKAGE:-}" TRIPLET="$TRIPLET" sh -ec '
      export DEBIAN_FRONTEND=noninteractive
      apt-get install -y -q --no-install-recommends gcc-mingw-w64-x86-64-win32 gcc-mingw-w64-i686-win32 \
        >/tmp/pick-ultar/build.log 2>&1
      sh /tmp/pick-ultar/make-pick.sh "/usr/lib/$TRIPLET/wine" /usr/lib/ultar/wine/pick >>/tmp/pick-ultar/build.log 2>&1
      apt-get purge -y -q --autoremove gcc-mingw-w64-x86-64-win32 gcc-mingw-w64-i686-win32 >>/tmp/pick-ultar/build.log 2>&1
    ' || { tail -20 "$TREE/tmp/pick-ultar/build.log"; fail "the file dialog of Windows programs was not built"; }
    rm -rf "$TREE/tmp/pick-ultar"
    ;;
esac
if [ -n "${TEST_EXTRA:-}" ]; then
  case "$TEST_EXTRA" in *[!a-z0-9.+\ -]*) fail "TEST_EXTRA: package names" ;; esac
  # shellcheck disable=SC2086
  in_chroot chroot "$TREE" apt-get install -y -q --no-install-recommends $TEST_EXTRA \
    >"$OUT/test-extra.log" 2>&1 || { tail -20 "$OUT/test-extra.log"; fail "TEST_EXTRA"; }
fi

# --- the test package's dependencies (before the package lists go) ------------------------
if [ -n "${TEST_PACKAGE:-}" ]; then
  case "$TEST_PACKAGE" in *[!a-z0-9.+-]*) fail "TEST_PACKAGE: a package name" ;; esac
  mount -t proc proc "$TREE/proc"
  set +e
  (
    set -e
    unset TMPDIR
    chroot "$TREE" apt-get install -y -q --no-install-recommends "$TEST_PACKAGE" >"$OUT/test-deps.log" 2>&1
    # its dependencies stay (manually installed), the package itself is installed later by
    # ultar-foreign from the saved file
    chroot "$TREE" sh -c 'apt-mark showauto | xargs -r apt-mark manual >/dev/null'
    chroot "$TREE" sh -c "cd /tmp && apt-get download -q '$TEST_PACKAGE'" >>"$OUT/test-deps.log" 2>&1
    chroot "$TREE" dpkg --purge "$TEST_PACKAGE" >>"$OUT/test-deps.log" 2>&1
  )
  result=$?
  set -e
  umount "$TREE/proc"
  [ "$result" = 0 ] || { tail -20 "$OUT/test-deps.log"; fail "TEST_PACKAGE $TEST_PACKAGE"; }
  mv "$TREE"/tmp/"${TEST_PACKAGE}"_*.deb "$OUT/$TEST_PACKAGE.deb"
fi

# --- the area's own settings -------------------------------------------------------------
# No set-id program after any later dpkg run either (the installation cell runs dpkg).
cat >"$TREE/etc/apt/apt.conf.d/99ultar" <<'APT'
// Ultar Linux area (docs/archiv/integration/ultar-foreign.md)
APT::Install-Recommends "false";
APT::Install-Suggests "false";
// the installation cell is the sandbox: no switch to _apt (no set-id in the cell)
APT::Sandbox::User "root";
DPkg::Post-Invoke { "find / -xdev -perm /6000 -type f -exec chmod ug-s {} + 2>/dev/null || true"; };
APT
# The cells have no network without the app's permission; with it, the kernel's barrier lets
# through the internet only (stage P0), so the resolvers are public ones, not the LAN's.
cat >"$TREE/etc/resolv.conf" <<'DNS'
# Ultar Linux area: public resolvers (an app with network reaches the internet only).
nameserver 9.9.9.9
nameserver 1.1.1.1
DNS
# PulseAudio (below) is for programs that speak nothing else; it comes with the package.
# Sound: the area's default ALSA device hands its PCM (48 kHz, stereo, 16 bit) to ultar-sound in
# the bridge directory of the cell, which plays it through the app's socket of the sound server
# (docs/archiv/integration/ultar-foreign.md, "Sound"). Recording is the device pcm_ultar (built below):
# it asks the sound server, which lets an app record only while the person allows exactly this app;
# any other app hears silence.
cat >"$TREE/etc/asound.conf" <<'ALSA'
# Ultar Linux area: every program plays and records through the Ultar sound server.
pcm.ultar {
    type file
    slave.pcm {
        type null
    }
    file "|exec /.ultar/ultar-sound play --rate 48000 --channels 2"
    format "raw"
}
pcm_type.ultar {
    lib "/usr/lib/ultar/alsa/libasound_module_pcm_ultar.so"
}
pcm.ultarmic {
    type ultar
}
# the devices of the area's PulseAudio (/etc/pulse/ultar.pa): the same device as a clocked speaker,
# and a microphone that is not asked for in the moment PulseAudio opens it without recording
pcm.ultarout {
    type ultar
}
pcm.ultarin {
    type ultar
    ask_after_ms 200
}
pcm.ultarplay {
    type plug
    slave {
        pcm "ultar"
        format S16_LE
        rate 48000
        channels 2
    }
}
pcm.ultarrec {
    type plug
    slave.pcm "ultarmic"
}
# for calls and voice messages: the device's own speaker sound is taken out of the recording
pcm.ultarvoice {
    type plug
    slave.pcm {
        type ultar
        echo 1
    }
}
pcm.!default {
    type asym
    playback.pcm "ultarplay"
    capture.pcm "ultarrec"
}
ALSA
# the recording device: built in the area against the area's own ALSA library; the build tools
# leave the area again
mkdir -p "$TREE/usr/lib/ultar/alsa" "$TREE/tmp/alsa-ultar"
cp "$(dirname "$0")/alsa-ultar/pcm_ultar.c" "$TREE/tmp/alsa-ultar/"
in_chroot chroot "$TREE" sh -ec '
  export DEBIAN_FRONTEND=noninteractive
  apt-get install -y -q --no-install-recommends gcc libc6-dev libasound2-dev >/tmp/alsa-ultar/build.log 2>&1
  gcc -O2 -fPIC -shared -Wall -Wextra -Werror -o /usr/lib/ultar/alsa/libasound_module_pcm_ultar.so \
    /tmp/alsa-ultar/pcm_ultar.c -lasound >>/tmp/alsa-ultar/build.log 2>&1
  apt-get purge -y -q --autoremove gcc libc6-dev libasound2-dev >>/tmp/alsa-ultar/build.log 2>&1
' || { tail -20 "$TREE/tmp/alsa-ultar/build.log"; fail "the recording device (pcm_ultar) was not built"; }
rm -rf "$TREE/tmp/alsa-ultar"
[ -s "$TREE/usr/lib/ultar/alsa/libasound_module_pcm_ultar.so" ] || fail "no pcm_ultar in the area"
# PulseAudio for programs that speak nothing else (docs/archiv/integration/ultar-foreign.md, "PulseAudio"):
# the program's first connection starts a daemon of its own in its cell (autospawn), which plays
# and records through the two ALSA devices above. The package's ALSA hook is put aside: with it
# every plain ALSA program would start that daemon too.
[ -x "$TREE/usr/bin/pulseaudio" ] || fail "no pulseaudio in the area"
mkdir -p "$TREE/etc/pulse/client.conf.d" "$TREE/etc/pulse/daemon.conf.d" "$TREE/usr/lib/ultar/pulse"
install -m 0644 "$HERE/pulse-ultar/client.conf" "$TREE/etc/pulse/client.conf.d/50-ultar.conf"
install -m 0644 "$HERE/pulse-ultar/daemon.conf" "$TREE/etc/pulse/daemon.conf.d/50-ultar.conf"
install -m 0644 "$HERE/pulse-ultar/ultar.pa" "$TREE/etc/pulse/ultar.pa"
chroot "$TREE" dpkg-divert --local --rename --divert /usr/lib/ultar/pulse/alsa-99-pulse.conf.off \
  --add /etc/alsa/conf.d/99-pulse.conf >/dev/null || fail "the ALSA hook of PulseAudio was not put aside"
[ ! -e "$TREE/etc/alsa/conf.d/99-pulse.conf" ] && [ ! -L "$TREE/etc/alsa/conf.d/99-pulse.conf" ] || fail "the ALSA hook of PulseAudio is still there"
printf 'version=%s\nsuite=%s\narch=%s\nbuilt=%s\ncomponents=%s\n' "$VERSION" "$SUITE" "$ARCH" \
  "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$(echo $COMPONENTS)" >"$TREE/etc/ultar-runtime"
# a test area says so: write-component.sh refuses it (test packages never reach a device)
rm -f "$TREE/etc/ultar-test-build"
if [ -n "${TEST_EXTRA:-}${TEST_PACKAGE:-}" ]; then
  echo "TEST_EXTRA=${TEST_EXTRA:-} TEST_PACKAGE=${TEST_PACKAGE:-}" >"$TREE/etc/ultar-test-build"
fi
: >"$TREE/etc/machine-id"
echo ultar-linux >"$TREE/etc/hostname"
# the cells mount their own /dev: no device node stays in the area
find "$TREE/dev" -mindepth 1 -delete
for d in run tmp proc dev sys; do mkdir -p "$TREE/$d"; done
chmod 1777 "$TREE/tmp"
# smaller: package lists and caches come back with the first update of the area
rm -rf "$TREE"/var/lib/apt/lists/* "$TREE"/var/cache/apt/*.bin "$TREE"/var/cache/apt/archives/*.deb \
  "$TREE"/var/log/*.log "$TREE"/var/log/apt/* "$TREE"/tmp/* "$TREE"/var/tmp/*
mkdir -p "$TREE/var/lib/apt/lists/partial"
# apt's own directories belong to root: apt runs as root of the installation cell (no _apt
# sandbox), and root of a cell has no right over other owners' entries on the Ultar kernel
chown -R root:root "$TREE/var/cache/apt" "$TREE/var/lib/apt/lists"
chmod 0700 "$TREE/var/cache/apt/archives/partial" "$TREE/var/lib/apt/lists/partial"

# --- no set-id program, no init system, no SSH server ------------------------------------
find "$TREE" -xdev -perm /6000 -type f -exec chmod ug-s {} +
left=$(find "$TREE" -xdev -perm /6000 -type f | head -5)
[ -z "$left" ] || fail "set-id programs left: $left"
for gone in usr/lib/systemd/systemd sbin/init usr/sbin/init usr/sbin/sshd usr/sbin/dropbear usr/bin/snap; do
  [ ! -e "$TREE/$gone" ] || fail "$gone in the area"
done
for pkg in systemd systemd-sysv udev openssh-server; do
  if chroot "$TREE" dpkg-query -W -f='${Status}' "$pkg" 2>/dev/null | grep -q "install ok installed"; then
    fail "package $pkg in the area"
  fi
done

# --- what the apps need is there -----------------------------------------------------------
# Resolved inside the area: Ubuntu's wine is a link through /etc/alternatives.
need() { chroot "$TREE" test -e "/$1" || fail "missing in the area: $1"; }
need usr/bin/apt-get
need usr/bin/bwrap
chroot "$TREE" bwrap --unshare-all --die-with-parent --ro-bind / / --chdir /tmp --setenv ULTAR_SHIM 1 -- sh -c 'test "$ULTAR_SHIM" = 1 && test "$(pwd)" = /tmp' \
  || fail "the bwrap replacement does not start its program"
need usr/bin/dpkg-deb
need "usr/lib/$TRIPLET/libgtk-3.so.0"
need "usr/lib/$TRIPLET/libgtk-4.so.1"
ls "$TREE/usr/lib/$TRIPLET/qt6/plugins/platforms/"libqwayland*.so >/dev/null 2>&1 || fail "missing: Qt 6 Wayland plugin"
need "usr/lib/$TRIPLET/qt6/plugins/platformthemes/libqxdgdesktopportal.so"
need usr/bin/Xwayland
ls "$TREE/usr/lib/$TRIPLET/"libgallium*.so "$TREE/usr/lib/$TRIPLET/dri/swrast_dri.so" >/dev/null 2>&1 \
  || ls "$TREE/usr/lib/$TRIPLET/dri/" | grep -q . || fail "missing: Mesa (llvmpipe)"
ls "$TREE"/usr/share/fonts/truetype/noto/NotoSansArabic-*.ttf "$TREE"/usr/share/fonts/truetype/noto/NotoNaskhArabic-*.ttf >/dev/null 2>&1 \
  || fail "missing: Noto fonts with Arabic"
need etc/ssl/certs/ca-certificates.crt
for l in ar de; do need "usr/share/locale-langpack/$l/LC_MESSAGES/gtk30.mo"; need "usr/share/locale-langpack/$l/LC_MESSAGES/gtk40.mo"; done
for l in ar_SY.utf8 en_US.utf8 de_DE.utf8; do
  chroot "$TREE" locale -a | grep -qx "$l" || fail "locale $l missing"
done
chroot "$TREE" xdg-open https://example.org >/dev/null 2>&1 && fail "xdg-open must fail in the area"
case " $COMPONENTS " in
  *" windows "*)
    need usr/bin/wine
    need usr/lib/ultar/wine/ultar-wine-app
    need usr/lib/ultar/wine/prefix/system.reg
    need usr/lib/ultar/wine/prefix/drive_c/windows/system32/kernel32.dll
    for f in x86_64/comdlg32.dll x86_64/cdlgwine.dll i386/comdlg32.dll i386/cdlgwine.dll; do need "usr/lib/ultar/wine/pick/$f"; done
    need "usr/lib/$TRIPLET/wine/x86_64-unix/winewayland.so"
    need "usr/lib/$TRIPLET/wine/i386-windows/kernel32.dll"
    # Wine finds its libraries through /proc/self/exe (the cells bring their own /proc)
    in_chroot chroot "$TREE" wine --version >"$OUT/wine-version.txt" 2>&1 \
      || { cat "$OUT/wine-version.txt"; fail "wine does not start in the area"; }
    echo "make-linux-runtime: $(cat "$OUT/wine-version.txt")"
    ;;
esac

# --- the image and the component -----------------------------------------------------------
IMAGE="$OUT/linux-$VERSION-$ARCH.ext4"
size_mb=$(du -sm "$TREE" | cut -f1)
size_mb=$((size_mb + size_mb / 4 + 64))
rm -f "$IMAGE"
mke2fs -q -t ext4 -L ultar-linux -m 0 -E root_owner=0:0 -d "$TREE" "$IMAGE" "${size_mb}M"
e2fsck -fn "$IMAGE" >/dev/null 2>&1 || fail "the image does not check"
(cd "$OUT" && sha256sum "$(basename "$IMAGE")" >"$(basename "$IMAGE").sha256")

# the component is two files (docs/archiv/integration/ultar-foreign.md, „Der Linux-Bereich als
# Komponente“): the tree as a streamed archive of any size, and a small signed package that
# pins its size and SHA-256 (the Store's and the launcher's package limits only see this one).
# „Windows-Programme“ is the same area with Wine: its own file names, the same id.
# OUT/component is the unsigned form (for the portal); ULTAR_PKG_KEY signs it here as well.
rm -rf "$OUT/component"
if [ -e "$TREE/etc/ultar-test-build" ]; then
  [ -z "${ULTAR_PKG_KEY:-}" ] || fail "ULTAR_PKG_KEY with a test area (TEST_EXTRA/TEST_PACKAGE): no component from test builds"
  echo "make-linux-runtime: test area (TEST_EXTRA/TEST_PACKAGE): no component written"
else
  STEM=$(sh "$HERE/write-component.sh" "$TREE" "$OUT/component" "Linux area (Ubuntu $RELEASE)")
  echo "make-linux-runtime: unsigned component $OUT/component ($STEM; pack: tools/release/pack-upload.sh components $OUT/component)"
  if [ -n "${ULTAR_PKG_KEY:-}" ]; then
    SIGN=${UPKG_SIGN:-}
    [ -n "$SIGN" ] || { [ -x "$REPO/target/release/upkg-sign" ] && SIGN="$REPO/target/release/upkg-sign"; } || true
    [ -n "$SIGN" ] || SIGN=$(command -v upkg-sign || true)
    [ -n "$SIGN" ] || fail "ULTAR_PKG_KEY given but no upkg-sign (cargo build --release -p ultar-pkg)"
    ARCHIVE="$OUT/$STEM.tar.gz"
    rm -f "$ARCHIVE"
    ln "$OUT/component/$STEM.tar.gz" "$ARCHIVE" 2>/dev/null || cp "$OUT/component/$STEM.tar.gz" "$ARCHIVE"
    UAP="$OUT/$STEM.uap"
    "$SIGN" "$OUT/component/manifest.toml" "$OUT/component/payload" "$UAP" "$ULTAR_PKG_KEY"
    echo "make-linux-runtime: component $(basename "$UAP") + $(basename "$ARCHIVE") ($(stat -c %s "$ARCHIVE") bytes)"
  fi
fi

echo "make-linux-runtime: $SUITE ($RELEASE) $ARCH, $(du -sh "$TREE" | cut -f1) in $TREE"
echo "make-linux-runtime: $(cat "$IMAGE.sha256")"
echo "LINUX-RUNTIME: OK"
