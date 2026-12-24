/*
 * pcm_ultar – the microphone, and the clocked speaker, of an app from another system
 * (docs/archiv/integration/ultar-foreign.md, "Microphone" and "PulseAudio"): an ALSA device of the Linux
 * area. It asks the Ultar sound server for a stream over the one socket the launcher bound into
 * the app's cell.
 *
 * Recording: the sound server
 * lets an app record only while the person allows exactly this app; a refused app (or one without
 * a sound server) hears silence at the speed of a microphone, as an Android app without the
 * permission does, and the sound server is asked again every second, so an answer the person
 * gives meanwhile takes effect without a restart of the app.
 *
 * `ask_after_ms N` in the device's definition: the sound server is asked only after the device
 * has recorded for N ms (silence until then). The area's PulseAudio opens its recording device for
 * a moment when it starts, although no program records; with this the microphone is not asked for.
 *
 * Playing: the device has the clock of the sound server. What the app writes waits in the device's
 * buffer and goes to the sound server as fast as that takes it (the socket holds little), so the
 * app's position is what was really taken – what PulseAudio's module-alsa-sink needs. Without a
 * sound server the sound is thrown away at the speed it would have played, and the sound server is
 * asked again every second. The stream is asked for when the app starts playing and closed when it
 * stops.
 *
 * The device is 48 kHz, stereo, 16 bit (the area's `plug` converts).
 * `echo 1` in the device's definition, or ULTAR_MIC_ECHO=1 in the app's environment (Android apps:
 * ultar-apk-run), asks the sound server to take the device's own speaker sound out of the
 * recording, as a phone does for calls and voice messages; without it the microphone is plain.
 * Built into the area by tools/foreign/make-linux-runtime.sh; checked by sound-alsa-check.sh.
 */
#define _GNU_SOURCE
#define PIC /* a loadable module: its entry is found by name (alsa/global.h) */
#include <alsa/asoundlib.h>
#include <alsa/pcm_external.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/timerfd.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#define ULTAR_SOCKET "/.ultar-sound/sound.sock"
#define ULTAR_RATE 48000u
#define ULTAR_CHANNELS 2u
#define ULTAR_FRAME 4u            /* bytes of one frame */
#define ULTAR_TICK_NS 10000000L   /* the device looks for sound every 10 ms */
#define ULTAR_AGAIN_NS 1000000000LL
#define ULTAR_CHUNK 4096u         /* bytes passed to or from the sound server at once */
#define ULTAR_SOCKET_HOLDS 8192   /* SO_SNDBUF of a play stream: what waits unheard stays small */

typedef struct {
	snd_pcm_ioplug_t io;
	char socket_path[108];
	int timer;                /* what the app polls: ticks while the device runs */
	int stream;               /* the stream of the sound server, -1: none (silence) */
	int echo;                 /* ask for echo cancellation */
	int64_t ask_after_ns;     /* recording: the sound server is asked this long after the start */
	unsigned char *ring;      /* buffer_size frames */
	snd_pcm_uframes_t frames; /* frames in the ring's size */
	uint64_t taken;           /* frames put into the ring since prepare */
	uint64_t given;           /* frames the app took since prepare */
	unsigned char part[ULTAR_FRAME];
	unsigned part_len;        /* bytes of a frame that has not arrived whole yet */
	int64_t asked_ns;         /* when the sound server was asked last */
	int64_t silent_from_ns;   /* since when silence is counted */
	uint64_t silent_frames;   /* silence given (playing: frames thrown away) since then */
	uint64_t written;         /* playing: frames the app wrote since prepare */
	uint64_t sent;            /* playing: bytes of them the sound server took (or time threw away) */
	snd_pcm_uframes_t avail_min; /* playing: the room the app waits for */
} ultar_t;

static int64_t now_ns(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return (int64_t)t.tv_sec * 1000000000LL + t.tv_nsec;
}

static int read_all(int fd, unsigned char *b, size_t n, int wait_ms)
{
	size_t have = 0;
	while (have < n) {
		struct pollfd p = { .fd = fd, .events = POLLIN };
		if (poll(&p, 1, wait_ms) <= 0)
			return -1;
		ssize_t r = read(fd, b + have, n - have);
		if (r <= 0)
			return -1;
		have += (size_t)r;
	}
	return 0;
}

/* Asks the sound server for a stream (direction 1: play, 2: record); -1: none, or refused. */
static int ultar_ask(const char *path, unsigned char direction, int echo)
{
	const int holds = ULTAR_SOCKET_HOLDS;
	const unsigned char hello[16] = {
		'U', 'A', 'S', '1',
		0,                      /* class: media */
		direction,
		ULTAR_CHANNELS, echo ? 1 : 0,
		0x80, 0xbb, 0x00, 0x00, /* 48000 */
		0xe8, 0x03,             /* volume 1000: unchanged */
		0, 0,
	};
	unsigned char reply[8];
	struct sockaddr_un a;
	int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
	if (fd < 0)
		return -1;
	memset(&a, 0, sizeof a);
	a.sun_family = AF_UNIX;
	memcpy(a.sun_path, path, strlen(path) + 1); /* the open function checked its length */
	if (connect(fd, (struct sockaddr *)&a, sizeof a) < 0
	    || write(fd, hello, sizeof hello) != (ssize_t)sizeof hello
	    || read_all(fd, reply, sizeof reply, 2000) < 0
	    || memcmp(reply, "UASR", 4) != 0 || reply[4] != 0) {
		close(fd);
		return -1;
	}
	fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
	/* playing: the device's clock is what the sound server took, not what a large socket holds */
	if (direction == 1 && setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &holds, sizeof holds) < 0) {
		/* then the app is that much ahead of what is heard */
	}
	return fd;
}

/* Puts `n` bytes (whole frames) into the ring; what does not fit is dropped (the app is late). */
static void ring_put(ultar_t *u, const unsigned char *b, size_t n)
{
	size_t frames = n / ULTAR_FRAME;
	size_t room = u->frames - (size_t)(u->taken - u->given);
	if (frames > room)
		frames = room;
	for (size_t i = 0; i < frames; i++) {
		size_t at = (size_t)((u->taken + i) % u->frames) * ULTAR_FRAME;
		if (b)
			memcpy(u->ring + at, b + i * ULTAR_FRAME, ULTAR_FRAME);
		else
			memset(u->ring + at, 0, ULTAR_FRAME);
	}
	u->taken += frames;
}

static void ultar_silence(ultar_t *u, int64_t now)
{
	uint64_t due = (uint64_t)(now - u->silent_from_ns) * ULTAR_RATE / 1000000000ULL;
	if (due > u->silent_frames) {
		uint64_t n = due - u->silent_frames;
		if (n > u->frames)
			n = u->frames;
		ring_put(u, NULL, (size_t)n * ULTAR_FRAME);
		u->silent_frames = due;
	}
}

/* Takes what the sound server recorded (or silence for the time that passed). */
static void ultar_take(ultar_t *u)
{
	unsigned char buf[ULTAR_CHUNK + ULTAR_FRAME];
	int64_t now = now_ns();
	uint64_t ticks;
	if (read(u->timer, &ticks, sizeof ticks) < 0) { /* nothing to clear */ }
	if (u->stream < 0 && now - u->asked_ns >= ULTAR_AGAIN_NS) {
		u->asked_ns = now;
		u->stream = ultar_ask(u->socket_path, 2, u->echo);
		u->part_len = 0;
	}
	if (u->stream < 0) {
		ultar_silence(u, now);
		return;
	}
	for (;;) {
		memcpy(buf, u->part, u->part_len);
		ssize_t r = read(u->stream, buf + u->part_len, ULTAR_CHUNK);
		if (r < 0 && (errno == EAGAIN || errno == EINTR))
			break;
		if (r <= 0) {
			/* the sound server closed: the microphone was taken back, or it is gone */
			close(u->stream);
			u->stream = -1;
			u->silent_from_ns = now;
			u->silent_frames = 0;
			break;
		}
		size_t have = u->part_len + (size_t)r;
		size_t whole = have - have % ULTAR_FRAME;
		ring_put(u, buf, whole);
		u->part_len = (unsigned)(have - whole);
		memcpy(u->part, buf + whole, u->part_len);
	}
}

/* Playing without a sound server: what the app wrote is thrown away at the speed it would play. */
static void ultar_discard(ultar_t *u, int64_t now)
{
	uint64_t due = (uint64_t)(now - u->silent_from_ns) * ULTAR_RATE / 1000000000ULL;
	uint64_t waiting = u->written - u->sent / ULTAR_FRAME;
	if (due > u->silent_frames) {
		uint64_t n = due - u->silent_frames;
		if (n > waiting)
			n = waiting;
		if (n >= u->frames)
			n = u->frames - 1; /* the position is counted within one buffer */
		u->sent += n * ULTAR_FRAME;
		u->silent_frames = due;
	}
}

/* Passes what the app wrote to the sound server, as much as that takes now. */
static void ultar_give(ultar_t *u)
{
	const uint64_t ring = (uint64_t)u->frames * ULTAR_FRAME;
	const uint64_t end = u->written * ULTAR_FRAME;
	uint64_t most = ring - ULTAR_FRAME; /* the position is counted within one buffer */
	int64_t now = now_ns();
	if (u->stream < 0 && now - u->asked_ns >= ULTAR_AGAIN_NS) {
		u->asked_ns = now;
		u->stream = ultar_ask(u->socket_path, 1, 0);
		/* a new stream begins with a whole frame */
		if (u->stream >= 0)
			u->sent += (ULTAR_FRAME - u->sent % ULTAR_FRAME) % ULTAR_FRAME;
	}
	if (u->stream < 0) {
		ultar_discard(u, now);
		return;
	}
	while (u->sent < end && most > 0) {
		size_t at = (size_t)(u->sent % ring);
		uint64_t n = end - u->sent;
		if (n > ring - at)
			n = ring - at;
		if (n > ULTAR_CHUNK)
			n = ULTAR_CHUNK;
		if (n > most)
			n = most;
		ssize_t r = send(u->stream, u->ring + at, (size_t)n, MSG_NOSIGNAL | MSG_DONTWAIT);
		if (r < 0 && errno == EINTR)
			continue;
		if (r < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
			break; /* the sound server has enough for now */
		if (r <= 0) {
			/* the sound server is gone: from now on the sound is thrown away in time */
			close(u->stream);
			u->stream = -1;
			u->silent_from_ns = now;
			u->silent_frames = 0;
			break;
		}
		u->sent += (uint64_t)r;
		most -= (uint64_t)r;
	}
}

static int ultar_running(const snd_pcm_ioplug_t *io)
{
	return io->state == SND_PCM_STATE_RUNNING || io->state == SND_PCM_STATE_DRAINING;
}

static snd_pcm_sframes_t ultar_pointer(snd_pcm_ioplug_t *io)
{
	ultar_t *u = io->private_data;
	if (io->stream == SND_PCM_STREAM_PLAYBACK) {
		if (ultar_running(io))
			ultar_give(u);
		return (snd_pcm_sframes_t)(u->sent / ULTAR_FRAME % io->buffer_size);
	}
	if (ultar_running(io))
		ultar_take(u);
	return (snd_pcm_sframes_t)(u->taken % io->buffer_size);
}

/* Frames the app can write now. */
static snd_pcm_uframes_t ultar_room(const ultar_t *u)
{
	uint64_t waiting = u->written * ULTAR_FRAME - u->sent;
	return (snd_pcm_uframes_t)(((uint64_t)u->frames * ULTAR_FRAME - waiting) / ULTAR_FRAME);
}

static snd_pcm_sframes_t ultar_write(ultar_t *u, const unsigned char *from, snd_pcm_uframes_t size)
{
	snd_pcm_uframes_t room = ultar_room(u);
	if (size > room)
		size = room;
	for (snd_pcm_uframes_t i = 0; i < size; i++) {
		size_t at = (size_t)((u->written + i) % u->frames) * ULTAR_FRAME;
		memcpy(u->ring + at, from + i * ULTAR_FRAME, ULTAR_FRAME);
	}
	u->written += size;
	return (snd_pcm_sframes_t)size;
}

/* Playing: the timer wakes the app; it may write when there is the room it waits for. */
static int ultar_revents(snd_pcm_ioplug_t *io, struct pollfd *pfd, unsigned int nfds,
			 unsigned short *revents)
{
	ultar_t *u = io->private_data;
	uint64_t ticks;
	*revents = nfds ? pfd->revents : 0;
	if (io->stream != SND_PCM_STREAM_PLAYBACK || !(*revents & POLLIN))
		return 0;
	if (read(u->timer, &ticks, sizeof ticks) < 0) { /* nothing to clear */ }
	if (ultar_running(io))
		ultar_give(u);
	*revents &= ~POLLIN;
	/* while the rest plays out (drain), every tick lets ALSA look at the position */
	if (io->state == SND_PCM_STATE_DRAINING || ultar_room(u) >= (u->avail_min ? u->avail_min : 1))
		*revents |= POLLOUT;
	return 0;
}

static int ultar_sw_params(snd_pcm_ioplug_t *io, snd_pcm_sw_params_t *params)
{
	ultar_t *u = io->private_data;
	return snd_pcm_sw_params_get_avail_min(params, &u->avail_min);
}

static snd_pcm_sframes_t ultar_transfer(snd_pcm_ioplug_t *io, const snd_pcm_channel_area_t *areas,
					snd_pcm_uframes_t offset, snd_pcm_uframes_t size)
{
	ultar_t *u = io->private_data;
	unsigned char *to = (unsigned char *)areas->addr + (areas->first + areas->step * offset) / 8;
	if (io->stream == SND_PCM_STREAM_PLAYBACK)
		return ultar_write(u, to, size);
	snd_pcm_uframes_t have = (snd_pcm_uframes_t)(u->taken - u->given);
	if (size > have)
		size = have;
	for (snd_pcm_uframes_t i = 0; i < size; i++) {
		size_t at = (size_t)((u->given + i) % u->frames) * ULTAR_FRAME;
		memcpy(to + i * ULTAR_FRAME, u->ring + at, ULTAR_FRAME);
	}
	u->given += size;
	return (snd_pcm_sframes_t)size;
}

static int ultar_timer(ultar_t *u, long every_ns)
{
	struct itimerspec t;
	memset(&t, 0, sizeof t);
	t.it_interval.tv_nsec = every_ns;
	t.it_value.tv_nsec = every_ns;
	return timerfd_settime(u->timer, 0, &t, NULL) < 0 ? -errno : 0;
}

static int ultar_prepare(snd_pcm_ioplug_t *io)
{
	ultar_t *u = io->private_data;
	unsigned char *ring = realloc(u->ring, io->buffer_size * ULTAR_FRAME);
	if (!ring)
		return -ENOMEM;
	u->ring = ring;
	u->frames = io->buffer_size;
	u->taken = u->given = 0;
	u->written = u->sent = 0;
	u->part_len = 0;
	/* an app that waits for room before it plays is woken too; nothing is asked for yet */
	return io->stream == SND_PCM_STREAM_PLAYBACK ? ultar_timer(u, ULTAR_TICK_NS) : 0;
}

static int ultar_start(snd_pcm_ioplug_t *io)
{
	ultar_t *u = io->private_data;
	int64_t now = now_ns();
	/* only now, when the app records or plays, is the sound server asked */
	u->asked_ns = now - ULTAR_AGAIN_NS + u->ask_after_ns;
	u->silent_from_ns = now;
	u->silent_frames = 0;
	return ultar_timer(u, ULTAR_TICK_NS);
}

static int ultar_stop(snd_pcm_ioplug_t *io)
{
	ultar_t *u = io->private_data;
	/* the app stopped: the microphone (or the play stream) is given back at once */
	if (u->stream >= 0)
		close(u->stream);
	u->stream = -1;
	return ultar_timer(u, 0);
}

static int ultar_close(snd_pcm_ioplug_t *io)
{
	ultar_t *u = io->private_data;
	if (u->stream >= 0)
		close(u->stream);
	if (u->timer >= 0)
		close(u->timer);
	free(u->ring);
	free(u);
	return 0;
}

static const snd_pcm_ioplug_callback_t ultar_callbacks = {
	.start = ultar_start,
	.stop = ultar_stop,
	.pointer = ultar_pointer,
	.transfer = ultar_transfer,
	.prepare = ultar_prepare,
	.close = ultar_close,
	.poll_revents = ultar_revents,
	.sw_params = ultar_sw_params,
};

static int ultar_constrain(ultar_t *u)
{
	/* the converting devices above this one (rate, channels) go through the mapped buffer */
	static const unsigned access[] = { SND_PCM_ACCESS_RW_INTERLEAVED, SND_PCM_ACCESS_MMAP_INTERLEAVED };
	static const unsigned formats[] = { SND_PCM_FORMAT_S16_LE };
	int err;
	if ((err = snd_pcm_ioplug_set_param_list(&u->io, SND_PCM_IOPLUG_HW_ACCESS, 2, access)) < 0
	    || (err = snd_pcm_ioplug_set_param_list(&u->io, SND_PCM_IOPLUG_HW_FORMAT, 1, formats)) < 0
	    || (err = snd_pcm_ioplug_set_param_minmax(&u->io, SND_PCM_IOPLUG_HW_CHANNELS,
						      ULTAR_CHANNELS, ULTAR_CHANNELS)) < 0
	    || (err = snd_pcm_ioplug_set_param_minmax(&u->io, SND_PCM_IOPLUG_HW_RATE,
						      ULTAR_RATE, ULTAR_RATE)) < 0
	    /* periods of about 1 ms to one second, up to four seconds in the buffer */
	    || (err = snd_pcm_ioplug_set_param_minmax(&u->io, SND_PCM_IOPLUG_HW_PERIOD_BYTES,
						      64 * ULTAR_FRAME, ULTAR_RATE * ULTAR_FRAME)) < 0
	    || (err = snd_pcm_ioplug_set_param_minmax(&u->io, SND_PCM_IOPLUG_HW_PERIODS, 2, 1024)) < 0
	    || (err = snd_pcm_ioplug_set_param_minmax(&u->io, SND_PCM_IOPLUG_HW_BUFFER_BYTES,
						      2 * 64 * ULTAR_FRAME, 4 * ULTAR_RATE * ULTAR_FRAME)) < 0)
		return err;
	return 0;
}

SND_PCM_PLUGIN_DEFINE_FUNC(ultar)
{
	snd_config_iterator_t i, next;
	const char *path = ULTAR_SOCKET;
	const char *env = getenv("ULTAR_MIC_ECHO");
	int echo = env && env[0] == '1';
	long ask_after_ms = 0;
	ultar_t *u;
	int err;

	snd_config_for_each(i, next, conf) {
		snd_config_t *n = snd_config_iterator_entry(i);
		const char *id;
		if (snd_config_get_id(n, &id) < 0)
			continue;
		if (!strcmp(id, "comment") || !strcmp(id, "type") || !strcmp(id, "hint"))
			continue;
		/* tests only: another socket than the one of the cell */
		if (!strcmp(id, "socket") && snd_config_get_string(n, &path) >= 0)
			continue;
		if (!strcmp(id, "echo")) {
			if ((err = snd_config_get_bool(n)) < 0)
				return -EINVAL;
			echo = echo || err;
			continue;
		}
		if (!strcmp(id, "ask_after_ms")) {
			if (snd_config_get_integer(n, &ask_after_ms) < 0 || ask_after_ms < 0
			    || ask_after_ms > 1000)
				return -EINVAL;
			continue;
		}
		SNDERR("Unknown field %s", id);
		return -EINVAL;
	}
	if (strlen(path) >= sizeof u->socket_path)
		return -EINVAL;
	if (!(u = calloc(1, sizeof *u)))
		return -ENOMEM;
	strcpy(u->socket_path, path);
	u->stream = -1;
	u->echo = echo;
	u->ask_after_ns = ask_after_ms * 1000000LL;
	u->timer = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC);
	if (u->timer < 0) {
		err = -errno;
		free(u);
		return err;
	}
	u->io.version = SND_PCM_IOPLUG_VERSION;
	u->io.name = stream == SND_PCM_STREAM_PLAYBACK ? "Ultar speaker" : "Ultar microphone";
	u->io.callback = &ultar_callbacks;
	u->io.private_data = u;
	u->io.poll_fd = u->timer;
	u->io.poll_events = POLLIN;
	u->io.mmap_rw = 0;
	if ((err = snd_pcm_ioplug_create(&u->io, name, stream, mode)) < 0) {
		close(u->timer);
		free(u);
		return err;
	}
	if ((err = ultar_constrain(u)) < 0) {
		snd_pcm_ioplug_delete(&u->io);
		return err;
	}
	*pcmp = u->io.pcm;
	return 0;
}

SND_PCM_PLUGIN_SYMBOL(ultar);
