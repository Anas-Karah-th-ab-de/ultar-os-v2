#!/bin/sh
# Builds the permission test app of tools/foreign/android-e2e.sh.
#   build.sh SDK OUT_APK     SDK: an Android SDK with build-tools and a platform (android.jar)
# The APK is signed (APK Signature Scheme v2) with a key made for this build and thrown away.
set -eu
SDK=${1:?SDK} OUT=${2:?OUT_APK}
HERE=$(cd "$(dirname "$0")" && pwd)
fail() { echo "asktest: $*" >&2; exit 1; }
BT=$(ls -d "$SDK"/build-tools/[0-9]* 2>/dev/null | sort -V | tail -1)
JAR=$(ls "$SDK"/platforms/android-*/android.jar 2>/dev/null | sort -V | tail -1)
[ -x "$BT/d8" ] && [ -x "$BT/aapt2" ] && [ -x "$BT/apksigner" ] && [ -x "$BT/zipalign" ] || fail "no build-tools in $SDK"
[ -f "$JAR" ] || fail "no platform (android.jar) in $SDK"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/classes" "$W/dex"
javac -nowarn -source 8 -target 8 -cp "$JAR" -d "$W/classes" \
  "$HERE/src/tech/codecraft/ultar/asktest/Main.java" 2>"$W/javac.log" || { cat "$W/javac.log"; fail "javac"; }
"$BT/d8" --min-api 23 --lib "$JAR" --output "$W/dex" $(find "$W/classes" -name '*.class') || fail "d8"
"$BT/aapt2" link -o "$W/unsigned.apk" -I "$JAR" --manifest "$HERE/AndroidManifest.xml" || fail "aapt2"
(cd "$W/dex" && zip -q "$W/unsigned.apk" classes.dex)
"$BT/zipalign" -f 4 "$W/unsigned.apk" "$W/aligned.apk" || fail "zipalign"
keytool -genkeypair -keystore "$W/key.jks" -storepass ultartest -keypass ultartest -alias t \
  -keyalg RSA -keysize 2048 -validity 30 -dname "CN=Ultar Asktest" >/dev/null 2>&1 || fail "keytool"
"$BT/apksigner" sign --ks "$W/key.jks" --ks-pass pass:ultartest --key-pass pass:ultartest \
  --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled false \
  --out "$OUT" "$W/aligned.apk" || fail "apksigner"
echo "asktest: $OUT"
