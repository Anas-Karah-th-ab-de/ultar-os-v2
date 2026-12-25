#!/bin/sh
# The Android test app of tools/foreign/android-e2e.sh and tools/kern-test/android-kern.sh: Gravity Defied
# (org.happysanta.gd, GPL-2.0, a Java app, APK signature v2) from ATL's set of test apps, pinned and checked.
#
#   tools/foreign/android-testapp.sh DIR     DIR: the checkout of the set (fetched from gitlab.com when missing)
#
# Prints the app's file on the last line.
set -eu
fail() { echo "android-testapp: $*" >&2; exit 1; }
DIR=${1:?the directory for the test apps}
COMMIT=061e32a3172c8167b1746768d098f0e62d8f564b
FILE=org.happysanta.gd_29.apk
SHA256=0786257ce7e5bd3a3777372bf75fb2ade287ac892fffe16bfaf3ca91b76dd675
if [ ! -f "$DIR/$FILE" ]; then
  git clone -q https://gitlab.com/android_translation_layer/atl_test_apks.git "$DIR" || fail "gitlab.com: no test apps"
  git -C "$DIR" checkout -q "$COMMIT" || fail "commit $COMMIT"
fi
echo "$SHA256  $DIR/$FILE" | sha256sum -c --quiet - >&2 || fail "$FILE is not the expected file"
echo "$DIR/$FILE"
