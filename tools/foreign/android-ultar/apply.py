#!/usr/bin/env python3
"""Ultar OS additions to the Android Translation Layer (ATL).

    apply.py ATL_SOURCE_DIR

Adds android/atl/UltarSystem.java and wires it in at four places, each found by the line
it follows. A place that is not found is an error: a new ATL version is then looked at by
a person, nothing is patched half. Running it twice changes nothing.
See docs/integration/ultar-foreign.md, "Android permissions".
"""
import pathlib
import shutil
import sys

MARK = "android.atl.UltarSystem"


def fail(text):
    sys.exit("android-ultar: " + text)


def edit(path, steps):
    """steps: (anchor substring, lines to insert after it, replace the following line?)"""
    lines = path.read_text(encoding="utf-8").split("\n")
    if any(MARK in l or "UltarSystem.java" in l for l in lines):
        return
    for anchor, added, replace_next in steps:
        at = [i for i, l in enumerate(lines) if anchor in l]
        if len(at) != 1:
            fail("%s: %d places for %r (expected one)" % (path.name, len(at), anchor))
        i = at[0]
        if replace_next:
            del lines[i + 1]
        lines[i + 1:i + 1] = added
    path.write_text("\n".join(lines), encoding="utf-8")


def main():
    if len(sys.argv) != 2:
        fail("usage: apply.py ATL_SOURCE_DIR")
    api = pathlib.Path(sys.argv[1]) / "src" / "api-impl"
    here = pathlib.Path(__file__).resolve().parent
    if not (api / "android" / "atl").is_dir():
        fail("no ATL source tree at " + sys.argv[1])
    shutil.copyfile(here / "UltarSystem.java", api / "android" / "atl" / "UltarSystem.java")
    edit(api / "meson.build", [
        ("'android/atl/ATLPaths.java',", ["\t'android/atl/UltarSystem.java',"], False),
    ])
    edit(api / "android" / "content" / "pm" / "PackageManager.java", [
        ("public int checkPermission(String permName, String pkgName) {", [
            "\t\t// Ultar OS: the person decides (asked in the system dialog, changed in the settings)",
            "\t\tif (android.atl.UltarSystem.enabled() && android.atl.UltarSystem.decides(permName))",
            "\t\t\treturn android.atl.UltarSystem.granted(permName) ? PERMISSION_GRANTED : PERMISSION_DENIED;",
        ], False),
    ])
    activity = api / "android" / "app" / "Activity.java"
    steps = [
        ("public void requestPermissions(String[] permissions, int requestCode) {", [
            "\t\tandroid.atl.UltarSystem.request(this, permissions, requestCode);",
        ], True),
    ]
    if "onRequestPermissionsResult(" not in activity.read_text(encoding="utf-8"):
        steps.append(("public boolean shouldShowRequestPermissionRationale(String permission) {", [
            "\t\treturn false;",
            "\t}",
            "",
            "\tpublic void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {",
        ], True))
    edit(activity, steps)
    edit(api / "android" / "app" / "NotificationManager.java", [
        ("public void notify(String tag, int id, Notification notification) {", [
            "\t\tif (android.atl.UltarSystem.enabled()) { // Ultar OS: the system's notification service",
            "\t\t\tandroid.atl.UltarSystem.notify(tag, id, notification.title, notification.text);",
            "\t\t\treturn;",
            "\t\t}",
        ], False),
        ("public void cancel(String tag, final int id) {", [
            "\t\tif (android.atl.UltarSystem.enabled()) {",
            "\t\t\tandroid.atl.UltarSystem.cancel(tag, id);",
            "\t\t\treturn;",
            "\t\t}",
        ], False),
        ("public boolean areNotificationsEnabled() {", [
            "\t\tif (android.atl.UltarSystem.enabled())",
            "\t\t\treturn android.atl.UltarSystem.granted(\"android.permission.POST_NOTIFICATIONS\");",
        ], False),
    ])
    print("android-ultar: applied")


if __name__ == "__main__":
    main()
