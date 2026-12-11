/* ultaraudiosink – the sound of web pages for the Ultar sound server.
 *
 * WPE WebKit plays sound in its page processes through GStreamer and asks for "autoaudiosink".
 * This plug-in registers a sink above the rank of the ALSA and sound-server sinks, so that one
 * picks it. Every buffer is written to a stream of the Ultar sound server (`ultar-audiod`,
 * protocol `system/core/ultar-audio-stream`: a 16-byte hello, an 8-byte reply, then raw PCM):
 * 48 kHz, 16 bit, stereo – the converters GStreamer puts in front of a sink do the rest.
 *
 * Nobody blocks anybody: the buffers arrive at the pace of the pipeline's clock, the socket
 * never blocks, and what the server does not take at once is dropped (whole frames, so left
 * and right never swap). Without a server the sound is dropped and the pictures still follow
 * the clock; the server is asked again a second later.
 *
 * The socket is the property "socket", by default the environment variable ULTAR_AUDIO_SOCKET
 * (set by the engine host, `external/wpe-host`). Everything here runs in a page process, under
 * the system call filter of the host: a Unix socket is all it opens.
 */
#include <gst/base/gstbasesink.h>
#include <gst/gst.h>

#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

#ifndef PACKAGE
#define PACKAGE "ultar-web"
#endif

#define UAS_RATE 48000
#define UAS_CHANNELS 2
/* bytes of one frame: two channels of 16 bits */
#define UAS_FRAME 4
#define UAS_HELLO_LEN 16
#define UAS_REPLY_LEN 8
/* how long the server may take to answer the hello (as the Rust client: 2 s) */
#define UAS_HANDSHAKE_S 2
/* a server that is not there is asked again after this long */
#define UAS_RETRY_US G_USEC_PER_SEC
/* above GST_RANK_PRIMARY (256), where the sinks of ALSA and of sound servers sit */
#define UAS_RANK (GST_RANK_PRIMARY + 100)

GST_DEBUG_CATEGORY_STATIC(ultar_audio_sink_debug);
#define GST_CAT_DEFAULT ultar_audio_sink_debug

#define ULTAR_TYPE_AUDIO_SINK (ultar_audio_sink_get_type())
G_DECLARE_FINAL_TYPE(UltarAudioSink, ultar_audio_sink, ULTAR, AUDIO_SINK, GstBaseSink)

struct _UltarAudioSink {
  GstBaseSink parent;
  /* path of the stream socket; NULL or empty: silent */
  gchar *socket;
  /* the stream; -1 while there is none */
  int fd;
  /* monotonic time before which the server is not asked again */
  gint64 retry_at;
  /* the rest of a frame of which the server took only the beginning */
  guint8 tail[UAS_FRAME];
  gsize tail_len;
  /* bytes not sent because the server was busy or away */
  guint64 dropped;
};

G_DEFINE_TYPE(UltarAudioSink, ultar_audio_sink, GST_TYPE_BASE_SINK)

enum { PROP_0, PROP_SOCKET, PROP_DROPPED };

static GstStaticPadTemplate sink_template = GST_STATIC_PAD_TEMPLATE(
    "sink", GST_PAD_SINK, GST_PAD_ALWAYS,
    GST_STATIC_CAPS("audio/x-raw, format=(string)S16LE, layout=(string)interleaved, "
                    "rate=(int)48000, channels=(int)2"));

/* Reads exactly `len` bytes; 0 when it did. */
static int uas_read_all(int fd, guint8 *into, gsize len) {
  gsize have = 0;
  while (have < len) {
    ssize_t n = recv(fd, into + have, len - have, 0);
    if (n > 0)
      have += (gsize)n;
    else if (n == 0 || errno != EINTR)
      return -1;
  }
  return 0;
}

/* Opens a stream at `path`: connects, says hello, reads the reply. The descriptor (from then
 * on non-blocking), or -1. */
static int uas_open(const gchar *path) {
  struct sockaddr_un addr;
  struct timeval limit = {.tv_sec = UAS_HANDSHAKE_S, .tv_usec = 0};
  /* magic, class media (0), direction play (1), channels, no echo cancelling, the rate and
   * unity volume (per mille) in little endian, two zero bytes */
  guint8 hello[UAS_HELLO_LEN] = {'U', 'A', 'S', '1', 0, 1, UAS_CHANNELS, 0};
  guint8 reply[UAS_REPLY_LEN];
  int fd;

  if (strlen(path) >= sizeof addr.sun_path)
    return -1;
  fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  if (fd < 0)
    return -1;
  memset(&addr, 0, sizeof addr);
  addr.sun_family = AF_UNIX;
  strcpy(addr.sun_path, path);
  GST_WRITE_UINT32_LE(hello + 8, UAS_RATE);
  GST_WRITE_UINT16_LE(hello + 12, 1000);
  if (setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit) != 0 ||
      setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit) != 0 ||
      connect(fd, (struct sockaddr *)&addr, sizeof addr) != 0 ||
      send(fd, hello, sizeof hello, MSG_NOSIGNAL) != (ssize_t)sizeof hello ||
      uas_read_all(fd, reply, sizeof reply) != 0 || memcmp(reply, "UASR", 4) != 0 ||
      reply[4] != 0 || fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK) != 0) {
    close(fd);
    return -1;
  }
  return fd;
}

static void uas_close(UltarAudioSink *self) {
  if (self->fd >= 0)
    close(self->fd);
  self->fd = -1;
  self->tail_len = 0;
}

/* The stream, opened when there is none and the server may be asked again. */
static gboolean uas_ready(UltarAudioSink *self) {
  gint64 now;
  if (self->fd >= 0)
    return TRUE;
  if (self->socket == NULL || self->socket[0] == '\0')
    return FALSE;
  now = g_get_monotonic_time();
  if (now < self->retry_at)
    return FALSE;
  self->fd = uas_open(self->socket);
  if (self->fd < 0) {
    self->retry_at = now + UAS_RETRY_US;
    GST_INFO_OBJECT(self, "no sound server at %s, the sound is dropped", self->socket);
    return FALSE;
  }
  GST_INFO_OBJECT(self, "stream to the sound server at %s", self->socket);
  return TRUE;
}

/* Sends what the server takes now. The bytes it took, or -1 when it is gone. */
static gssize uas_send(UltarAudioSink *self, const guint8 *data, gsize len) {
  gsize sent = 0;
  while (sent < len) {
    ssize_t n = send(self->fd, data + sent, len - sent, MSG_NOSIGNAL | MSG_DONTWAIT);
    if (n > 0)
      sent += (gsize)n;
    else if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
      break;
    else if (n < 0 && errno == EINTR)
      continue;
    else
      return -1;
  }
  return (gssize)sent;
}

/* Writes one buffer of whole frames: first the rest of a frame begun earlier, then as many
 * bytes as the server takes; a frame it took only the beginning of is kept to be finished,
 * everything after it is dropped. */
static void uas_write(UltarAudioSink *self, const guint8 *data, gsize len) {
  gssize sent;
  gsize part;
  if (!uas_ready(self)) {
    self->dropped += len;
    return;
  }
  if (self->tail_len > 0) {
    sent = uas_send(self, self->tail, self->tail_len);
    if (sent < 0) {
      uas_close(self);
      self->dropped += len;
      return;
    }
    memmove(self->tail, self->tail + sent, self->tail_len - (gsize)sent);
    self->tail_len -= (gsize)sent;
    if (self->tail_len > 0) {
      /* the server is still busy: this buffer is dropped, the frame stays to be finished */
      self->dropped += len;
      return;
    }
  }
  sent = uas_send(self, data, len);
  if (sent < 0) {
    uas_close(self);
    self->dropped += len;
    return;
  }
  part = (gsize)sent % UAS_FRAME;
  if (part > 0) {
    self->tail_len = UAS_FRAME - part;
    memcpy(self->tail, data + sent, self->tail_len);
    sent += (gssize)self->tail_len;
  }
  self->dropped += len - (gsize)sent;
}

static GstFlowReturn ultar_audio_sink_render(GstBaseSink *sink, GstBuffer *buffer) {
  UltarAudioSink *self = ULTAR_AUDIO_SINK(sink);
  GstMapInfo map;
  if (!gst_buffer_map(buffer, &map, GST_MAP_READ))
    return GST_FLOW_OK;
  GST_OBJECT_LOCK(self);
  /* whole frames only (the caps say so; a stray byte at the end is not sound) */
  uas_write(self, map.data, map.size - map.size % UAS_FRAME);
  GST_OBJECT_UNLOCK(self);
  gst_buffer_unmap(buffer, &map);
  return GST_FLOW_OK;
}

static gboolean ultar_audio_sink_stop(GstBaseSink *sink) {
  UltarAudioSink *self = ULTAR_AUDIO_SINK(sink);
  GST_OBJECT_LOCK(self);
  uas_close(self);
  self->retry_at = 0;
  GST_OBJECT_UNLOCK(self);
  return TRUE;
}

static void ultar_audio_sink_set_property(GObject *object, guint id, const GValue *value,
                                          GParamSpec *spec) {
  UltarAudioSink *self = ULTAR_AUDIO_SINK(object);
  switch (id) {
  case PROP_SOCKET:
    GST_OBJECT_LOCK(self);
    g_free(self->socket);
    self->socket = g_value_dup_string(value);
    uas_close(self);
    self->retry_at = 0;
    GST_OBJECT_UNLOCK(self);
    break;
  default:
    G_OBJECT_WARN_INVALID_PROPERTY_ID(object, id, spec);
  }
}

static void ultar_audio_sink_get_property(GObject *object, guint id, GValue *value,
                                          GParamSpec *spec) {
  UltarAudioSink *self = ULTAR_AUDIO_SINK(object);
  GST_OBJECT_LOCK(self);
  switch (id) {
  case PROP_SOCKET:
    g_value_set_string(value, self->socket);
    break;
  case PROP_DROPPED:
    g_value_set_uint64(value, self->dropped);
    break;
  default:
    G_OBJECT_WARN_INVALID_PROPERTY_ID(object, id, spec);
  }
  GST_OBJECT_UNLOCK(self);
}

static void ultar_audio_sink_finalize(GObject *object) {
  UltarAudioSink *self = ULTAR_AUDIO_SINK(object);
  uas_close(self);
  g_free(self->socket);
  G_OBJECT_CLASS(ultar_audio_sink_parent_class)->finalize(object);
}

static void ultar_audio_sink_class_init(UltarAudioSinkClass *klass) {
  GObjectClass *object_class = G_OBJECT_CLASS(klass);
  GstElementClass *element_class = GST_ELEMENT_CLASS(klass);
  GstBaseSinkClass *sink_class = GST_BASE_SINK_CLASS(klass);

  object_class->set_property = ultar_audio_sink_set_property;
  object_class->get_property = ultar_audio_sink_get_property;
  object_class->finalize = ultar_audio_sink_finalize;
  g_object_class_install_property(
      object_class, PROP_SOCKET,
      g_param_spec_string("socket", "Socket",
                          "Stream socket of the Ultar sound server "
                          "(default: the environment variable ULTAR_AUDIO_SOCKET)",
                          NULL, G_PARAM_READWRITE | G_PARAM_STATIC_STRINGS));
  g_object_class_install_property(
      object_class, PROP_DROPPED,
      g_param_spec_uint64("dropped", "Dropped",
                          "Bytes not sent because the server was busy or away", 0, G_MAXUINT64,
                          0, G_PARAM_READABLE | G_PARAM_STATIC_STRINGS));
  gst_element_class_set_static_metadata(element_class, "Ultar sound server sink", "Sink/Audio",
                                        "Plays through the Ultar sound server (ultar-audiod)",
                                        "KM Code Craft");
  gst_element_class_add_static_pad_template(element_class, &sink_template);
  sink_class->render = GST_DEBUG_FUNCPTR(ultar_audio_sink_render);
  sink_class->stop = GST_DEBUG_FUNCPTR(ultar_audio_sink_stop);
}

static void ultar_audio_sink_init(UltarAudioSink *self) {
  self->fd = -1;
  self->socket = g_strdup(g_getenv("ULTAR_AUDIO_SOCKET"));
}

static gboolean plugin_init(GstPlugin *plugin) {
  GST_DEBUG_CATEGORY_INIT(ultar_audio_sink_debug, "ultaraudiosink", 0, "Ultar sound server sink");
  return gst_element_register(plugin, "ultaraudiosink", UAS_RANK, ULTAR_TYPE_AUDIO_SINK);
}

GST_PLUGIN_DEFINE(GST_VERSION_MAJOR, GST_VERSION_MINOR, ultaraudio,
                  "The sound of web pages for the Ultar sound server", plugin_init, "1.0",
                  "Proprietary", PACKAGE, "https://code-craft.tech")
