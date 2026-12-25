#!/usr/bin/env bash
# Makes the bundle of the browser's full engine (WPE WebKit, docs/archiv/integration/wpe-engine.md) for an image – the TV box
# (--arch armv7, default) or the PC (--arch x86_64, OFFEN-PLAN 2.5c):
#   usr/lib/ultar/web/libexec/ultar-web-engine     the engine host (loader and run path patched to the bundle)
#   usr/lib/ultar/web/libexec/wpe-webkit-2.0/      WebKit's page and network processes
#   usr/lib/ultar/web/libexec/gstreamer-1.0/       GStreamer's plug-in scanner
#   usr/lib/ultar/web/lib/                         glibc with its loader and every library of the runtime
#   usr/lib/ultar/web/lib/gstreamer-1.0/           GStreamer's plug-ins, the sound output to ultar-audiod among them
#   usr/lib/ultar/web/lib/gio/modules/             GIO's modules (TLS of every HTTPS connection)
#   usr/lib/ultar/web/lib/wpe-webkit-2.0/          WebKit's injected bundle (loaded by every page process)
#   usr/lib/ultar/web/share/{fonts,X11/xkb,mime}   fonts, keyboard descriptions, MIME database
#   usr/lib/ultar/web/etc/fonts/fonts.conf         fontconfig knows only the fonts of the bundle
#   usr/lib/ultar/web/etc/ssl/certs/ca-certificates.crt   GnuTLS' trust store (path compiled in, external.mk)
#   usr/lib/ultar/web/share/ultar-web/filter.json  tracking protection (--filter): the browser hands it to the engine;
#     filter.json.id (its hash, names the compiled automaton), filter.json.store/ (compiled by this engine)
#   usr/lib/ultar/web/share/licenses/EasyList.txt  the lists' authors, licence, versions and dates (--filter-notice),
#     GPL-3.txt beside it
#   usr/libexec/wpe-webkit-2.0 -> the bundle's     WebKit looks its processes up at this path, compiled in
#   usr/lib/wpe-webkit-2.0     -> the bundle's     and its injected bundle at this one
# The engine host sets what the libraries look up by a path of their own (external/wpe-host/src/runtime.rs).
# Then it proves that nothing points outside the bundle and that the bundle's loader resolves every program and
# plug-in completely (armv7: under qemu-arm, the bundle at its real place through -L; x86_64: the bundle's loader
# itself), and packs it.
#
# Usage: tools/release/web-bundle.sh [--arch armv7|x86_64] --runtime FILE --engine DIR
#                                    [--filter FILE --filter-notice FILE [--filter-store DIR]] [--out DIR]
#   --runtime FILE  ultar-web-runtime-armv7.tar.zst, artefact of the workflow tvbox-web (the runtime as a root
#                   file system, built by tools/ultar-web-br)
#   --engine DIR    artefact ultar-web-engine-armv7 of the workflow tvbox-web-host: libexec/ultar-web-engine and
#                   lib/gstreamer-1.0/libgstultaraudio.so
#   --filter FILE   content-blocker rules compiled from ad-block lists by ultar-web-filter (apps/ultar-web, e.g.
#                   EasyList and EasyPrivacy); without it the pages of the full engine have no tracking protection
#   --filter-notice FILE  the lists' authors, licence, versions and dates (tools/release/web-pc.sh writes it)
#   --filter-store DIR  WebKit's compiled automaton of that list, ContentRuleList-ultar-<first 16 hex digits of its
#                   SHA-256>, compiled by the same WebKit. Not named: for x86_64 the engine of this bundle compiles it here
#                   (tools/release/web-filter-store.py); an ARMv7 box compiles the list at its first start (about a
#                   minute and 300 MB)
#   --out DIR       result folder (default out/tvbox-web): the tree, CHECK.txt, ultar-web-bundle-$ARCH.tar.zst
# Into the box image: tar --zstd -xpf ultar-web-bundle-$ARCH.tar.zst -C <tree> (the browser starts the full engine
# once usr/lib/ultar/web/libexec/ultar-web-engine is there). Needs: patchelf, readelf, qemu-arm (QEMU=other name),
# tar, zstd; for the automaton of x86_64 bwrap and python3.
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
BUNDLE=/usr/lib/ultar/web
ARCH=armv7
runtime=""; engine=""; filter=""; notice=""; store=""; out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH=$2; shift 2 ;;
    --runtime) runtime=$2; shift 2 ;;
    --engine) engine=$2; shift 2 ;;
    --filter) filter=$2; shift 2 ;;
    --filter-notice) notice=$2; shift 2 ;;
    --filter-store) store=$2; shift 2 ;;
    --out) out=$2; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
case "$ARCH" in
  armv7) LOADER=ld-linux-armhf.so.3; QEMU=${QEMU:-qemu-arm}; out=${out:-$here/out/tvbox-web} ;;
  x86_64) LOADER=ld-linux-x86-64.so.2; QEMU=""; out=${out:-$here/out/web-x86_64} ;;
  *) echo "--arch: armv7 or x86_64" >&2; exit 2 ;;
esac
[ -f "$runtime" ] && [ -f "$engine/libexec/ultar-web-engine" ] \
  || { echo "usage: $0 --runtime ultar-web-runtime-armv7.tar.zst --engine DIR [--filter FILE --filter-notice FILE] [--out DIR]" >&2; exit 2; }
[ -z "$filter" ] || [ "$(head -c1 "$filter" 2>/dev/null)" = "[" ] || { echo "--filter: no rule list in $filter" >&2; exit 2; }
[ -z "$filter" ] || [ -s "$notice" ] || { echo "--filter needs --filter-notice: whose lists they are and under which licence" >&2; exit 2; }
[ -z "$store" ] || [ -n "$filter" ] || { echo "--filter-store needs --filter" >&2; exit 2; }
translate=0; [ -n "$filter" ] && [ -z "$store" ] && [ "$ARCH" = x86_64 ] && translate=1
GPL=${COMMON:-/usr/share/common-licenses}/GPL-3
[ -z "$filter" ] || [ -s "$GPL" ] || { echo "$GPL missing: the licence of the filter lists goes with them" >&2; exit 2; }
needs="patchelf readelf $QEMU tar zstd"; [ "$translate" = 0 ] || needs="$needs bwrap python3"
for t in $needs; do command -v "$t" >/dev/null || { echo "$t missing" >&2; exit 2; }; done
fail() { echo "WEB-BUNDLE: ERROR ($*)" >&2; exit 1; }
is_elf() { [ "$(head -c4 "$1" 2>/dev/null | od -An -c | tr -d ' ')" = '177ELF' ]; }

out=$(realpath -m "$out") # (the loader names whole paths: with a relative folder every library counted as outside)
rt="$out/runtime"; tree="$out/tree"; root="$tree$BUNDLE"
rm -rf "$out"; mkdir -p "$rt" "$root"/{lib,libexec,share,etc/fonts}
tar --zstd -xf "$runtime" -C "$rt" --no-same-owner --exclude='./dev/*' 2>/dev/null || tar --zstd -xf "$runtime" -C "$rt" --no-same-owner
[ -e "$rt/lib/$LOADER" ] || fail "the runtime has no $LOADER"
[ -d "$rt/usr/libexec/wpe-webkit-2.0" ] || fail "the runtime has no usr/libexec/wpe-webkit-2.0"

# 1) libraries: every shared object of lib/ and usr/lib/ (the links between their names too); plug-ins and
#    modules in their folders
for d in "$rt/lib" "$rt/usr/lib"; do
  find "$d" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' \) \( -type f -o -type l \) -exec cp -a {} "$root/lib/" \;
done
# dri and gbm: Mesa's lima driver for the graphics processor (ULTAR_WEB_GPU, system/hal/ultar-hal-mali)
for sub in gstreamer-1.0 gio/modules gconv dri gbm; do
  [ -d "$rt/usr/lib/$sub" ] || continue
  mkdir -p "$root/lib/$sub"
  find "$rt/usr/lib/$sub" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' -o -name '*.cache' -o -name 'gconv-modules*' \) \( -type f -o -type l \) \
    -exec cp -a {} "$root/lib/$sub/" \;
done
cp -a "$engine/lib/gstreamer-1.0/libgstultaraudio.so" "$root/lib/gstreamer-1.0/" || fail "no sound output in --engine"
# further plug-ins of --engine (the video unit's decoder ultarmppdec) and the libraries they bring (librockchip_mpp)
find "$engine/lib/gstreamer-1.0" -maxdepth 1 -name '*.so' ! -name libgstultaraudio.so -exec cp -a {} "$root/lib/gstreamer-1.0/" \;
find "$engine/lib" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' \) \( -type f -o -type l \) -exec cp -a {} "$root/lib/" \;
# glibc's static helpers and linker scripts are no shared objects
find "$root/lib" -maxdepth 1 -type f ! -name '*.so*' -delete
for f in "$root"/lib/*.so; do [ -f "$f" ] && ! is_elf "$f" && rm -f "$f"; done

# 2) programs: the host, WebKit's processes, GStreamer's scanner
install -m 0755 "$engine/libexec/ultar-web-engine" "$root/libexec/ultar-web-engine"
mkdir -p "$root/libexec/wpe-webkit-2.0" "$root/libexec/gstreamer-1.0"
cp -a "$rt/usr/libexec/wpe-webkit-2.0/." "$root/libexec/wpe-webkit-2.0/"
if [ -d "$rt/usr/lib/wpe-webkit-2.0/injected-bundle" ]; then
  mkdir -p "$root/lib/wpe-webkit-2.0/injected-bundle"
  cp -a "$rt/usr/lib/wpe-webkit-2.0/injected-bundle/." "$root/lib/wpe-webkit-2.0/injected-bundle/"
fi
[ -f "$rt/usr/libexec/gstreamer-1.0/gst-plugin-scanner" ] \
  && install -m 0755 "$rt/usr/libexec/gstreamer-1.0/gst-plugin-scanner" "$root/libexec/gstreamer-1.0/"

# 3) data: keyboard descriptions, the MIME database (downloads), certificates, fonts
[ -d "$rt/usr/share/X11/xkb" ] && { mkdir -p "$root/share/X11"; cp -a "$rt/usr/share/X11/xkb" "$root/share/X11/"; }
[ -d "$rt/usr/share/mime" ] && cp -a "$rt/usr/share/mime" "$root/share/"
ca=$rt/etc/ssl/certs/ca-certificates.crt
[ -f "$ca" ] || fail "the runtime has no certificates ($ca)"
mkdir -p "$root/etc/ssl/certs" && install -m 0644 "$ca" "$root/etc/ssl/certs/ca-certificates.crt"
mkdir -p "$root/share/fonts/noto" "$root/share/licenses"
cp "$here"/assets/fonts/*.ttf "$root/share/fonts/noto/"
cp "$here/assets/fonts/OFL.txt" "$here/assets/fonts/LIZENZ.txt" "$here/assets/fonts/LICENSE-DejaVu.txt" "$root/share/licenses/" 2>/dev/null || true
# Chinese, Japanese, Korean and Thai for pages (assets/fonts/web/SOURCES.md)
mkdir -p "$root/share/fonts/web"
cp "$here"/assets/fonts/web/*.ttf "$here"/assets/fonts/packs/Thai/*.ttf "$root/share/fonts/web/"
cp "$here"/assets/fonts/web/LICENSE-*.txt "$root/share/licenses/"
cp "$here/assets/fonts/web/SOURCES.md" "$root/share/licenses/SOURCES-web-fonts.md"
[ -d "$rt/usr/share/fonts" ] && { mkdir -p "$root/share/fonts/runtime"; cp -a "$rt/usr/share/fonts/." "$root/share/fonts/runtime/"; }
if [ -n "$filter" ]; then
  web="$root/share/ultar-web"
  install -D -m 0644 "$filter" "$web/filter.json"
  install -m 0644 "$notice" "$root/share/licenses/EasyList.txt"
  install -m 0644 "$GPL" "$root/share/licenses/GPL-3.txt"
  # the name of the compiled automaton (filter_identifier in system/hal/ultar-hal-wpe/shim/uw.c)
  id=$(sha256sum "$web/filter.json" | cut -c1-16)
  echo "$id" > "$web/filter.json.id"
  if [ -n "$store" ]; then
    compiled="$store/ContentRuleList-ultar-$id"
    [ -f "$compiled" ] || fail "--filter-store: no $compiled (compiled from another list?)"
    install -D -m 0644 "$compiled" "$web/filter.json.store/ContentRuleList-ultar-$id"
  fi
else
  echo "WEB-BUNDLE: no --filter, the pages of the full engine get no tracking protection" >&2
fi
cat > "$root/etc/fonts/fonts.conf" <<'XML'
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<!-- Ultar web engine of the TV box: knows only the fonts of the bundle, never those of the machine. -->
<fontconfig>
  <dir prefix="relative">../../share/fonts</dir>
  <!-- the cache in the engine's profile (XDG_CACHE_HOME), which only the browser's user can write -->
  <cachedir prefix="xdg">fontconfig</cachedir>
  <alias binding="same"><family>sans-serif</family>
    <prefer><family>Noto Sans</family><family>DejaVu Sans</family><family>Noto Naskh Arabic</family><family>Noto Kufi Arabic</family></prefer></alias>
  <alias binding="same"><family>serif</family>
    <prefer><family>Noto Serif</family><family>DejaVu Serif</family><family>Noto Naskh Arabic</family></prefer></alias>
  <alias binding="same"><family>monospace</family>
    <prefer><family>DejaVu Sans Mono</family></prefer></alias>
  <alias binding="same"><family>Arial</family><prefer><family>Noto Sans</family><family>DejaVu Sans</family></prefer></alias>
  <alias binding="same"><family>Helvetica</family><prefer><family>Noto Sans</family><family>DejaVu Sans</family></prefer></alias>
  <alias binding="same"><family>Times New Roman</family><prefer><family>Noto Serif</family><family>DejaVu Serif</family></prefer></alias>
  <alias binding="same"><family>system-ui</family><prefer><family>Noto Sans</family><family>DejaVu Sans</family></prefer></alias>
  <!-- (the PC image links the system's emoji to share/fonts/emoji: tools/vm/make-vmware.sh) -->
  <alias binding="same"><family>emoji</family><prefer><family>Noto Color Emoji</family></prefer></alias>
</fontconfig>
XML

# 4) loader and run paths: every program takes the bundle's loader, every object finds its libraries next to it
interp="$BUNDLE/lib/$LOADER"
patch_dir() { # folder, run path, with interpreter (1/0)
  local f
  while IFS= read -r -d '' f; do
    is_elf "$f" || continue
    case "$(basename "$f")" in ld-linux*|libc.so*|libc-*) continue ;; esac
    if [ "$3" = 1 ] && readelf -l "$f" 2>/dev/null | grep -q 'program interpreter'; then
      patchelf --set-interpreter "$interp" "$f"
    fi
    patchelf --set-rpath "$2" "$f"
  done < <(find "$1" -maxdepth 1 -type f -print0)
}
patch_dir "$root/libexec" '$ORIGIN/../lib' 1
patch_dir "$root/libexec/wpe-webkit-2.0" '$ORIGIN/../../lib' 1
patch_dir "$root/libexec/gstreamer-1.0" '$ORIGIN/../../lib' 1
patch_dir "$root/lib" '$ORIGIN' 0
patch_dir "$root/lib/gstreamer-1.0" '$ORIGIN/..' 0
[ -d "$root/lib/gio/modules" ] && patch_dir "$root/lib/gio/modules" '$ORIGIN/../..' 0
[ -d "$root/lib/gconv" ] && patch_dir "$root/lib/gconv" '$ORIGIN/..' 0
[ -d "$root/lib/dri" ] && patch_dir "$root/lib/dri" '$ORIGIN/..' 0
[ -d "$root/lib/gbm" ] && patch_dir "$root/lib/gbm" '$ORIGIN/..' 0
[ -d "$root/lib/wpe-webkit-2.0/injected-bundle" ] && patch_dir "$root/lib/wpe-webkit-2.0/injected-bundle" '$ORIGIN/../..' 0

# 5) the paths compiled into WebKit (Buildroot's prefix /usr) lead into the bundle through a link each; GnuTLS
#    was built for the bundle's certificates (tools/ultar-web-br/br-ext/external.mk)
mkdir -p "$tree/usr/libexec"
ln -s ../lib/ultar/web/libexec/wpe-webkit-2.0 "$tree/usr/libexec/wpe-webkit-2.0"
ln -s ultar/web/lib/wpe-webkit-2.0 "$tree/usr/lib/wpe-webkit-2.0"
compiled() { # text, file pattern below lib/
  local f
  for f in "$root"/lib/$2; do grep -qa "$1" "$f" && return 0; done
  return 1
}
compiled "$BUNDLE/etc/ssl/certs/ca-certificates.crt" 'libgnutls.so.30.*' \
  || fail "GnuTLS does not look for its certificates in the bundle"
compiled /usr/libexec/wpe-webkit-2.0 'libWPEWebKit-2.0.so.1.*' \
  || fail "WebKit does not look its processes up at /usr/libexec/wpe-webkit-2.0"
compiled /usr/lib/wpe-webkit-2.0/injected-bundle/ 'libWPEWebKit-2.0.so.1.*' \
  || fail "WebKit does not look its injected bundle up at /usr/lib/wpe-webkit-2.0"

# 6) proof: interpreter and run paths inside, every needed library there, and the loader resolves each object
check="$out/CHECK.txt"; : > "$check"; n=0; bad=0
while IFS= read -r -d '' f; do
  is_elf "$f" || continue
  rel=${f#"$tree"}; n=$((n+1))
  i=$(readelf -l "$f" 2>/dev/null | sed -n 's/.*Requesting program interpreter: \(.*\)\]/\1/p')
  # (glibc's libc.so.6 can be run itself and names the usual loader; it is only ever loaded as a library)
  if [ -n "$i" ] && [ "$i" != "$interp" ] && [ "${rel##*/}" != libc.so.6 ]; then
    echo "OUTSIDE interpreter $i in $rel" | tee -a "$check"; bad=$((bad+1))
  fi
  for rp in $(readelf -d "$f" 2>/dev/null | sed -n 's/.*(\(RPATH\|RUNPATH\)).*\[\(.*\)\]/\2/p' | tr ':' ' '); do
    case "$rp" in '$ORIGIN'*) ;; *) echo "OUTSIDE run path $rp in $rel" | tee -a "$check"; bad=$((bad+1)) ;; esac
  done
  for need in $(readelf -d "$f" 2>/dev/null | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
    [ -e "$root/lib/$need" ] || { echo "MISSING $need needed by $rel" | tee -a "$check"; bad=$((bad+1)); }
  done
  case "$rel" in */ld-linux*) continue ;; esac
  # the bundle at its real place (qemu-arm -L): the loader of the bundle resolves the object without any environment
  rc=0
  if [ -n "$QEMU" ]; then
    listed=$(env -i "$(command -v "$QEMU")" -L "$tree" "$root/lib/$LOADER" --list "$f" 2>&1) || rc=$?
  else
    listed=$(env -i "$root/lib/$LOADER" --list "$f" 2>&1) || rc=$?
  fi
  [ "$rc" = 0 ] || { echo "UNRESOLVED $rel: $listed" | tee -a "$check"; bad=$((bad+1)); continue; }
  if echo "$listed" | grep -q 'not found'; then echo "UNRESOLVED $rel: $(echo "$listed" | grep 'not found' | tr -s ' ' | head -3)" | tee -a "$check"; bad=$((bad+1)); fi
  outside=$(echo "$listed" | awk '/=>/ {print $3}' | grep -v -e "^$tree/" -e "^$BUNDLE/" -e '^$' || true)
  [ -z "$outside" ] || { echo "OUTSIDE $rel resolves to $outside" | tee -a "$check"; bad=$((bad+1)); }
done < <(find "$root" -type f -print0)
echo "checked $n programs and libraries, problems: $bad" | tee -a "$check"
[ "$bad" = 0 ] || fail "$bad problems, see $check"

# 7) the automaton of the filter list, made by the engine of this bundle, so that no device has to: until it is there
#    a browser blocks nothing
if [ -n "$filter" ]; then
  sed -n 's/^\([A-Z].* [0-9]\{12\}, .*\|rules=.*\)$/filter: \1/p' "$notice" | tee -a "$check"
  if [ "$translate" = 1 ]; then
    python3 -I "$here/tools/release/web-filter-store.py" "$tree" | tee -a "$check" || fail "the engine did not translate its filter list"
  fi
else
  echo "filter: none, the browser blocks neither ads nor trackers" | tee -a "$check"
fi

# 8) the package for the image
rm -rf "$rt"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$tree" -cf - usr | zstd -q -19 -T0 -o "$out/ultar-web-bundle-$ARCH.tar.zst"
(cd "$out" && sha256sum ultar-web-bundle-$ARCH.tar.zst > SHA256SUMS)
echo "WEB-BUNDLE: OK $root ($(du -sh "$root" | cut -f1)), $(stat -c %s "$out/ultar-web-bundle-$ARCH.tar.zst") bytes packed, $n objects checked"
