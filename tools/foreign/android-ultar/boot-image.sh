#!/bin/sh
# Compiles once, for every app, what an Android app needs before its own first line: the Java core
# libraries (ART's boot image) and the framework (ATL's api-impl.jar). ART looks for this code
# beside its own libraries; where there is none it makes it at every start of an app, 24 to 27 s,
# and cannot even keep it: an app's data is not executable (OFFEN-PLAN 2.23).
#
#   boot-image.sh LIBDIR ISA        (LIBDIR: /usr/lib/x86_64-linux-gnu, ISA: x86_64 or arm64)
#
# Runs in the tree the runtime is installed in (make-android-runtime.sh), before it is packed: the
# code is part of the component, signed with it, and the apps can only read it. It is made for every
# processor of the architecture, not for the one it is built on, and ART maps it at another address
# at every start (its default, -Xrelocate).
set -eu
LIBDIR=${1:?the library directory} ISA=${2:?x86_64 or arm64}
CORE=$LIBDIR/java/dex/art FRAMEWORK=$LIBDIR/java/dex/android_translation_layer
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
fail() { echo "boot-image: $*" >&2; exit 1; }

# (first: the image ART's own build installed may be compiled for another place, and ART, asked with it, ended there)
rm -rf "$CORE/oat" "$FRAMEWORK/oat"
# the core libraries in ART's own order
cat >"$W/Path.java" <<'JAVA'
public class Path {
  public static void main(String[] args) { System.out.println("path " + System.getProperty("java.boot.class.path")); }
}
JAVA
(cd "$W" && javac --release 8 Path.java && dx --dex --output=path.dex Path.class) >"$W/log" 2>&1 \
  || { cat "$W/log" >&2; fail "javac or dx"; }
mkdir -p "$W/data/dalvik-cache"
path=$(HOME="$W/data" ANDROID_DATA="$W/data" dalvikvm -cp "$W/path.dex" Path 2>"$W/log" | sed -n 's/^path //p')
[ -n "$path" ] || { tail -20 "$W/log" >&2; fail "ART does not say what its core libraries are"; }

compile() { dex2oat --host --instruction-set="$ISA" --instruction-set-variant=default "$@" >"$W/log" 2>&1 || { tail -20 "$W/log" >&2; fail "dex2oat"; }; }
set --
for jar in $(echo "$path" | tr : ' '); do
  [ -f "$jar" ] || fail "no $jar"
  set -- "$@" "--dex-file=$jar" "--dex-location=$jar"
done
mkdir -p "$CORE/oat/$ISA" "$FRAMEWORK/oat/$ISA"
compile --image="$CORE/oat/$ISA/boot.art" --oat-file="$CORE/oat/$ISA/boot.oat" --base=0xc000000 "$@"
# (its place is written differently by every program that loads it: named without the folder it fits all)
compile --boot-image="$CORE/oat/boot.art" --dex-file="$FRAMEWORK/api-impl.jar" --dex-location=api-impl.jar \
  --oat-file="$FRAMEWORK/oat/$ISA/api-impl.odex"
[ -s "$CORE/oat/$ISA/boot.art" ] && [ -s "$FRAMEWORK/oat/$ISA/api-impl.odex" ] || fail "nothing made"
echo "boot-image: $(find "$CORE/oat" "$FRAMEWORK/oat" -type f | wc -l) files, $(du -shc "$CORE/oat" "$FRAMEWORK/oat" | tail -1 | cut -f1)"
