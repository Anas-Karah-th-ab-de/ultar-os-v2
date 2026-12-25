#!/bin/sh
# Builds the permission test app of tools/foreign/android-e2e.sh, or another one that lies like it.
#   build.sh SDK OUT_APK [APP]   SDK: an Android SDK with build-tools and a platform (android.jar); APP: the folder with
#                                AndroidManifest.xml, src and, if it has any, res (default: this one)
# The APK is signed (APK Signature Scheme v2) with a key made for this build and thrown away.
set -eu
SDK=${1:?SDK} OUT=${2:?OUT_APK}
HERE=${3:-$(cd "$(dirname "$0")" && pwd)}
fail() { echo "asktest: $*" >&2; exit 1; }
BT=$(ls -d "$SDK"/build-tools/[0-9]* 2>/dev/null | sort -V | tail -1)
JAR=$(ls "$SDK"/platforms/android-*/android.jar 2>/dev/null | sort -V | tail -1)
[ -x "$BT/d8" ] && [ -x "$BT/aapt2" ] && [ -x "$BT/apksigner" ] && [ -x "$BT/zipalign" ] || fail "no build-tools in $SDK"
[ -f "$JAR" ] || fail "no platform (android.jar) in $SDK"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/classes" "$W/dex" "$W/gen"
RES=""
if [ -d "$HERE/res" ]; then "$BT/aapt2" compile --dir "$HERE/res" -o "$W/res.zip" || fail "aapt2 compile"; RES="$W/res.zip"; fi
"$BT/aapt2" link -o "$W/unsigned.apk" -I "$JAR" --manifest "$HERE/AndroidManifest.xml" --java "$W/gen" $RES || fail "aapt2"
# shellcheck disable=SC2046 # one word per file
javac -nowarn -source 8 -target 8 -encoding UTF-8 -cp "$JAR" -d "$W/classes" $(find "$HERE/src" "$W/gen" -name '*.java') \
  2>"$W/javac.log" || { cat "$W/javac.log"; fail "javac"; }
"$BT/d8" --min-api 23 --lib "$JAR" --output "$W/dex" $(find "$W/classes" -name '*.class') || fail "d8"
(cd "$W/dex" && zip -q "$W/unsigned.apk" classes.dex)
"$BT/zipalign" -f 4 "$W/unsigned.apk" "$W/aligned.apk" || fail "zipalign"
keytool -genkeypair -keystore "$W/key.jks" -storepass ultartest -keypass ultartest -alias t \
  -keyalg RSA -keysize 2048 -validity 30 -dname "CN=Ultar Asktest" >/dev/null 2>&1 || fail "keytool"
"$BT/apksigner" sign --ks "$W/key.jks" --ks-pass pass:ultartest --key-pass pass:ultartest \
  --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled false \
  --out "$OUT" "$W/aligned.apk" || fail "apksigner"
echo "asktest: $OUT"
