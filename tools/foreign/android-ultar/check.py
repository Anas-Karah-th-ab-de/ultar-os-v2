#!/usr/bin/env python3
"""Checks the Java of this directory without ATL: compiles it against stand-ins for the
few Android classes it uses and plays the system on the other end of the line.

    check.py            (needs javac and java)

It shows that the classes compile as Java and that the position and the contacts are read
strictly from the answer lines. It does not show that they fit the Android Translation
Layer: that is the build of tools/foreign/make-android-runtime.sh.
"""
import pathlib
import shutil
import subprocess
import sys
import tempfile

STUBS = {
    "android/app/Activity.java": "package android.app; public class Activity { public android.content.pm.PackageManager getPackageManager() { return null; } public String getPackageName() { return null; } public void runOnUiThread(Runnable r) {} public void onRequestPermissionsResult(int c, String[] p, int[] r) {} }",
    "android/content/pm/PackageManager.java": "package android.content.pm; public class PackageManager { public static final int PERMISSION_GRANTED = 0, PERMISSION_DENIED = -1; public int checkPermission(String p, String n) { return -1; } }",
    "android/database/Cursor.java": "package android.database; public interface Cursor {}",
    "android/database/MatrixCursor.java": "package android.database; public class MatrixCursor implements Cursor { public final java.util.ArrayList<Object[]> rows = new java.util.ArrayList<Object[]>(); public MatrixCursor(String[] columnNames) {} public void addRow(Object[] columnValues) { rows.add(columnValues); } }",
    "android/net/Uri.java": "package android.net; public class Uri { final String a, l; public Uri(String a, String l) { this.a = a; this.l = l; } public String getAuthority() { return a; } public String getLastPathSegment() { return l; } public String toString() { return a + '/' + l; } }",
    "Probe.java": """
import android.atl.*; import android.database.MatrixCursor; import android.net.Uri;
public class Probe {
	static String rows(String last, String[] projection, String selection, String[] args) {
		try {
			MatrixCursor c = (MatrixCursor)UltarContacts.query(new Uri("com.android.contacts", last), projection, selection, args);
			StringBuilder s = new StringBuilder();
			for (Object[] r : c.rows) s.append(java.util.Arrays.toString(r));
			return s.toString();
		} catch (SecurityException e) { return "refused"; }
	}
	public static void main(String[] a) {
		for (int i = 0; i < 3; i++) System.err.println("L " + java.util.Arrays.toString(UltarDevices.location()));
		String[] p = {"_id", "display_name", "data1"};
		System.err.println("C " + rows("phones", p, null, null));
		System.err.println("C " + rows("phones", p, "contact_id = ?", new String[] {"2"}));
		System.err.println("C " + rows("phones", p, "data1 LIKE ?", new String[] {"%"}));
		System.err.println("C " + rows("phones", p, null, null));
		System.err.println("C " + rows("phones", p, null, null));
		System.err.println("H " + UltarContacts.handles(new Uri("media", "1")));
	}
}""",
}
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
]
EXPECTED = [
    "L [36.2021, -37.1343, 410.0, NaN, 0.0, 0.0, 1.795173021509E12]", "L null", "L null",
    "C [1, أحمد, +963][2, 112, 112]", "C [2, 112, 112]", "C", "C refused", "C refused",
    "H false",
]


def main():
    here = pathlib.Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        for name, text in STUBS.items():
            (tmp / name).parent.mkdir(parents=True, exist_ok=True)
            (tmp / name).write_text(text, encoding="utf-8")
        (tmp / "android" / "atl").mkdir(parents=True)
        ours = sorted(p.name for p in here.glob("*.java"))
        for name in ours:
            shutil.copyfile(here / name, tmp / "android" / "atl" / name)
        sources = ["android/atl/" + n for n in ours] + list(STUBS)
        subprocess.run(["javac", "-Xlint:-options", "--release", "8", "-encoding", "UTF-8", "-d", "out"] + sources, check=True, cwd=tmp)
        app = subprocess.Popen(["java", "-Dstderr.encoding=UTF-8", "-cp", str(tmp / "out"), "Probe"], env={"ULTAR_ANDROID_LINES": "1", "PATH": "/usr/bin:/bin"},
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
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
    if asked != [a for a, _ in ANSWERS] or seen != EXPECTED:
        sys.exit("android-ultar check: FAILED\nasked %r\nseen %r" % (asked, seen))
    print("android-ultar check: ok (compiled against stand-ins; %d lines exchanged)" % len(asked))


if __name__ == "__main__":
    main()
