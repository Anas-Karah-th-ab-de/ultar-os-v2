// KM Code Craft · Ultar OS – added to the Android Translation Layer by
// tools/foreign/android-ultar/apply.py (docs/archiv/integration/ultar-foreign.md § Camera, location, contacts).
package android.atl;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;

/**
 * What an Android app reads of the device through its line to the system: the position
 * ("location") and the person's contacts ("contacts <offset>", read only). The system
 * answers with data only for the app the person allowed; every other answer (denied,
 * unavailable, none, error, anything not understood) is "nothing" here. Nothing is ever
 * made up on this side.
 */
public final class UltarDevices {
	/** Most pages of contacts read in one go (the system hands out at most 2000 contacts). */
	private static final int MAX_PAGES = 2000;

	private UltarDevices() {}

	/**
	 * The device's position as the system's receiver measured it: latitude, longitude
	 * (degrees), height (m), accuracy (m, NaN when unknown), speed (m/s), course (degrees),
	 * time (ms since 1970, UTC) – or null when this app may not have it or there is none.
	 */
	public static double[] location() {
		String[] words = UltarSystem.exchange("location").split(" ");
		if (words.length != 8 || !"fix".equals(words[0]))
			return null;
		double[] fix = new double[7];
		try {
			for (int i = 0; i < 7; i++)
				fix[i] = i == 3 && "-".equals(words[4]) ? Double.NaN : Double.parseDouble(words[i + 1]);
		} catch (NumberFormatException e) {
			return null;
		}
		if (!(fix[0] >= -90 && fix[0] <= 90 && fix[1] >= -180 && fix[1] <= 180))
			return null;
		return fix;
	}

	private static String text(String hex) {
		if ("-".equals(hex))
			return "";
		if (hex.length() % 2 != 0)
			return null;
		byte[] bytes = new byte[hex.length() / 2];
		for (int i = 0; i < bytes.length; i++) {
			int high = Character.digit(hex.charAt(2 * i), 16), low = Character.digit(hex.charAt(2 * i + 1), 16);
			if (high < 0 || low < 0)
				return null;
			bytes[i] = (byte)(high * 16 + low);
		}
		return new String(bytes, StandardCharsets.UTF_8);
	}

	/**
	 * The person's contacts, each as {name, number} – or null when this app may not read
	 * them (or the answer was not understood: then nothing is handed on, not a part).
	 */
	public static String[][] contacts() {
		ArrayList<String[]> people = new ArrayList<String[]>();
		int offset = 0;
		for (int page = 0; page < MAX_PAGES; page++) {
			String[] words = UltarSystem.exchange("contacts " + offset).split(" ");
			if (words.length < 2 || words.length % 2 != 0 || !"list".equals(words[0]))
				return null;
			for (int i = 2; i < words.length; i += 2) {
				String name = text(words[i]), number = text(words[i + 1]);
				if (name == null || number == null || number.isEmpty())
					return null;
				people.add(new String[] {name, number});
			}
			if ("end".equals(words[1]))
				return people.toArray(new String[0][]);
			int next;
			try {
				next = Integer.parseInt(words[1]);
			} catch (NumberFormatException e) {
				return null;
			}
			if (next <= offset)
				return null;
			offset = next;
		}
		return null;
	}
}
