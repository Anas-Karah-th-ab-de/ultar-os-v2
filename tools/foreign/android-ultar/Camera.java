// KM Code Craft · Ultar OS – replaces the Android Translation Layer's empty
// android/hardware/Camera.java (tools/foreign/android-ultar/apply.py,
// docs/archiv/integration/ultar-foreign.md § Camera).
package android.hardware;

import android.atl.UltarCamera;
import android.atl.UltarSystem;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.os.Handler;
import android.os.Looper;
import android.view.SurfaceHolder;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;

/**
 * Android's first camera interface over the Ultar camera service ({@link UltarCamera}):
 * the preview pictures (callbacks in NV21, and drawn into the preview surface) and
 * takePicture (the camera's own JPEG). One camera, number 0, reported as facing away from
 * the screen so that open() without a number finds it. No focus, flash or zoom: the
 * system's camera has none to offer. Without the person's yes there is no camera object.
 */
public class Camera {
	public static final int CAMERA_ERROR_UNKNOWN = 1;
	public static final int CAMERA_ERROR_EVICTED = 2;
	public static final int CAMERA_ERROR_SERVER_DIED = 100;

	private static final int NV21 = 17;
	private static final int JPEG = 256;
	/** The pictures the system's camera gives: the small one and the full one. */
	private static final int[][] SIZES = {{320, 240}, {1280, 720}};
	/** Pictures skipped before a photo is taken from a camera that was just started. */
	private static final int SETTLE = 2;

	public interface PreviewCallback {
		void onPreviewFrame(byte[] data, Camera camera);
	}

	public interface AutoFocusCallback {
		void onAutoFocus(boolean success, Camera camera);
	}

	public interface ErrorCallback {
		void onError(int error, Camera camera);
	}

	public interface ShutterCallback {
		void onShutter();
	}

	public interface PictureCallback {
		void onPictureTaken(byte[] data, Camera camera);
	}

	public static class CameraInfo {
		public static final int CAMERA_FACING_BACK = 0;
		public static final int CAMERA_FACING_FRONT = 1;
		public int facing;
		public int orientation;
		public boolean canDisableShutterSound;
	}

	public class Size {
		public int width;
		public int height;

		public Size(int w, int h) {
			width = w;
			height = h;
		}

		@Override
		public boolean equals(Object other) {
			return other instanceof Size && ((Size)other).width == width && ((Size)other).height == height;
		}

		@Override
		public int hashCode() {
			return width * 32713 + height;
		}
	}

	/** The settings of the camera: sizes and formats are what the system's camera gives. */
	public class Parameters {
		public static final String FOCUS_MODE_FIXED = "fixed";
		public static final String FLASH_MODE_OFF = "off";
		private final HashMap<String, String> values = new HashMap<String, String>();
		private int previewWidth = SIZES[0][0], previewHeight = SIZES[0][1];
		private int pictureWidth = SIZES[1][0], pictureHeight = SIZES[1][1];

		private List<Size> sizes() {
			ArrayList<Size> list = new ArrayList<Size>();
			for (int[] s : SIZES)
				list.add(new Size(s[0], s[1]));
			return list;
		}

		public List<Size> getSupportedPreviewSizes() {
			return sizes();
		}

		public List<Size> getSupportedPictureSizes() {
			return sizes();
		}

		public Size getPreviewSize() {
			return new Size(previewWidth, previewHeight);
		}

		public void setPreviewSize(int width, int height) {
			previewWidth = width;
			previewHeight = height;
		}

		public Size getPictureSize() {
			return new Size(pictureWidth, pictureHeight);
		}

		public void setPictureSize(int width, int height) {
			pictureWidth = width;
			pictureHeight = height;
		}

		public List<Integer> getSupportedPreviewFormats() {
			ArrayList<Integer> list = new ArrayList<Integer>();
			list.add(NV21);
			return list;
		}

		public int getPreviewFormat() {
			return NV21;
		}

		public void setPreviewFormat(int format) {
			set("preview-format", String.valueOf(format));
		}

		public List<Integer> getSupportedPictureFormats() {
			ArrayList<Integer> list = new ArrayList<Integer>();
			list.add(JPEG);
			return list;
		}

		public int getPictureFormat() {
			return JPEG;
		}

		public void setPictureFormat(int format) {
			set("picture-format", String.valueOf(format));
		}

		public List<int[]> getSupportedPreviewFpsRange() {
			ArrayList<int[]> list = new ArrayList<int[]>();
			list.add(new int[] {5000, 30000});
			return list;
		}

		public void getPreviewFpsRange(int[] range) {
			range[0] = 5000;
			range[1] = 30000;
		}

		public void setPreviewFpsRange(int min, int max) {}

		public List<Integer> getSupportedPreviewFrameRates() {
			ArrayList<Integer> list = new ArrayList<Integer>();
			list.add(15);
			return list;
		}

		public int getPreviewFrameRate() {
			return 15;
		}

		public void setPreviewFrameRate(int fps) {}

		public List<String> getSupportedFocusModes() {
			ArrayList<String> list = new ArrayList<String>();
			list.add(FOCUS_MODE_FIXED);
			return list;
		}

		public String getFocusMode() {
			return FOCUS_MODE_FIXED;
		}

		public void setFocusMode(String mode) {}

		public List<String> getSupportedFlashModes() {
			return null;
		}

		public String getFlashMode() {
			return null;
		}

		public void setFlashMode(String mode) {}

		public boolean isZoomSupported() {
			return false;
		}

		public void setRotation(int rotation) {}

		public void setJpegQuality(int quality) {}

		public void setRecordingHint(boolean hint) {}

		public void set(String key, String value) {
			values.put(key, value);
		}

		public void set(String key, int value) {
			values.put(key, String.valueOf(value));
		}

		public String get(String key) {
			return values.get(key);
		}

		private boolean valid() {
			boolean preview = false, picture = false;
			for (int[] s : SIZES) {
				preview |= s[0] == previewWidth && s[1] == previewHeight;
				picture |= s[0] == pictureWidth && s[1] == pictureHeight;
			}
			String format = values.get("preview-format");
			return preview && picture && (format == null || format.equals(String.valueOf(NV21)));
		}

		private void copyFrom(Parameters other) {
			values.clear();
			values.putAll(other.values);
			previewWidth = other.previewWidth;
			previewHeight = other.previewHeight;
			pictureWidth = other.pictureWidth;
			pictureHeight = other.pictureHeight;
		}
	}

	private final Parameters parameters = new Parameters();
	private final Handler main = Looper.getMainLooper() == null ? null : new Handler(Looper.getMainLooper());
	private final ArrayList<byte[]> buffers = new ArrayList<byte[]>();
	private PreviewCallback callback;
	private boolean oneShot, withBuffer, released;
	private ErrorCallback errors;
	private SurfaceHolder display;
	/** The running preview (null: none); a preview that was replaced stops by itself. */
	private UltarCamera stream;
	private boolean streamFull;
	/** A preview picture is still on its way to the app: the next one is skipped. */
	private boolean delivering;

	private Camera() {}

	public static int getNumberOfCameras() {
		return UltarSystem.enabled() ? UltarCamera.count() : 0;
	}

	public static void getCameraInfo(int cameraId, CameraInfo info) {
		if (cameraId != 0 || getNumberOfCameras() == 0)
			throw new RuntimeException("Fail to get camera info");
		info.facing = CameraInfo.CAMERA_FACING_BACK;
		info.orientation = 0;
		info.canDisableShutterSound = true;
	}

	/** The first camera, or null when the device has none. */
	public static Camera open() {
		return getNumberOfCameras() == 0 ? null : open(0);
	}

	/**
	 * The camera, if the person allows this app the camera (the app asks for the
	 * permission first, as on Android). Otherwise the exception Android throws.
	 */
	public static Camera open(int cameraId) {
		if (cameraId != 0 || getNumberOfCameras() == 0 || UltarCamera.ask() != UltarCamera.OK)
			throw new RuntimeException("Fail to connect to camera service");
		return new Camera();
	}

	public Parameters getParameters() {
		Parameters copy = new Parameters();
		synchronized (this) {
			copy.copyFrom(parameters);
		}
		return copy;
	}

	public void setParameters(Parameters params) {
		if (params == null || !params.valid())
			throw new RuntimeException("setParameters failed");
		synchronized (this) {
			parameters.copyFrom(params);
		}
	}

	public synchronized void setErrorCallback(ErrorCallback callback) {
		errors = callback;
	}

	public synchronized void setPreviewDisplay(SurfaceHolder holder) throws IOException {
		display = holder;
	}

	/** Accepted; the pictures reach the app through the preview callback only. */
	public void setPreviewTexture(SurfaceTexture texture) throws IOException {}

	public void setDisplayOrientation(int degrees) {}

	public synchronized void setPreviewCallback(PreviewCallback cb) {
		callback = cb;
		oneShot = false;
		withBuffer = false;
	}

	public synchronized void setOneShotPreviewCallback(PreviewCallback cb) {
		callback = cb;
		oneShot = cb != null;
		withBuffer = false;
	}

	public synchronized void setPreviewCallbackWithBuffer(PreviewCallback cb) {
		callback = cb;
		oneShot = false;
		withBuffer = cb != null;
	}

	public synchronized void addCallbackBuffer(byte[] buffer) {
		if (buffer != null)
			buffers.add(buffer);
	}

	public void lock() {}

	public void unlock() {}

	public void reconnect() throws IOException {}

	public boolean enableShutterSound(boolean enabled) {
		return true;
	}

	/** The system's camera has a fixed focus: reported at once, as Android does for such cameras. */
	public void autoFocus(final AutoFocusCallback cb) {
		if (cb == null)
			return;
		run(new Runnable() {
			@Override
			public void run() {
				cb.onAutoFocus(true, Camera.this);
			}
		});
	}

	public void cancelAutoFocus() {}

	private void run(Runnable work) {
		if (main != null)
			main.post(work);
		else
			work.run();
	}

	private void failed(final UltarCamera from) {
		final ErrorCallback cb;
		synchronized (this) {
			cb = errors;
		}
		if (cb == null)
			return;
		int status = from.status();
		final int error = status == UltarCamera.DENIED || status == UltarCamera.BUSY ? CAMERA_ERROR_EVICTED : CAMERA_ERROR_UNKNOWN;
		run(new Runnable() {
			@Override
			public void run() {
				cb.onError(error, Camera.this);
			}
		});
	}

	/**
	 * NV21 (the brightness of every pixel, then one V and one U for every two by two
	 * pixels) of a picture in ARGB. Width and height are even.
	 */
	static void nv21(int[] argb, int width, int height, byte[] out) {
		int uv = width * height;
		for (int y = 0; y < height; y++) {
			for (int x = 0; x < width; x++) {
				int p = argb[y * width + x];
				int r = (p >> 16) & 0xff, g = (p >> 8) & 0xff, b = p & 0xff;
				out[y * width + x] = (byte)clamp(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16);
				if ((y & 1) == 0 && (x & 1) == 0) {
					out[uv++] = (byte)clamp(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128);
					out[uv++] = (byte)clamp(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128);
				}
			}
		}
	}

	private static int clamp(int v) {
		return v < 0 ? 0 : (v > 255 ? 255 : v);
	}

	/** One preview picture: decoded once, drawn into the surface and handed to the app. */
	private void deliver(byte[] jpeg) {
		final int width, height;
		final SurfaceHolder holder;
		final PreviewCallback cb;
		final byte[] buffer;
		synchronized (this) {
			if (delivering)
				return;
			width = parameters.previewWidth;
			height = parameters.previewHeight;
			holder = display;
			int need = width * height * 3 / 2;
			if (callback != null && withBuffer && (buffers.isEmpty() || buffers.get(0).length < need)) {
				cb = null; // no buffer from the app: this picture is not for the callback
				buffer = null;
			} else {
				cb = callback;
				buffer = cb == null ? null : (withBuffer ? buffers.remove(0) : new byte[need]);
			}
			if (cb != null && oneShot)
				callback = null;
			if (cb == null && holder == null)
				return;
			delivering = true;
		}
		Bitmap decoded = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length);
		if (decoded == null) {
			// not a picture: nothing is shown and nothing handed on
			synchronized (this) {
				if (buffer != null && withBuffer)
					buffers.add(0, buffer);
				delivering = false;
			}
			return;
		}
		if (decoded.getWidth() != width || decoded.getHeight() != height)
			decoded = Bitmap.createScaledBitmap(decoded, width, height, true);
		if (cb != null) {
			int[] argb = new int[width * height];
			decoded.getPixels(argb, 0, width, 0, 0, width, height);
			nv21(argb, width, height, buffer);
		}
		final Bitmap picture = decoded;
		run(new Runnable() {
			@Override
			public void run() {
				try {
					show(holder, picture, cb, buffer);
				} finally {
					synchronized (Camera.this) {
						delivering = false;
					}
				}
			}
		});
	}

	private void show(SurfaceHolder holder, Bitmap picture, PreviewCallback cb, byte[] buffer) {
		if (holder != null) {
			Canvas canvas = holder.lockCanvas();
			if (canvas != null) {
				Rect frame = holder.getSurfaceFrame();
				int w = canvas.getWidth() > 0 ? canvas.getWidth() : frame.width();
				int h = canvas.getHeight() > 0 ? canvas.getHeight() : frame.height();
				canvas.drawBitmap(picture, null, new Rect(0, 0, w, h), (Paint)null);
				holder.unlockCanvasAndPost(canvas);
			}
		}
		if (cb != null)
			cb.onPreviewFrame(buffer, this);
	}

	/**
	 * A stream of the camera's pictures. The preview this app just closed may still hold
	 * the camera for a moment: "in use" is tried once more.
	 */
	private static UltarCamera stream(boolean full) {
		UltarCamera opened = UltarCamera.open(full);
		if (opened.status() != UltarCamera.BUSY)
			return opened;
		try {
			Thread.sleep(300);
		} catch (InterruptedException e) {
			return opened;
		}
		return UltarCamera.open(full);
	}

	private boolean wantsFull() {
		return parameters.previewWidth > SIZES[0][0] || parameters.previewHeight > SIZES[0][1];
	}

	public void startPreview() {
		final UltarCamera opened;
		synchronized (this) {
			if (released)
				throw new RuntimeException("Camera is being used after Camera.release() was called");
			if (stream != null)
				return;
			streamFull = wantsFull();
			opened = stream(streamFull);
			if (opened.status() != UltarCamera.OK)
				throw new RuntimeException("startPreview failed");
			stream = opened;
		}
		Thread reader = new Thread(new Runnable() {
			@Override
			public void run() {
				byte[] jpeg;
				while ((jpeg = opened.next()) != null) {
					synchronized (Camera.this) {
						if (stream != opened)
							break;
					}
					deliver(jpeg);
				}
				boolean ours;
				synchronized (Camera.this) {
					ours = stream == opened;
					if (ours)
						stream = null;
				}
				opened.close();
				// ended by the system (taken back, camera gone), not by the app
				if (ours)
					failed(opened);
			}
		}, "ultar-camera");
		reader.setDaemon(true);
		reader.start();
	}

	public void stopPreview() {
		UltarCamera old;
		synchronized (this) {
			old = stream;
			stream = null;
		}
		if (old != null)
			old.close();
	}

	public void release() {
		synchronized (this) {
			released = true;
			callback = null;
		}
		stopPreview();
	}

	public void takePicture(ShutterCallback shutter, PictureCallback raw, PictureCallback jpeg) {
		takePicture(shutter, raw, null, jpeg);
	}

	/**
	 * A photo: one picture of the camera in the full size, as the camera made it (JPEG).
	 * The preview stops, as on Android; raw and postview pictures are not offered.
	 */
	public void takePicture(final ShutterCallback shutter, final PictureCallback raw, PictureCallback postview, final PictureCallback jpeg) {
		synchronized (this) {
			if (released)
				throw new RuntimeException("Camera is being used after Camera.release() was called");
		}
		stopPreview();
		Thread taker = new Thread(new Runnable() {
			@Override
			public void run() {
				final UltarCamera photo = stream(true);
				byte[] newest = null, next;
				// a camera that was just started needs a moment for its exposure
				for (int i = 0; i <= SETTLE && (next = photo.next()) != null; i++)
					newest = next;
				photo.close();
				final byte[] picture = newest;
				if (picture == null) {
					failed(photo);
					return;
				}
				Camera.this.run(new Runnable() {
					@Override
					public void run() {
						if (shutter != null)
							shutter.onShutter();
						if (raw != null)
							raw.onPictureTaken(null, Camera.this);
						if (jpeg != null)
							jpeg.onPictureTaken(picture, Camera.this);
					}
				});
			}
		}, "ultar-camera-photo");
		taker.setDaemon(true);
		taker.start();
	}
}
