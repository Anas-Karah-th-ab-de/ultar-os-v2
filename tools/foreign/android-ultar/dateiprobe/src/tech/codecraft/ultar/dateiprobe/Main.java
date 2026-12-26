// KM Code Craft · Ultar OS – test app: shows the text of the file the person chooses, and writes into the one they name.
package tech.codecraft.ultar.dateiprobe;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

public class Main extends Activity {
	private static final int OPEN = 1, SAVE = 2;
	private TextView said;

	@Override
	protected void onCreate(Bundle state) {
		super.onCreate(state);
		LinearLayout all = new LinearLayout(this);
		all.setOrientation(LinearLayout.VERTICAL);
		all.setBackgroundColor(0xffe8f0e8);
		// (the first one lies under the middle of the window, where the window test presses)
		all.addView(asks(R.string.open, Intent.ACTION_OPEN_DOCUMENT, OPEN), high(3));
		all.addView(asks(R.string.save, Intent.ACTION_CREATE_DOCUMENT, SAVE), high(1));
		said = text("");
		all.addView(said, high(1));
		setContentView(all);
	}

	private static LinearLayout.LayoutParams high(int parts) {
		return new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, parts);
	}

	private TextView text(String words) {
		TextView view = new TextView(this);
		view.setText(words);
		view.setTextSize(28);
		view.setTextColor(0xff101820);
		view.setPadding(24, 24, 24, 24);
		return view;
	}

	/** A line that asks for a file when it is pressed. */
	private TextView asks(int words, final String action, final int what) {
		TextView view = text(getString(words));
		view.setBackgroundColor(what == OPEN ? 0xffc0d8f0 : 0xfff0d8a0);
		view.setOnTouchListener(new View.OnTouchListener() {
			@Override
			public boolean onTouch(View v, MotionEvent event) {
				if (event.getAction() == MotionEvent.ACTION_DOWN) {
					Intent intent = new Intent(action);
					intent.addCategory(Intent.CATEGORY_OPENABLE);
					intent.setType("text/plain");
					if (what == SAVE)
						intent.putExtra(Intent.EXTRA_TITLE, "dateiprobe.txt");
					System.out.println("dateiprobe: asks " + action);
					startActivityForResult(intent, what);
				}
				return true;
			}
		});
		return view;
	}

	@Override
	protected void onActivityResult(int request, int result, Intent data) {
		Uri file = result == RESULT_OK && data != null ? data.getData() : null;
		String words;
		try {
			words = file == null ? getString(R.string.nothing) : request == OPEN ? read(file) : write(file);
		} catch (IOException | RuntimeException e) {
			words = String.valueOf(e);
		}
		said.setText(words);
		System.out.println("dateiprobe: " + file + ": " + words);
	}

	private String read(Uri file) throws IOException {
		byte[] some = new byte[4096];
		try (InputStream in = getContentResolver().openInputStream(file)) {
			int n = in.read(some);
			return new String(some, 0, Math.max(n, 0), "UTF-8").trim();
		}
	}

	private String write(Uri file) throws IOException {
		try (OutputStream out = getContentResolver().openOutputStream(file)) {
			out.write("geschrieben 4711\n".getBytes("UTF-8"));
		}
		return getString(R.string.written);
	}
}
