// KM Code Craft · Ultar OS – added to the Android Translation Layer by
// tools/foreign/android-ultar/apply.py (docs/archiv/integration/ultar-foreign.md § Camera, location, contacts).
package android.atl;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;

/**
 * Answers a query on Android's contacts provider ("com.android.contacts") with the
 * person's contacts of the system: read only, name and phone number, one row per contact.
 * Without the person's yes for this app it throws like Android does.
 */
public final class UltarContacts {
	/** Authority of Android's contacts provider. */
	public static final String AUTHORITY = "com.android.contacts";
	private static final String[] COLUMNS = {"_id", "contact_id", "lookup", "display_name", "data1", "data2", "has_phone_number", "mimetype"};

	private UltarContacts() {}

	/** Whether the query is one for the contacts provider. */
	public static boolean handles(Uri uri) {
		return UltarSystem.enabled() && uri != null && AUTHORITY.equals(uri.getAuthority());
	}

	/** The number of the one row asked for by "<an id column> = ?", -1: every row, -2: not understood. */
	private static long wanted(String selection, String[] args) {
		if (selection == null || selection.trim().isEmpty())
			return -1;
		String[] sides = selection.replace(" ", "").split("=");
		boolean id = sides.length == 2 && ("_id".equals(sides[0]) || "contact_id".equals(sides[0]) || "raw_contact_id".equals(sides[0]));
		if (!id)
			return -2;
		try {
			if ("?".equals(sides[1]))
				return args != null && args.length == 1 ? Long.parseLong(args[0]) : -2;
			return Long.parseLong(sides[1]);
		} catch (NumberFormatException e) {
			return -2;
		}
	}

	private static Object value(String column, long id, String[] person) {
		if ("_id".equals(column) || "contact_id".equals(column) || "raw_contact_id".equals(column) || "name_raw_contact_id".equals(column))
			return Long.valueOf(id);
		if ("lookup".equals(column))
			return "ultar" + id;
		if ("display_name".equals(column) || "display_name_alt".equals(column) || "sort_key".equals(column))
			return person[0].isEmpty() ? person[1] : person[0];
		if ("data1".equals(column) || "data4".equals(column))
			return person[1];
		if ("data2".equals(column))
			return Integer.valueOf(2); // Phone.TYPE_MOBILE: the system's contacts carry no type
		if ("has_phone_number".equals(column))
			return Integer.valueOf(1);
		if ("mimetype".equals(column))
			return "vnd.android.cursor.item/phone_v2";
		return null;
	}

	/**
	 * The rows of the query. A selection other than "<id column> = <number or ?>" is not
	 * understood: then the answer is empty – never rows that do not match what was asked.
	 */
	public static Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs) {
		String[][] people = UltarDevices.contacts();
		if (people == null)
			throw new SecurityException("Permission Denial: reading " + uri + " requires android.permission.READ_CONTACTS");
		String[] columns = projection == null || projection.length == 0 ? COLUMNS : projection;
		MatrixCursor found = new MatrixCursor(columns);
		long wanted = wanted(selection, selectionArgs);
		if (wanted == -2)
			return found;
		String last = uri.getLastPathSegment();
		if (last != null && last.matches("[0-9]{1,9}"))
			wanted = Long.parseLong(last);
		for (int i = 0; i < people.length; i++) {
			long id = i + 1;
			if (wanted != -1 && wanted != id)
				continue;
			Object[] row = new Object[columns.length];
			for (int c = 0; c < columns.length; c++)
				row[c] = value(columns[c], id, people[i]);
			found.addRow(row);
		}
		return found;
	}
}
