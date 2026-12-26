// KM Code Craft · Ultar OS – test app: shows its text in the language it got, and another colour with every press.
package tech.codecraft.ultar.sprachprobe;

import android.app.Activity;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.widget.TextView;
import java.util.Locale;

public class Main extends Activity {
	private static final int[] COLOURS = {0xffe8f0e8, 0xff90b0d0, 0xffe0a060, 0xffc0e080};
	private int presses;

	@Override
	protected void onCreate(Bundle state) {
		super.onCreate(state);
		final TextView text = new TextView(this);
		text.setText(getString(R.string.text));
		text.setTextSize(30);
		text.setTextColor(0xff101820);
		text.setBackgroundColor(COLOURS[0]);
		text.setOnTouchListener(new View.OnTouchListener() {
			@Override
			public boolean onTouch(View v, MotionEvent event) {
				if (event.getAction() == MotionEvent.ACTION_DOWN) {
					presses++;
					text.setBackgroundColor(COLOURS[presses % COLOURS.length]);
					System.out.println("sprachprobe: press " + presses);
				}
				return true;
			}
		});
		setContentView(text);
		System.out.println("sprachprobe: " + Locale.getDefault() + ", " + getTitle());
	}
}
