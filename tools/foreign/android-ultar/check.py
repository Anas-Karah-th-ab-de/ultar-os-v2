#!/usr/bin/env python3
"""Checks the Java of this directory and apply.py without ATL.

    check.py            (needs javac and java)

It builds a stand-in tree with the places apply.py looks for (written like the pinned ATL
sources where those were read: Location, LocationManager, the empty Camera,
hasSystemFeature), applies apply.py to it twice, compiles everything as Java 8 and plays
the system on the other end: the line to the system (standard output and input) and the
camera service (the bytes of system/services/ultar-camerad/src/proto.rs, over pipes).

It shows that the classes and the patched places compile as Java, that the position, the
contacts and the camera's pictures are read strictly, that Camera hands the app what
the service sent (preview in NV21, photo as the camera's JPEG, refusal, in use, taken
back), that a window without a title carries the app's name, and that an app's texts are looked
up in the device's language. It does not show that they fit the Android Translation Layer: that
is the build of tools/foreign/make-android-runtime.sh.
"""
import hashlib
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading

TREE = {
    "meson.build": "srcs = [\n\t'android/atl/ATLPaths.java',\n\t'android/hardware/Camera.java',\n]\n",
    "android/atl/ATLPaths.java": "package android.atl; public class ATLPaths {}",
    "android/atl/ProbeDoor.java": """package android.atl;
public class ProbeDoor {
	static int n;
	/** The camera service of the check: a pair of pipes per connection. */
	public static void use(final String dir) {
		UltarCamera.door = new UltarCamera.Door() {
			public UltarCamera.Wire open() throws java.io.IOException {
				int i = ++n;
				final java.io.FileOutputStream out = new java.io.FileOutputStream(dir + "/to." + i);
				final java.io.FileInputStream in = new java.io.FileInputStream(dir + "/from." + i);
				return new UltarCamera.Wire() {
					public java.io.InputStream in() { return in; }
					public java.io.OutputStream out() { return out; }
					public void close() { try { out.close(); } catch (java.io.IOException e) {} }
				};
			}
		};
	}
}""",
    # the window's title: ATL's own answer is the package (Window), or resources only (Application)
    "../main-executable/main.c": """#include <dlfcn.h>
	if (!d->apk_instrumentation_class)
		gtk_window_set_title(GTK_WINDOW(window), package_name);
	gtk_window_set_default_size(GTK_WINDOW(window), d->window_width, d->window_height);
static void pregrow_stack()
	pregrow_stack();
""",
    # ART's own program, as it is there
    "../../../art/art/dalvikvm/dalvikvm.cc": """#include <signal.h>
#include <stdio.h>
static int dalvikvm(int argc, char** argv) { return argc == 1 && argv[0] != nullptr ? 42 : 1; }
int main(int argc, char** argv) {
  return dalvikvm(argc, argv);
}
""",
    "android/content/Context.java": """package android.content;
public class Context {
	public android.content.pm.ApplicationInfo app = new android.content.pm.ApplicationInfo();
	public android.content.pm.ApplicationInfo getApplicationInfo() { return app; }
	public android.content.pm.PackageManager getPackageManager() { return new android.content.pm.PackageManager(); }
	public String getPackageName() { return "org.example.app"; }
}""",
    "android/content/pm/ApplicationInfo.java": """package android.content.pm;
public class ApplicationInfo {
	public int labelRes;
	public CharSequence nonLocalizedLabel;
	public CharSequence loadLabel(PackageManager pm) {
		if (nonLocalizedLabel != null) return nonLocalizedLabel;
		if (labelRes != 7) throw new android.content.res.Resources.NotFoundException();
		return "Rechner";
	}
}""",
    "android/content/res/Resources.java": "package android.content.res; public class Resources { public static class NotFoundException extends RuntimeException {} }",
    # the language of an app's texts: English whatever the device speaks, and lost on the way to the native half
    "android/content/res/Configuration.java": """package android.content.res;
import java.util.Locale;
public class Configuration {
	public int mcc, mnc;
	public Locale locale;
	public Configuration() { setToDefaults(); }
	public void setToDefaults() {
		mcc = mnc = 0;
		locale = new Locale("en", "US");
	}
}""",
    "../api-impl-jni/android_content_res_AssetManager.c": """#include <string.h>
#include "stand-in.h"
JNIEXPORT void JNICALL Java_android_content_res_AssetManager_setConfiguration(
    JNIEnv *env, jobject this, jint mcc, jint mnc, jstring locale,
    jint screenLayout, jint uiMode, jint majorVersion)
{
	const struct ResTable_config config = {
		.mcc = mcc,
		.mnc = mnc,
		.sdkVersion = majorVersion
	};
	AssetManager_setConfiguration(&config);
}
""",
    "android/app/Application.java": """package android.app;
public class Application extends android.content.Context {
	String get_app_label() {
		return getString(app.labelRes);
	}
	public String label() { return get_app_label(); }
	String getString(int id) { throw new IllegalStateException(); }
}""",
    "android/view/Window.java": """package android.view;
import android.content.Context;
public class Window {
	public String shown;
	private long native_window;
	private Context context;
	public Window(Context context) { this.context = context; }
	public void setTitle(CharSequence title) {
		set_title(native_window, title != null ? title.toString() : context.getPackageName());
	}
	private void set_title(long native_window, String title) { shown = title; }
}""",
    "android/app/Activity.java": """package android.app;
public class Activity extends android.content.Context {
	public void runOnUiThread(Runnable r) {}
	public void requestPermissions(String[] permissions, int requestCode) {
		throw new UnsupportedOperationException();
	}
	public boolean shouldShowRequestPermissionRationale(String permission) {
		return false;
	}
}""",
    "android/app/Notification.java": "package android.app; public class Notification { public String title, text; }",
    "android/app/NotificationManager.java": """package android.app;
public class NotificationManager {
	public void notify(String tag, int id, Notification notification) {
	}
	public void cancel(String tag, final int id) {
	}
	public boolean areNotificationsEnabled() {
		return true;
	}
}""",
    "android/content/pm/PackageManager.java": """package android.content.pm;
public class PackageManager {
	public static final int PERMISSION_GRANTED = 0, PERMISSION_DENIED = -1;
	public int checkPermission(String permName, String pkgName) {
		return PERMISSION_DENIED;
	}
	public boolean hasSystemFeature(String name) {
		switch (name) {
			default:
				return false;
		}
	}
}""",
    "android/content/ContentResolver.java": """package android.content;
import android.database.Cursor;
import android.net.Uri;
public class ContentResolver {
	public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
		return null;
	}
}""",
    "android/database/Cursor.java": "package android.database; public interface Cursor {}",
    "android/database/MatrixCursor.java": "package android.database; public class MatrixCursor implements Cursor { public final java.util.ArrayList<Object[]> rows = new java.util.ArrayList<Object[]>(); public MatrixCursor(String[] columnNames) {} public void addRow(Object[] columnValues) { rows.add(columnValues); } }",
    "android/net/Uri.java": "package android.net; public class Uri { final String a, l; public Uri(String a, String l) { this.a = a; this.l = l; } public String getAuthority() { return a; } public String getLastPathSegment() { return l; } public String toString() { return a + '/' + l; } }",
    # as in the pinned ATL: no setters for height, speed, course and time
    "android/location/Location.java": """package android.location;
public class Location {
	private double latitude, longitude, altitude, accuracy, speed, bearing;
	private long timestamp;
	public Location(String provider) {}
	/* for internal use */
	public Location(double latitude,
	                double longitude,
	                double altitude,
	                double accuracy,
	                double speed,
	                double bearing,
	                long timestamp) {
		this.latitude = latitude;
		this.longitude = longitude;
		this.altitude = altitude;
		this.accuracy = accuracy;
		this.speed = speed;
		this.bearing = bearing;
		this.timestamp = timestamp;
	}
	public void setLatitude(double latitude) { this.latitude = latitude; }
	public void setLongitude(double longitude) { this.longitude = longitude; }
	public void setAccuracy(float accuracy) { this.accuracy = accuracy; }
	public String toString() { return latitude + " " + longitude + " " + altitude + " " + accuracy + " " + speed + " " + bearing + " " + timestamp; }
}""",
    "android/location/LocationManager.java": """package android.location;
public class LocationManager {
	public Location getLastKnownLocation(String provider) {
		return null;
	}
}""",
    # the pinned ATL's class, whole
    "android/hardware/Camera.java": """package android.hardware;

public class Camera {

	public interface PreviewCallback {}

	public interface AutoFocusCallback {}

	public interface ErrorCallback {}

	public static int getNumberOfCameras() { return 0; }

	public static Camera open() {
		return null;
	}

	public static Camera open(int cameraId) {
		return null;
	}

	public void setErrorCallback(ErrorCallback callback) {}
}
""",
    # a "picture" of the check: FF D8, width, height (two bytes each), red, green, blue
    "android/graphics/BitmapFactory.java": """package android.graphics;
public class BitmapFactory {
	public static Bitmap decodeByteArray(byte[] data, int offset, int length) {
		if (length < 9 || (data[offset] & 0xff) != 0xff || (data[offset + 1] & 0xff) != 0xd8) return null;
		int w = (data[offset + 2] & 0xff) << 8 | (data[offset + 3] & 0xff), h = (data[offset + 4] & 0xff) << 8 | (data[offset + 5] & 0xff);
		return new Bitmap(w, h, 0xff000000 | (data[offset + 6] & 0xff) << 16 | (data[offset + 7] & 0xff) << 8 | (data[offset + 8] & 0xff));
	}
}""",
    "android/graphics/Bitmap.java": """package android.graphics;
public class Bitmap {
	final int w, h, color;
	Bitmap(int w, int h, int color) { this.w = w; this.h = h; this.color = color; }
	public int getWidth() { return w; }
	public int getHeight() { return h; }
	public static Bitmap createScaledBitmap(Bitmap src, int dstWidth, int dstHeight, boolean filter) { return new Bitmap(dstWidth, dstHeight, src.color); }
	public void getPixels(int[] pixels, int offset, int stride, int x, int y, int width, int height) { java.util.Arrays.fill(pixels, color); }
}""",
    "android/graphics/Canvas.java": """package android.graphics;
public class Canvas {
	public String drawn = "";
	public void drawBitmap(Bitmap bitmap, Rect src, Rect dst, Paint paint) { drawn = bitmap.getWidth() + "x" + bitmap.getHeight() + " into " + dst.width() + "x" + dst.height(); }
	public int getWidth() { return 0; }
	public int getHeight() { return 0; }
}""",
    "android/graphics/Rect.java": "package android.graphics; public class Rect { public int left, top, right, bottom; public Rect(int l, int t, int r, int b) { left = l; top = t; right = r; bottom = b; } public final int width() { return right - left; } public final int height() { return bottom - top; } }",
    "android/graphics/Paint.java": "package android.graphics; public class Paint {}",
    "android/graphics/SurfaceTexture.java": "package android.graphics; public class SurfaceTexture {}",
    "android/view/SurfaceHolder.java": """package android.view;
import android.graphics.Canvas;
import android.graphics.Rect;
public interface SurfaceHolder {
	public Canvas lockCanvas();
	public void unlockCanvasAndPost(Canvas canvas);
	public Rect getSurfaceFrame();
}""",
    "android/os/Looper.java": "package android.os; public class Looper { static final Looper MAIN = new Looper(); public static Looper getMainLooper() { return MAIN; } }",
    "android/os/Handler.java": "package android.os; public class Handler { public Handler(Looper looper) {} public final boolean post(Runnable r) { r.run(); return true; } }",
    "android/system/ErrnoException.java": "package android.system; public class ErrnoException extends Exception {}",
    "android/system/OsConstants.java": "package android.system; public class OsConstants { public static final int AF_UNIX = 1, SOCK_STREAM = 1, SHUT_RDWR = 2; }",
    "android/system/UnixSocketAddress.java": "package android.system; public final class UnixSocketAddress extends java.net.SocketAddress { public static UnixSocketAddress createFileSystem(String path) { return new UnixSocketAddress(); } }",
    "android/system/Os.java": """package android.system;
import java.io.FileDescriptor;
public final class Os {
	public static FileDescriptor socket(int domain, int type, int protocol) throws ErrnoException { throw new ErrnoException(); }
	public static void connect(FileDescriptor fd, java.net.SocketAddress address) throws ErrnoException, java.net.SocketException { throw new ErrnoException(); }
	public static void shutdown(FileDescriptor fd, int how) throws ErrnoException {}
	public static void close(FileDescriptor fd) throws ErrnoException {}
}""",
}

PROBE = """
import android.atl.*; import android.database.MatrixCursor; import android.net.Uri;
import android.hardware.Camera; import android.graphics.Canvas; import android.graphics.Rect;
import java.util.concurrent.CountDownLatch; import java.util.concurrent.TimeUnit;
public class Probe {
	static void say(String s) { System.err.println(s); }
	static String rows(String last, String[] projection, String selection, String[] args) {
		try {
			MatrixCursor c = (MatrixCursor)UltarContacts.query(new Uri("com.android.contacts", last), projection, selection, args);
			StringBuilder s = new StringBuilder();
			for (Object[] r : c.rows) s.append(java.util.Arrays.toString(r));
			return s.toString();
		} catch (SecurityException e) { return "refused"; }
	}
	static void await(CountDownLatch latch, String what) throws Exception {
		if (!latch.await(10, TimeUnit.SECONDS)) say("TIMEOUT " + what);
	}
	static void camera(String dir) throws Exception {
		ProbeDoor.use(dir);
		say("N " + Camera.getNumberOfCameras() + " " + new android.content.pm.PackageManager().hasSystemFeature("android.hardware.camera"));
		final Camera c = Camera.open();
		Camera.Parameters p = c.getParameters();
		say("Z " + p.getPreviewSize().width + "x" + p.getPreviewSize().height + " " + p.getPictureSize().width + "x" + p.getPictureSize().height + " " + p.getPreviewFormat());
		p.setPreviewSize(640, 480);
		try { c.setParameters(p); say("Z FAIL"); } catch (RuntimeException e) { say("Z refused 640x480"); }
		final Canvas canvas = new Canvas();
		c.setPreviewDisplay(new android.view.SurfaceHolder() {
			public Canvas lockCanvas() { return canvas; }
			public void unlockCanvasAndPost(Canvas x) {}
			public Rect getSurfaceFrame() { return new Rect(0, 0, 400, 300); }
		});
		final CountDownLatch first = new CountDownLatch(1);
		c.setOneShotPreviewCallback(new Camera.PreviewCallback() {
			public void onPreviewFrame(byte[] d, Camera cam) {
				say("P " + d.length + " " + (d[0] & 0xff) + " " + (d[76799] & 0xff) + " " + (d[76800] & 0xff) + " " + (d[76801] & 0xff) + " " + canvas.drawn);
				first.countDown();
			}
		});
		c.startPreview();
		await(first, "preview");
		final CountDownLatch taken = new CountDownLatch(1);
		c.takePicture(null, null, new Camera.PictureCallback() {
			public void onPictureTaken(byte[] d, Camera cam) { say("T " + d.length + " " + (d[8] & 0xff)); taken.countDown(); }
		});
		await(taken, "photo");
		try { c.startPreview(); say("S FAIL"); } catch (RuntimeException e) { say("S in use"); }
		final CountDownLatch ended = new CountDownLatch(1);
		c.setErrorCallback(new Camera.ErrorCallback() {
			public void onError(int error, Camera cam) { say("E " + error); ended.countDown(); }
		});
		c.startPreview();
		await(ended, "taken back");
		c.release();
		try { Camera.open(0); say("O FAIL"); } catch (RuntimeException e) { say("O refused"); }
	}
	static String title(android.app.Application app, String own) {
		android.view.Window w = new android.view.Window(app);
		w.setTitle(own);
		return w.shown + " " + app.label();
	}
	static void titles() {
		android.app.Application app = new android.app.Application();
		say("W " + title(app, null));
		app.app.labelRes = 8;
		say("W " + title(app, null));
		app.app.labelRes = 7;
		say("W " + title(app, null));
		app.app.nonLocalizedLabel = "Gravity Defied";
		say("W " + title(app, null) + ", " + title(app, "Level 1"));
	}
	public static void main(String[] a) throws Exception {
		titles();
		java.util.Locale.setDefault(java.util.Locale.GERMANY);
		say("T " + new android.content.res.Configuration().locale);
		for (int i = 0; i < 3; i++) say("L " + java.util.Arrays.toString(UltarDevices.location()));
		String[] p = {"_id", "display_name", "data1"};
		say("C " + rows("phones", p, null, null));
		say("C " + rows("phones", p, "contact_id = ?", new String[] {"2"}));
		say("C " + rows("phones", p, "data1 LIKE ?", new String[] {"%"}));
		say("C " + rows("phones", p, null, null));
		say("C " + rows("phones", p, null, null));
		say("H " + UltarContacts.handles(new Uri("media", "1")));
		say("M " + new android.location.LocationManager().getLastKnownLocation("gps"));
		say("M " + new android.location.LocationManager().getLastKnownLocation("gps"));
		camera(a[0]);
	}
}"""

# the native half of ATL's AssetManager, with as much of JNI and of androidfw as the patched place needs
NATIVE = """#include <stdio.h>
#include <stddef.h>
#define JNIEXPORT
#define JNICALL
typedef int jint;
typedef void *jobject;
typedef const char *jstring;
typedef const struct calls *JNIEnv;
struct calls {
	const char *(*GetStringUTFChars)(JNIEnv *env, jstring s, void *copied);
	void (*ReleaseStringUTFChars)(JNIEnv *env, jstring s, const char *chars);
};
struct ResTable_config {
	int mcc, mnc;
	union { struct { char language[2]; char country[2]; }; unsigned locale; };
	int sdkVersion;
};
static int held;
static const char *get(JNIEnv *env, jstring s, void *copied) { held++; return s; }
static void release(JNIEnv *env, jstring s, const char *chars) { held--; }
static void AssetManager_setConfiguration(const struct ResTable_config *c) {
	printf("%d %.2s %.2s %d %d|", c->mcc, c->language, c->country, c->sdkVersion, held);
}
"""
NATIVE_MAIN = """#include "android_content_res_AssetManager.c"
int main(void) {
	static const struct calls table = {get, release};
	JNIEnv env = &table;
	const char *names[] = {"de-DE", "ar", "fa-", "fil-PH", "", NULL};
	for (int i = 0; i < 6; i++)
		Java_android_content_res_AssetManager_setConfiguration(&env, NULL, 7, 0, names[i], 0, 0, 30);
	return 0;
}
"""
NATIVE_SAID = "7 de DE 30 0|7 ar  30 0|7 fa  30 0|7   30 0|7   30 0|7   30 0|"

# what the system answers, in order, and what the app must have made of it
ANSWERS = [
    ("location", "fix 36.2021000 -37.1343000 410.0 - 0.00 0.0 1795173021509"),
    ("location", "denied"),
    ("location", "fix 96.0 0.0 0.0 - 0.0 0.0 1"),
    ("contacts 0", "list 1 d8a3d8add985d8af 2b393633"), ("contacts 1", "list end - 313132"),
    ("contacts 0", "list 1 d8a3d8add985d8af 2b393633"), ("contacts 1", "list end - 313132"),
    ("contacts 0", "list end 41 31"),
    ("contacts 0", "unavailable"),
    ("contacts 0", "list 1 41 31"), ("contacts 1", "list 1 42 32"),
    ("location", "fix 36.2021000 -37.1343000 410.0 8.5 1.50 90.0 1795173021509"),
    ("location", "none"),
    ("cameras", "count 1"),
    ("camera", "ready"),  # Camera.open
    ("camera", "ready"),  # preview
    ("camera", "ready"),  # photo
    ("camera", "ready"), ("camera", "ready"),  # preview while somebody else has the camera: tried twice
    ("camera", "ready"),  # preview that the person ends
    ("camera", "denied"),  # Camera.open after the person took it back
]
EXPECTED = [
    "W org.example.app org.example.app", "W org.example.app org.example.app", "W Rechner Rechner",
    "W Gravity Defied Gravity Defied, Level 1 Gravity Defied",
    "T de_DE",
    "L [36.2021, -37.1343, 410.0, NaN, 0.0, 0.0, 1.795173021509E12]", "L null", "L null",
    "C [1, أحمد, +963][2, 112, 112]", "C [2, 112, 112]", "C", "C refused", "C refused",
    "H false",
    "M 36.2021 -37.1343 410.0 8.5 1.5 90.0 1795173021509", "M null",
    "N 1 true", "Z 320x240 1280x720 17", "Z refused 640x480",
    # red in NV21: brightness 82, then V 240 and U 90; drawn into the surface's frame
    "P 115200 82 82 240 90 320x240 into 400x300",
    "T 9 3", "S in use", "E 2", "O refused",
]

OK, DENIED, BUSY = 0, 1, 2
SMALL, FULL = 0, 1


def picture(width, height, red, green, blue):
    data = bytes([0xFF, 0xD8, width >> 8, width & 0xFF, height >> 8, height & 0xFF, red, green, blue])
    return len(data).to_bytes(4, "little") + data


# the camera service: per connection the size it must be asked for, its answer, what follows
STREAMS = [
    (SMALL, OK, picture(320, 240, 255, 0, 0) * 2),
    # a photo: the third picture of a camera that was just started
    (FULL, OK, picture(1280, 720, 0, 0, 1) + picture(1280, 720, 0, 0, 2) + picture(1280, 720, 0, 0, 3)),
    (SMALL, BUSY, b""),
    (SMALL, BUSY, b""),
    # the person takes the camera back while the app watches
    (SMALL, OK, picture(320, 240, 0, 255, 0) + bytes([0, 0, 0, 0, DENIED])),
]


def camera_service(pipes, heard):
    for i, (_, status, then) in enumerate(STREAMS, 1):
        with open(pipes / ("to.%d" % i), "rb") as hello, open(pipes / ("from.%d" % i), "wb") as out:
            heard.append(hello.read(8))
            try:
                out.write(b"UCAM\x01" + bytes([status]) + b"\x00\x00" + then)
                out.flush()
            except BrokenPipeError:
                pass
            hello.read()  # until the app closes


def native(at):
    """The language reaches the native half of the AssetManager: compiled and asked."""
    if not (cc := shutil.which("gcc") or shutil.which("cc")):
        return
    (at / "stand-in.h").write_text(NATIVE, encoding="utf-8")
    (at / "main.c").write_text(NATIVE_MAIN, encoding="utf-8")
    subprocess.run([cc, "-std=gnu11", "-Wall", "-Werror", "-o", str(at / "native"), str(at / "main.c")], check=True)
    said = subprocess.run([str(at / "native")], check=True, capture_output=True, text=True).stdout.replace("\0", "")
    if said != NATIVE_SAID:
        sys.exit("android-ultar check: FAILED (the language of an app's texts)\n" + said)
    for made in ("stand-in.h", "main.c", "native"):
        (at / made).unlink()


def apply(here, api):
    """Applies apply.py twice; the tree must be the same after the second time."""
    said, art = [], api.parent.parent.parent / "art"
    for _ in range(2):
        run = subprocess.run([sys.executable, str(here / "apply.py"), str(api.parent.parent), str(art)], check=True, capture_output=True, text=True)
        said.append(run.stdout.strip())
        digest = hashlib.sha256(b"".join(p.read_bytes() for p in sorted(api.parent.parent.parent.rglob("*")) if p.is_file() and "pristine" not in p.parts)).hexdigest()
        said.append(digest)
    wired = "android-ultar: applied; bridges wired: location, contacts, camera"
    if said[0] != wired or said[2] != wired or said[1] != said[3]:
        sys.exit("android-ultar check: FAILED (apply.py)\n%r" % said)
    main_c = (api.parent / "main-executable" / "main.c").read_text(encoding="utf-8")
    if main_c.count("J__Application__get_app_label(") != 1:
        sys.exit("android-ultar check: FAILED (the window's first title)\n" + main_c)
    # the room below 2 GiB, asked for before anything else; ART's program still builds and runs with it
    vm = art / "art" / "dalvikvm" / "dalvikvm.cc"
    if main_c.count("ultar_room = mmap(") != 1 or main_c.count("#include <sys/mman.h>") != 1 or vm.read_text(encoding="utf-8").count("ultar_room = mmap(") != 1:
        sys.exit("android-ultar check: FAILED (the room below 2 GiB)\n" + main_c)
    if shutil.which("g++"):
        subprocess.run(["g++", "-Wall", "-Werror", "-o", str(vm.with_suffix("")), str(vm)], check=True)
        if subprocess.run([str(vm.with_suffix(""))]).returncode != 42:
            sys.exit("android-ultar check: FAILED (dalvikvm with the room below 2 GiB)")
        vm.with_suffix("").unlink()
    native(api.parent / "api-impl-jni")
    meson = (api / "meson.build").read_text(encoding="utf-8")
    for java in sorted(p.name for p in here.glob("Ultar*.java")):
        if meson.count("'android/atl/%s'," % java) != 1:
            sys.exit("android-ultar check: FAILED (%s not built once)" % java)
    # an ATL without the empty camera class, or without a place: left out, said so, nothing half
    bare = api.parent.parent.parent / "bare"
    shutil.copytree(api.parent.parent.parent / "pristine", bare)
    (bare / "src/api-impl/android/hardware/Camera.java").write_text("package android.hardware; public class Camera { public class Parameters {} }")
    (bare / "src/api-impl/android/location/Location.java").write_text("package android.location; public class Location { public Location(String provider) {} }")
    run = subprocess.run([sys.executable, str(here / "apply.py"), str(bare), str(art)], check=True, capture_output=True, text=True)
    left = [l.split(": ", 2)[2].split(" ")[0] for l in run.stdout.split("\n") if "NOT WIRED" in l]
    untouched = "Ultar" not in (bare / "src/api-impl/android/hardware/Camera.java").read_text() and "camera" not in (bare / "src/api-impl/android/content/pm/PackageManager.java").read_text()
    if left != ["location", "camera"] or not untouched or "UltarCamera" in (bare / "src/api-impl/meson.build").read_text():
        sys.exit("android-ultar check: FAILED (apply.py on an ATL without the places)\n" + run.stdout)


def main():
    here = pathlib.Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        api = tmp / "atl" / "src" / "api-impl"
        for name, text in TREE.items():
            (api / name).parent.mkdir(parents=True, exist_ok=True)
            (api / name).write_text(text, encoding="utf-8")
        shutil.copytree(tmp / "atl", tmp / "pristine")
        apply(here, api)
        (api / "Probe.java").write_text(PROBE, encoding="utf-8")
        sources = [str(p.relative_to(api)) for p in sorted(api.rglob("*.java"))]
        subprocess.run(["javac", "-Xlint:-options", "--release", "8", "-encoding", "UTF-8", "-d", str(tmp / "out")] + sources, check=True, cwd=api)
        pipes = tmp / "pipes"
        pipes.mkdir()
        for i in range(1, len(STREAMS) + 1):
            os.mkfifo(pipes / ("to.%d" % i))
            os.mkfifo(pipes / ("from.%d" % i))
        heard = []
        threading.Thread(target=camera_service, args=(pipes, heard), daemon=True).start()
        app = subprocess.Popen(["java", "-Dstderr.encoding=UTF-8", "-cp", str(tmp / "out"), "Probe", str(pipes)], env={"ULTAR_ANDROID_LINES": "1", "PATH": "/usr/bin:/bin"},
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        watchdog = threading.Timer(90, app.kill)
        watchdog.start()
        asked = []
        for line in app.stdout:
            line = line.decode("ascii").rstrip("\n")
            if not line.startswith("@ultar "):
                continue
            want, answer = ANSWERS[len(asked)] if len(asked) < len(ANSWERS) else (None, "error")
            asked.append(line[7:])
            if line[7:] != want:
                answer = "error"
            app.stdin.write((answer + "\n").encode("ascii"))
            app.stdin.flush()
        seen = [l.rstrip() for l in app.stderr.read().decode("utf-8").split("\n") if l.strip()]
        app.wait()
        watchdog.cancel()
    hellos = [b"UCAM\x01" + bytes([mode]) + b"\x00\x00" for mode, _, _ in STREAMS]
    if asked != [a for a, _ in ANSWERS] or seen != EXPECTED or heard != hellos:
        sys.exit("android-ultar check: FAILED\nasked %r\nseen %r\nheard %r" % (asked, seen, heard))
    print("android-ultar check: ok (apply.py on a stand-in tree, compiled as Java 8; %d lines and %d camera streams exchanged)" % (len(asked), len(heard)))


if __name__ == "__main__":
    main()
