// KM Code Craft · Ultar OS – added to the Android Translation Layer by
// tools/foreign/android-ultar/apply.py (docs/archiv/integration/ultar-foreign.md § Android permissions).
package android.atl;

import android.app.Activity;
import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.res.Resources;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.concurrent.locks.ReentrantLock;

/**
 * The one way from an Android app in its Ultar cell to the system. The cell has no bus: a
 * line "@ultar <words>" on the standard output is passed on by the launcher to the service
 * for apps from other systems, whose one-word answer comes back on the standard input.
 *
 * Lines: "query <permission>", "ask <permission>", "notify <number> <title> <text>" (texts
 * as hex of UTF-8, "-" when empty), "cancel <number>", the two of {@link UltarDevices}
 * ("location", "contacts <offset>") and the two of {@link UltarCamera} ("cameras",
 * "camera" – the pictures themselves come from the camera service's socket, never over
 * this line). Answers: granted, denied, unavailable, ok, error, ready, none, count, or
 * the data line of {@link UltarDevices}. Without the switch ULTAR_ANDROID_LINES nothing is written and
 * nothing is granted.
 */
public final class UltarSystem {
	private static final boolean ENABLED = System.getenv("ULTAR_ANDROID_LINES") != null;
	/** How long an answer to a query is reused (the person may change it in the settings). */
	private static final long FRESH_MS = 2000;
	private static final int MAX_TITLE_BYTES = 120;
	private static final int MAX_TEXT_BYTES = 360;
	/** Longest answer line (the system's limit for a line). */
	private static final int MAX_ANSWER = 1024;

	private static final String[] DECIDED = {
		"android.permission.CAMERA",
		"android.permission.RECORD_AUDIO",
		"android.permission.ACCESS_FINE_LOCATION",
		"android.permission.ACCESS_COARSE_LOCATION",
		"android.permission.ACCESS_BACKGROUND_LOCATION",
		"android.permission.READ_CONTACTS",
		"android.permission.WRITE_CONTACTS",
		"android.permission.GET_ACCOUNTS",
		"android.permission.POST_NOTIFICATIONS",
		"android.permission.READ_PHONE_STATE",
		"android.permission.READ_PHONE_NUMBERS",
		"android.permission.CALL_PHONE",
	};

	private static final ReentrantLock line = new ReentrantLock();
	private static final FileOutputStream out = new FileOutputStream(FileDescriptor.out);
	private static final FileInputStream in = new FileInputStream(FileDescriptor.in);
	private static final HashMap<String, long[]> seen = new HashMap<String, long[]>();

	private UltarSystem() {}

	/** Whether this app runs in an Ultar cell whose lines are passed on. */
	public static boolean enabled() {
		return ENABLED;
	}

	/**
	 * What a window is called that the app gave no title: the app's name as its manifest has it,
	 * in the language of the device; its package's name when it has none.
	 */
	public static String title(Context context) {
		ApplicationInfo app = context.getApplicationInfo();
		try {
			if (app.nonLocalizedLabel != null || app.labelRes != 0)
				return app.loadLabel(context.getPackageManager()).toString();
		} catch (Resources.NotFoundException e) {
			// a name the app promises and does not have
		}
		return context.getPackageName();
	}

	/** Whether the person decides about this permission on Ultar OS. */
	public static boolean decides(String permission) {
		if (permission == null)
			return false;
		for (String p : DECIDED) {
			if (p.equals(permission))
				return true;
		}
		return false;
	}

	/** One line to the system and its answer. The caller holds {@link #line}. */
	private static String call(String words) {
		try {
			// the leading line end: the line starts a line of its own whatever was written before
			out.write(("\n@ultar " + words + "\n").getBytes(StandardCharsets.US_ASCII));
			out.flush();
			StringBuilder answer = new StringBuilder();
			int c;
			while ((c = in.read()) != -1 && c != '\n') {
				if (answer.length() < MAX_ANSWER)
					answer.append((char)c);
			}
			return c == -1 ? "error" : answer.toString();
		} catch (IOException e) {
			return "error";
		}
	}

	/**
	 * One line to the system and its answer, for the other classes of this package
	 * ({@link UltarDevices}). Waits for a question to the person that is open.
	 */
	static String exchange(String words) {
		if (!ENABLED)
			return "error";
		line.lock();
		try {
			return call(words);
		} finally {
			line.unlock();
		}
	}

	private static void remember(String permission, boolean granted) {
		synchronized (seen) {
			seen.put(permission, new long[] {System.currentTimeMillis(), granted ? 1 : 0});
		}
	}

	/**
	 * Whether the permission is granted right now. Never asks the person and never waits
	 * for a question that is open: then the last known answer counts.
	 */
	public static boolean granted(String permission) {
		if (!ENABLED || !decides(permission))
			return false;
		long[] last;
		synchronized (seen) {
			last = seen.get(permission);
		}
		if (last != null && System.currentTimeMillis() - last[0] < FRESH_MS)
			return last[1] == 1;
		if (!line.tryLock())
			return last != null && last[1] == 1;
		try {
			boolean granted = "granted".equals(call("query " + permission));
			remember(permission, granted);
			return granted;
		} finally {
			line.unlock();
		}
	}

	/**
	 * Asks the person for each permission (in the system dialog, one after the other) on a
	 * thread of its own and reports to the activity like Android does.
	 */
	public static void request(final Activity activity, final String[] permissions, final int requestCode) {
		final String[] asked = permissions == null ? new String[0] : permissions.clone();
		Thread worker = new Thread(new Runnable() {
			@Override
			public void run() {
				final int[] results = new int[asked.length];
				for (int i = 0; i < asked.length; i++) {
					boolean granted = false;
					if (ENABLED && decides(asked[i])) {
						line.lock();
						try {
							granted = "granted".equals(call("ask " + asked[i]));
							remember(asked[i], granted);
						} finally {
							line.unlock();
						}
					} else if (asked[i] != null) {
						granted = activity.getPackageManager().checkPermission(asked[i], activity.getPackageName()) == PackageManager.PERMISSION_GRANTED;
					}
					results[i] = granted ? PackageManager.PERMISSION_GRANTED : PackageManager.PERMISSION_DENIED;
				}
				activity.runOnUiThread(new Runnable() {
					@Override
					public void run() {
						activity.onRequestPermissionsResult(requestCode, asked, results);
					}
				});
			}
		}, "ultar-permissions");
		worker.setDaemon(true);
		worker.start();
	}

	private static String hex(String text, int maxBytes) {
		if (text == null)
			return "-";
		String cut = text;
		byte[] bytes = cut.getBytes(StandardCharsets.UTF_8);
		while (bytes.length > maxBytes && cut.length() > 0) {
			int end = cut.length() - 1;
			if (end > 0 && Character.isLowSurrogate(cut.charAt(end)))
				end--;
			cut = cut.substring(0, end);
			bytes = cut.getBytes(StandardCharsets.UTF_8);
		}
		if (bytes.length == 0)
			return "-";
		StringBuilder hex = new StringBuilder(bytes.length * 2);
		for (byte b : bytes) {
			hex.append(Character.forDigit((b >> 4) & 0xf, 16));
			hex.append(Character.forDigit(b & 0xf, 16));
		}
		return hex.toString();
	}

	private static void send(final String words) {
		Thread worker = new Thread(new Runnable() {
			@Override
			public void run() {
				line.lock();
				try {
					call(words);
				} finally {
					line.unlock();
				}
			}
		}, "ultar-line");
		worker.setDaemon(true);
		worker.start();
	}

	/** The number the system knows a notification of this app by. */
	public static int number(String tag, int id) {
		return (tag == null ? id : tag.hashCode() * 31 + id) & 0x7fffffff;
	}

	/** Shows (or replaces) a notification through the system's notification service. */
	public static void notify(String tag, int id, CharSequence title, CharSequence text) {
		if (!ENABLED)
			return;
		send("notify " + number(tag, id) + " " + hex(title == null ? null : title.toString(), MAX_TITLE_BYTES) + " " + hex(text == null ? null : text.toString(), MAX_TEXT_BYTES));
	}

	/** Withdraws a notification. */
	public static void cancel(String tag, int id) {
		if (!ENABLED)
			return;
		send("cancel " + number(tag, id));
	}
}
