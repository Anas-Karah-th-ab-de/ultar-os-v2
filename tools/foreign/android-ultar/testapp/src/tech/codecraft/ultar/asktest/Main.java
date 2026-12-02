// KM Code Craft · Ultar OS – test app: writes what the system answered into files/asktest.txt.
package tech.codecraft.ultar.asktest;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.Context;
import android.content.pm.PackageManager;
import android.media.AudioRecord;
import android.os.Bundle;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

public class Main extends Activity {
	private static final String NOTES = "android.permission.POST_NOTIFICATIONS";
	private static final String MIC = "android.permission.RECORD_AUDIO";
	private static final String[] ASKED = {NOTES, "android.permission.CAMERA", "android.permission.READ_SMS", "android.permission.READ_PHONE_STATE", MIC};

	private void write(String line) {
		try {
			File dir = getFilesDir();
			dir.mkdirs();
			FileOutputStream out = new FileOutputStream(new File(dir, "asktest.txt"), true);
			out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
			out.close();
		} catch (IOException e) {
			System.err.println("asktest: " + e);
		}
	}

	private boolean has(String permission) {
		return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
	}

	/** Records half a second (16 kHz mono): the samples read and how many are the test's 0x1111. */
	private String record() {
		short[] heard = new short[8000];
		int read = 0, same = 0;
		AudioRecord mic = new AudioRecord(1 /* MIC */, 16000, 16 /* CHANNEL_IN_MONO */, 2 /* PCM 16 bit */, 32768);
		mic.startRecording();
		long end = System.currentTimeMillis() + 8000;
		while (read < heard.length && System.currentTimeMillis() < end) {
			int n = mic.read(heard, read, heard.length - read);
			if (n > 0)
				read += n;
		}
		mic.stop();
		mic.release();
		for (int i = 0; i < read; i++)
			if (heard[i] == 0x1111)
				same++;
		return "mic " + read + " " + (same >= read * 9 / 10 ? "heard" : same == 0 ? "silence" : "mixed " + same);
	}

	@Override
	protected void onCreate(Bundle state) {
		super.onCreate(state);
		TextView text = new TextView(this);
		text.setText("Ultar Asktest");
		setContentView(text);
		write("before " + has(NOTES));
		requestPermissions(ASKED, 7);
	}

	@Override
	public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
		StringBuilder line = new StringBuilder("result " + code);
		for (int r : results)
			line.append(' ').append(r);
		write(line.toString());
		write("after " + has(NOTES));
		NotificationManager notes = (NotificationManager)getSystemService(Context.NOTIFICATION_SERVICE);
		write("enabled " + notes.areNotificationsEnabled());
		notes.notify(5, new Notification.Builder(this).setContentTitle("Ultar test").setContentText("مرحبا 1").build());
		if (has(MIC))
			write(record());
		write("end ok");
	}
}
