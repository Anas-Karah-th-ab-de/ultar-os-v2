// KM Code Craft · Ultar OS – added to the Android Translation Layer by
// tools/foreign/android-ultar/apply.py (docs/archiv/integration/ultar-foreign.md § Camera).
package android.atl;

import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.UnixSocketAddress;
import java.io.EOFException;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.SocketException;

/**
 * The camera of the device for an Android app in its Ultar cell: a stream of JPEG
 * pictures from the system's camera service. The cell has no camera device; the service's
 * socket is bound into it, and the service serves exactly the apps the person allowed the
 * camera (it knows who connects from the kernel, not from this code). Nothing is ever made
 * up on this side: without pictures from the service there are none.
 *
 * Protocol (system/services/ultar-camerad/src/proto.rs): hello "UCAM" 1 <mode> 0 0, answer
 * "UCAM" 1 <status> 0 0, then pictures <length, 32 bits little endian> <JPEG>; a length of
 * 0 and one status byte end the stream.
 */
public final class UltarCamera {
	/** Statuses of the camera service. */
	public static final int OK = 0, DENIED = 1, BUSY = 2, NO_CAMERA = 3, FAILED = 4;

	private static final String SOCKET = "/.ultar-camera/camera.sock";
	private static final int MAX_PICTURE = 4 << 20;
	/** How long the number of cameras is reused. */
	private static final long COUNT_FRESH_MS = 5000;

	/** A connection to the camera service. */
	interface Wire {
		InputStream in();
		OutputStream out();
		void close();
	}

	/** How the camera service is reached. */
	interface Door {
		Wire open() throws IOException;
	}

	/** The service's socket in the cell. */
	private static final class SocketDoor implements Door {
		@Override
		public Wire open() throws IOException {
			final FileDescriptor fd;
			try {
				fd = Os.socket(OsConstants.AF_UNIX, OsConstants.SOCK_STREAM, 0);
			} catch (ErrnoException e) {
				throw new IOException("no socket");
			}
			try {
				Os.connect(fd, UnixSocketAddress.createFileSystem(SOCKET));
			} catch (ErrnoException | SocketException e) {
				shut(fd);
				throw new IOException("no camera service");
			}
			final InputStream in = new FileInputStream(fd);
			final OutputStream out = new FileOutputStream(fd);
			return new Wire() {
				@Override
				public InputStream in() {
					return in;
				}
				@Override
				public OutputStream out() {
					return out;
				}
				@Override
				public void close() {
					shut(fd);
				}
			};
		}

		/** Ends both directions first: a thread that waits for a picture wakes up. */
		private static void shut(FileDescriptor fd) {
			try {
				Os.shutdown(fd, OsConstants.SHUT_RDWR);
			} catch (ErrnoException e) {
				// not connected
			}
			try {
				Os.close(fd);
			} catch (ErrnoException e) {
				// closed already
			}
		}
	}

	/** Replaced only by the check of this directory (tools/foreign/android-ultar/check.py). */
	static Door door = new SocketDoor();

	private static long countAt;
	private static int count;

	private final Wire wire;
	private int status;

	private UltarCamera(Wire wire, int status) {
		this.wire = wire;
		this.status = status;
	}

	/**
	 * How many cameras this app could use (0 or 1): the system says so to an app whose
	 * manifest declares the camera. It says nothing about the person's answer.
	 */
	public static synchronized int count() {
		long now = System.currentTimeMillis();
		if (countAt != 0 && now - countAt < COUNT_FRESH_MS)
			return count;
		count = "count 1".equals(UltarSystem.exchange("cameras")) ? 1 : 0;
		countAt = now;
		return count;
	}

	/**
	 * Tells the system that this app is about to use the camera. OK when the person allows
	 * it and the camera service expects the app; otherwise why not.
	 */
	public static int ask() {
		String answer = UltarSystem.exchange("camera");
		if ("ready".equals(answer))
			return OK;
		if ("denied".equals(answer))
			return DENIED;
		return "none".equals(answer) ? NO_CAMERA : FAILED;
	}

	/**
	 * Asks the system, then opens a stream of the small (preview) or the full picture.
	 * Never null: {@link #status()} says whether pictures follow.
	 */
	public static UltarCamera open(boolean full) {
		int asked = ask();
		if (asked != OK)
			return new UltarCamera(null, asked);
		Wire wire;
		try {
			wire = door.open();
		} catch (IOException e) {
			return new UltarCamera(null, FAILED);
		}
		try {
			wire.out().write(new byte[] {'U', 'C', 'A', 'M', 1, (byte)(full ? 1 : 0), 0, 0});
			wire.out().flush();
			byte[] head = new byte[8];
			readFully(wire.in(), head);
			boolean ours = head[0] == 'U' && head[1] == 'C' && head[2] == 'A' && head[3] == 'M' && head[4] == 1 && head[6] == 0 && head[7] == 0;
			int status = ours && head[5] >= OK && head[5] <= FAILED ? head[5] : FAILED;
			if (status != OK) {
				wire.close();
				return new UltarCamera(null, status);
			}
			return new UltarCamera(wire, OK);
		} catch (IOException e) {
			wire.close();
			return new UltarCamera(null, FAILED);
		}
	}

	private static void readFully(InputStream in, byte[] into) throws IOException {
		int have = 0;
		while (have < into.length) {
			int n = in.read(into, have, into.length - have);
			if (n < 0)
				throw new EOFException();
			have += n;
		}
	}

	/** OK while pictures follow; otherwise why there are none (any more). */
	public synchronized int status() {
		return status;
	}

	/**
	 * The next picture (a complete JPEG), waiting for it – or null when the stream is over
	 * ({@link #status()} then says why; closed by this side: FAILED). A stream that is not
	 * exactly the protocol is over: no part of a picture is ever handed on.
	 */
	public byte[] next() {
		Wire wire;
		synchronized (this) {
			if (status != OK)
				return null;
			wire = this.wire;
		}
		int end = FAILED;
		try {
			byte[] head = new byte[4];
			readFully(wire.in(), head);
			int length = (head[0] & 0xff) | (head[1] & 0xff) << 8 | (head[2] & 0xff) << 16 | (head[3] & 0xff) << 24;
			if (length > 0 && length <= MAX_PICTURE) {
				byte[] picture = new byte[length];
				readFully(wire.in(), picture);
				return picture;
			}
			if (length == 0) {
				int why = wire.in().read();
				if (why > OK && why <= FAILED)
					end = why;
			}
		} catch (IOException e) {
			// the service is gone, or this side closed the stream
		}
		finish(end);
		return null;
	}

	private void finish(int why) {
		synchronized (this) {
			if (status != OK)
				return;
			status = why;
		}
		wire.close();
	}

	/** Ends the stream (the camera goes off when nobody else watches). */
	public void close() {
		finish(FAILED);
	}
}
