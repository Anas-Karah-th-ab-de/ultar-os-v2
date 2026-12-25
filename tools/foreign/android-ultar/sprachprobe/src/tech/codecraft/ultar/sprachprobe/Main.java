// KM Code Craft · Ultar OS – test app: shows its text in the language it got, and another colour with every press.
package tech.codecraft.ultar.sprachprobe;

import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.widget.TextView;
import java.util.Locale;

public class Main extends Activity {
	private static final int[] COLOURS = {0xffe8f0e8, 0xff204060, 0xff906030};
	private int presses;

	@Override
	protected void onCreate(Bundle state) {
		super.onCreate(state);
		final TextView text = new TextView(this);
		text.setText(getString(R.string.text));
		text.setTextSize(30);
		text.setBackgroundColor(COLOURS[0]);
		text.setOnClickListener(new View.OnClickListener() {
			@Override
			public void onClick(View v) {
				presses++;
				text.setBackgroundColor(COLOURS[presses % COLOURS.length]);
			}
		});
		setContentView(text);
		System.out.println("sprachprobe: " + Locale.getDefault() + ", " + getTitle());
	}
}
