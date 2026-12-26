#!/usr/bin/env python3
"""Ultar OS additions to the Android Translation Layer (ATL) and its runtime (ART).

    apply.py ATL_SOURCE_DIR ART_SOURCE_DIR

Adds android/atl/UltarSystem.java and UltarDevices.java and wires the permissions, the
notifications, the name in the window's title, the language of the texts, the version of Android
and the life of the fragments in, each place found by the line it follows; the programs of ATL and
ART ask for room below 2 GiB first of all (ROOM). A place that is not found is an error: a new version is then looked at by a
person, nothing is patched half. Running it twice changes nothing.

The position (LocationManager.getLastKnownLocation), the contacts (ContentResolver.query)
and the camera (android.hardware.Camera, which ATL has only as an empty class: ours takes
its place) are wired in only where ATL has exactly the place and the classes they need
(BRIDGES); otherwise that bridge is left out and named on the output ("NOT WIRED") – the
system then keeps answering the app as before. check.py applies this file to a stand-in
tree with the same places and compiles the result; built against the pinned ATL (commit
b87f0455) all three are wired in (26.12.2026).
See docs/archiv/integration/ultar-foreign.md, "Android permissions" and "Camera, location,
contacts".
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


# ATL's Location has no setters for height, speed, course and time: its own constructor
# with all seven values is used (accuracy unknown: 0, Android's word for "none").
LOCATION_STEP = ("public Location getLastKnownLocation(String provider) {", [
    "\t\tif (android.atl.UltarSystem.enabled()) { // Ultar OS: the system's position, only for the app the person allowed",
    "\t\t\tdouble[] ultarFix = android.atl.UltarDevices.location();",
    "\t\t\tif (ultarFix == null)",
    "\t\t\t\treturn null;",
    "\t\t\treturn new Location(ultarFix[0], ultarFix[1], ultarFix[2], Double.isNaN(ultarFix[3]) ? 0 : ultarFix[3], ultarFix[4], ultarFix[5], (long)ultarFix[6]);",
    "\t\t}",
], False)

CONTACTS_STEP = ("public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {", [
    "\t\tif (android.atl.UltarContacts.handles(uri)) // Ultar OS: the person's contacts, read only",
    "\t\t\treturn android.atl.UltarContacts.query(uri, projection, selection, selectionArgs);",
], False)

# The camera: ATL's class is empty (open() answers null). Ours takes its place – only while
# ATL's is still that empty class (the step's first text is its mark, never inserted after).
CAMERA_STEP = ("public static int getNumberOfCameras() { return 0; }", None, False)

# An app looks for the camera feature before it asks for the permission.
CAMERA_FEATURE_STEP = ("public boolean hasSystemFeature(String name) {", [
    "\t\tif (android.atl.UltarSystem.enabled() && (\"android.hardware.camera\".equals(name) || \"android.hardware.camera.any\".equals(name))) // Ultar OS: the system's camera",
    "\t\t\treturn android.hardware.Camera.getNumberOfCameras() > 0;",
], False)

# name, file that gets the step, the step (lines None: our file of the same name takes the
# file's place), what ATL must have for it (file, text), an extra class of ours
BRIDGES = [
    ("location", "android/location/LocationManager.java", LOCATION_STEP, [
        ("android/location/Location.java", "public Location(double latitude,"),
        ("android/location/Location.java", "double bearing,"),
        ("android/location/Location.java", "long timestamp) {"),
    ], None),
    ("contacts", "android/content/ContentResolver.java", CONTACTS_STEP, [
        ("android/database/MatrixCursor.java", "public MatrixCursor(String[] columnNames)"),
        ("android/database/MatrixCursor.java", "public void addRow(Object[] columnValues)"),
        ("android/net/Uri.java", "getAuthority()"),
        ("android/net/Uri.java", "getLastPathSegment()"),
    ], "UltarContacts.java"),
    ("camera", "android/hardware/Camera.java", CAMERA_STEP, [
        ("android/graphics/BitmapFactory.java", "public static Bitmap decodeByteArray(byte[] data, int offset, int length)"),
        ("android/graphics/Bitmap.java", "public static Bitmap createScaledBitmap(Bitmap src, int dstWidth, int dstHeight, boolean filter)"),
        ("android/graphics/Bitmap.java", "public void getPixels(int[] pixels, int offset, int stride, int x, int y, int width, int height)"),
        ("android/graphics/Canvas.java", "public void drawBitmap(Bitmap bitmap, Rect src, Rect dst, Paint paint)"),
        ("android/graphics/Canvas.java", "public int getWidth()"),
        ("android/graphics/Canvas.java", "public int getHeight()"),
        ("android/graphics/Rect.java", "class Rect"),
        ("android/graphics/Paint.java", "class Paint"),
        ("android/graphics/SurfaceTexture.java", "class SurfaceTexture"),
        ("android/view/SurfaceHolder.java", "public Canvas lockCanvas();"),
        ("android/view/SurfaceHolder.java", "public void unlockCanvasAndPost(Canvas canvas);"),
        ("android/view/SurfaceHolder.java", "public Rect getSurfaceFrame();"),
        ("android/os/Handler.java", "public final boolean post(Runnable r)"),
        ("android/os/Looper.java", "public static Looper getMainLooper()"),
        ("android/content/pm/PackageManager.java", CAMERA_FEATURE_STEP[0]),
    ], "UltarCamera.java"),
]


def missing(api, target, step, needs):
    """Why a bridge cannot be wired into this ATL (None: it can)."""
    for name, text in [(target, step[0])] + needs:
        path = api / name
        if not path.is_file():
            return "no " + name
        found = path.read_text(encoding="utf-8").count(text)
        # a place that gets lines must be there exactly once
        if found == 0 or (found != 1 and (name == target or text == CAMERA_FEATURE_STEP[0])):
            return "%s: %d places for %r" % (name, found, text)
    return None


def bridges(api, here):
    """Wires each bridge whose places exist; the names of the wired and the left out."""
    wired, left = [], []
    extra = []
    for name, target, step, needs, java in BRIDGES:
        why = missing(api, target, step, needs)
        if (api / target).is_file() and "android.atl.Ultar" in (api / target).read_text(encoding="utf-8"):
            wired.append(name)  # applied before
            continue
        if why:
            left.append("%s (%s)" % (name, why))
            continue
        if step[1] is None:
            shutil.copyfile(here / pathlib.Path(target).name, api / target)
        else:
            edit(api / target, [step])
        if java:
            shutil.copyfile(here / java, api / "android" / "atl" / java)
            extra.append("\t'android/atl/%s'," % java)
        wired.append(name)
    return wired, left, extra


# Where a program of ATL or ART begins, before its first thread. ART keeps its code and its heap
# below 2 GiB. A machine with less than 4 GiB of memory has 252 MiB there open to every program, too
# little for both; who insists on an address in the rest gets it in a view of its own (kernel,
# vmplace.rs `own_view_first`). Everywhere else this changes nothing.
def room(pointer):
    return [
        "\t// Ultar OS: room below 2 GiB (tools/foreign/android-ultar/apply.py, android.atl.UltarSystem)",
        "\tvoid *ultar_room = mmap(%s, 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | 0x100000 /* MAP_FIXED_NOREPLACE */, -1, 0);" % pointer,
        "\tif (ultar_room != MAP_FAILED)",
        "\t\tmunmap(ultar_room, 4096);",
    ]


def title(api):
    """A window that the app gave no title carries the app's name, not its package's (OFFEN-PLAN
    2.23): from the moment it appears (main.c), and when the activity starts (Window). ATL took
    the name from the resources only; many apps write it into the manifest itself."""
    edit(api / "android" / "app" / "Application.java", [
        ("String get_app_label() {", ["\t\treturn android.atl.UltarSystem.title(this);"], True),
    ])
    edit(api / "android" / "view" / "Window.java", [
        ("public void setTitle(CharSequence title) {", [
            "\t\tset_title(native_window, title != null ? title.toString() : android.atl.UltarSystem.title(context));",
        ], True),
    ])
    edit(api.parent / "main-executable" / "main.c", [
        ("gtk_window_set_title(GTK_WINDOW(window), package_name);", [
            "\tif (!d->apk_instrumentation_class) { // Ultar OS: the app's name (android.atl.UltarSystem.title)",
            "\t\tjstring app_name = J__Application__get_app_label(env, application_object);",
            "\t\tif ((*env)->ExceptionCheck(env))",
            "\t\t\t(*env)->ExceptionClear(env);",
            "\t\telse if (app_name)",
            "\t\t\tgtk_window_set_title(GTK_WINDOW(window), _CSTRING(app_name));",
            "\t}",
        ], False),
        ("#include <dlfcn.h>", ["#include <sys/mman.h>"], False),
        ("\tpregrow_stack();", room("(void *)0x10000000"), False),
    ])


def language(api):
    """An app's texts are those of the device's language, which ART has from the start program
    (user.locale). ATL began every configuration with English, and its native half dropped the
    language it was given: every app spoke English."""
    edit(api / "android" / "content" / "res" / "Configuration.java", [
        ("\t\tmcc = mnc = 0;", ["\t\tlocale = Locale.getDefault(); // Ultar OS: the device's (android.atl.UltarSystem)"], True),
    ])
    edit(api.parent / "api-impl-jni" / "android_content_res_AssetManager.c", [
        ("jint screenLayout, jint uiMode, jint majorVersion)", [
            "{",
            "\t// Ultar OS: \"de-DE\" or \"ar\" as Resources.java writes it (android.atl.UltarSystem); any other form: no language",
            "\tchar language[2] = {0}, country[2] = {0};",
            "\tconst char *name = locale ? (*env)->GetStringUTFChars(env, locale, NULL) : NULL;",
            "\tsize_t length = name ? strlen(name) : 0;",
            "\tif (length == 2 || (length > 2 && name[2] == '-'))",
            "\t\tmemcpy(language, name, 2);",
            "\tif (language[0] && length == 5)",
            "\t\tmemcpy(country, name + 3, 2);",
            "\tif (name)",
            "\t\t(*env)->ReleaseStringUTFChars(env, locale, name);",
        ], True),
        ("\t\t.mnc = mnc,", [
            "\t\t.language = {language[0], language[1]},",
            "\t\t.country = {country[0], country[1]},",
        ], False),
    ])


def version(api):
    """An app made for Android 9 (API 28) or newer finds Android 9, or the oldest version it runs on if that is newer.
    ATL told every app its oldest one: pictures an app of today keeps for newer versions only were not there, and it
    ended. Beyond 28 the apps with androidx learn their own state in a way ATL does not know, and one made for less
    meets places its old libraries look for and ATL does not have: that one goes on finding its oldest."""
    edit(api / "android" / "atl" / "EarlyPackageParser.java", [
        ('parser.getName().equals("uses-sdk")) {', [
            "\t\t\t\t\t\tint least = 0; // Ultar OS (android.atl.UltarSystem)",
            "\t\t\t\t\t\tfor (int i = 0; i < parser.getAttributeCount(); i++)",
            '\t\t\t\t\t\t\tif (parser.getAttributeName(i).equals("targetSdkVersion") && parser.getAttributeIntValue(i, 0) >= 28)',
            "\t\t\t\t\t\t\t\tleast = 28;",
        ], False),
        ('if (parser.getAttributeName(i).equals("minSdkVersion")) {', [
            "\t\t\t\t\t\t\t\treturn Math.max(parser.getAttributeIntValue(i, def), least);",
        ], True),
    ])


def lifecycle(api):
    """A fragment follows its activity: that this one is created, started and resumed it hears when the activity is
    that far. ATL told it everything at once, while the activity was still being created. The apps with androidx of
    2019 to 2021 learn their own state from such a fragment and ended at the start ("Restarter must be created only
    during owner's initialization stage"). The steps for Activity.java."""
    edit(api / "android" / "app" / "FragmentTransaction.java", [
        ("\t\tfragment.onViewCreated(fragment.view, null);", ["\t\tif (activity.ultarStage >= 1) // Ultar OS (android.atl.UltarSystem): else the activity tells it"], False),
        ("\t\tfragment.onActivityCreated(null);", ["\t\tif (activity.ultarStage >= 2)"], False),
        ("\t\tfragment.onStart();", ["\t\tif (activity.ultarStage >= 3)"], False),
    ])
    said = {"onPostCreate": 1, "onStart": 2, "onResume": 3, "onPause": 2, "onStop": 1, "onDestroy": 0}
    steps = [('"- %s - yay!"' % name, ["\t\tultarStage = %d;" % stage], False) for name, stage in said.items()]
    steps[0][1].extend(["\t\tfor (Fragment fragment : new ArrayList<>(fragments))", "\t\t\tfragment.onActivityCreated(null);"])
    return steps + [("List<Fragment> fragments = new ArrayList<>();", [
        "\tint ultarStage = 0; // Ultar OS: how far this activity is (1 created, 2 started, 3 resumed)",
    ], False)]


def main():
    if len(sys.argv) != 3:
        fail("usage: apply.py ATL_SOURCE_DIR ART_SOURCE_DIR")
    api = pathlib.Path(sys.argv[1]) / "src" / "api-impl"
    dalvikvm = pathlib.Path(sys.argv[2]) / "art" / "dalvikvm" / "dalvikvm.cc"
    if not dalvikvm.is_file():
        fail("no ART source tree at " + sys.argv[2])
    here = pathlib.Path(__file__).resolve().parent
    if not (api / "android" / "atl").is_dir():
        fail("no ATL source tree at " + sys.argv[1])
    for java in ("UltarSystem.java", "UltarDevices.java"):
        shutil.copyfile(here / java, api / "android" / "atl" / java)
    # before the files below get their mark: a bridge is wired once
    wired, left, extra = bridges(api, here)
    edit(api / "meson.build", [
        ("'android/atl/ATLPaths.java',", ["\t'android/atl/UltarSystem.java',", "\t'android/atl/UltarDevices.java',"] + extra, False),
    ])
    edit(api / "android" / "content" / "pm" / "PackageManager.java", [
        ("public int checkPermission(String permName, String pkgName) {", [
            "\t\t// Ultar OS: the person decides (asked in the system dialog, changed in the settings)",
            "\t\tif (android.atl.UltarSystem.enabled() && android.atl.UltarSystem.decides(permName))",
            "\t\t\treturn android.atl.UltarSystem.granted(permName) ? PERMISSION_GRANTED : PERMISSION_DENIED;",
        ], False),
    ] + ([CAMERA_FEATURE_STEP] if "camera" in wired else []))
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
    edit(activity, steps + lifecycle(api))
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
    title(api)
    language(api)
    version(api)
    edit(dalvikvm, [
        ("#include <signal.h>", ["#include <sys/mman.h>"], False),
        ("int main(int argc, char** argv) {", room("reinterpret_cast<void*>(0x10000000)"), False),
    ])
    print("android-ultar: applied; bridges wired: " + (", ".join(wired) or "none"))
    for name in left:
        print("android-ultar: NOT WIRED: " + name)


if __name__ == "__main__":
    main()
