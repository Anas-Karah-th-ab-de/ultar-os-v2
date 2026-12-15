/* ultarmppdec – H.264 of web pages through the video unit of a Rockchip chip.
 *
 * On the TV box (RK3128: four Cortex-A7) the processor cannot decode a YouTube video in time;
 * Android does it with the chip's video unit (VDPU1, up to 1080p H.264), and so does this
 * decoder: it hands the stream to Rockchip's Media Process Platform (librockchip_mpp, the
 * library Android uses, through the kernel's /dev/vpu_service) and gives GStreamer the pictures
 * in ordinary memory - as BGRx, converted here with NEON (nv12bgrx.h), so that WebKit's own
 * converter has nothing to do (on the box it took a core of its own in plain C), or as NV12
 * where the next element wants that. WebKit takes it like any other decoder: its rank is above the
 * software decoders (avdec_h264), so it is chosen wherever the unit answers.
 *
 * Where there is no video unit (another device, the build machine) the library refuses at the
 * start of a stream; the element then fails to start and GStreamer takes the next decoder, the
 * page plays as before. Frames are matched to their input by number (the packet's "pts" carries
 * GStreamer's frame number), so reordering inside the decoder needs no bookkeeping here.
 *
 * Everything runs in a page process under the system call filter of the engine host: the
 * library opens the video unit's device and its memory allocator (ion), nothing else.
 */
#include <gst/gst.h>
#include <gst/video/video.h>
#include <gst/video/gstvideodecoder.h>
#include <gst/allocators/gstdmabuf.h>

#include <fcntl.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include <string.h>

#include "nv12bgrx.h"

#include <rockchip/mpp_buffer.h>
#include <rockchip/mpp_frame.h>
#include <rockchip/mpp_packet.h>
#include <rockchip/rk_mpi.h>

#ifndef PACKAGE
#define PACKAGE "ultar-web"
#endif

/* above the software decoders (avdec_h264: GST_RANK_PRIMARY) */
#define UMD_RANK (GST_RANK_PRIMARY + 100)
/* how long a drain waits for the last pictures, in steps of 10 ms */
#define UMD_DRAIN_STEPS 300

GST_DEBUG_CATEGORY_STATIC(ultar_mpp_dec_debug);
#define GST_CAT_DEFAULT ultar_mpp_dec_debug

#define ULTAR_TYPE_MPP_DEC (ultar_mpp_dec_get_type())
G_DECLARE_FINAL_TYPE(UltarMppDec, ultar_mpp_dec, ULTAR, MPP_DEC, GstVideoDecoder)

struct _UltarMppDec {
  GstVideoDecoder parent;
  MppCtx ctx;
  MppApi *mpi;
  GstVideoCodecState *input;
  /* the picture size the decoder announced (0 until the first one) */
  guint width, height, hstride, vstride;
  /* what the pictures leave as: BGRx (converted here) or NV12 (copied, or the decoder's own
   * buffers as dma-buf when `dmabuf`) */
  GstVideoFormat format;
  gboolean dmabuf;
  /* dma-buf was accepted by the caps but refused by an element further down (a converter that
   * cannot pass it on): ordinary memory for the rest of the stream */
  gboolean no_dmabuf;
  GstAllocator *dmabuf_allocator;
  gboolean said_eos;
  /* /dev/ion when the library's picture memory is cached (see mpp_open), -1 otherwise */
  int ion;
  /* time spent reading pictures out, for the log */
  gint64 read_us;
  guint read_count;
};

G_DEFINE_TYPE(UltarMppDec, ultar_mpp_dec, GST_TYPE_VIDEO_DECODER)

static GstStaticPadTemplate sink_template = GST_STATIC_PAD_TEMPLATE(
    "sink", GST_PAD_SINK, GST_PAD_ALWAYS,
    GST_STATIC_CAPS("video/x-h264, stream-format = (string) byte-stream, alignment = (string) au, "
                    "width = (int) [ 16, 1920 ], height = (int) [ 16, 1088 ]"));

static GstStaticPadTemplate src_template = GST_STATIC_PAD_TEMPLATE(
    "src", GST_PAD_SRC, GST_PAD_ALWAYS, GST_STATIC_CAPS(GST_VIDEO_CAPS_MAKE("{ BGRx, NV12 }")));

/* ION_IOC_SYNC of the 3.10 kernel (_IOWR('I', 7, struct ion_fd_data)): writes back and drops the
 * cache lines of a buffer, so the processor sees what the video unit wrote. */
#define UMD_ION_IOC_SYNC 0xc0084907u
struct umd_ion_fd {
  int handle;
  int fd;
};

static gboolean sync_for_cpu(UltarMppDec *self, MppBuffer buffer) {
  if (self->ion < 0)
    return TRUE;
  struct umd_ion_fd data = {0, mpp_buffer_get_fd(buffer)};
  return ioctl(self->ion, UMD_ION_IOC_SYNC, &data) == 0;
}

static void mpp_close(UltarMppDec *self) {
  if (self->ctx) {
    mpp_destroy(self->ctx);
    self->ctx = NULL;
    self->mpi = NULL;
  }
  self->width = self->height = self->hstride = self->vstride = 0;
  self->said_eos = FALSE;
  self->no_dmabuf = FALSE;
  if (self->ion >= 0) {
    close(self->ion);
    self->ion = -1;
  }
}

static gboolean mpp_open(UltarMppDec *self) {
  /* The library's picture memory cached (patched MPP, tools/release/tvbox-mpp-patch.sh): reading a
   * 720p picture from uncached memory held this thread at a full core on the box. Only where the
   * cache can be synced before each read (/dev/ion); ULTAR_MPP_UNCACHED keeps it uncached. */
  self->ion = -1;
  if (!g_getenv("ULTAR_MPP_UNCACHED")) {
    self->ion = open("/dev/ion", O_RDWR | O_CLOEXEC);
    if (self->ion >= 0)
      g_setenv("ULTAR_MPP_CACHED", "1", TRUE);
    else
      g_unsetenv("ULTAR_MPP_CACHED");
  }
  if (mpp_create(&self->ctx, &self->mpi) != MPP_OK) {
    self->ctx = NULL;
    GST_INFO_OBJECT(self, "no video unit (mpp_create)");
    mpp_close(self);
    return FALSE;
  }
  /* the input comes in whole access units (h264parse): no splitting inside the library */
  RK_U32 split = 0;
  self->mpi->control(self->ctx, MPP_DEC_SET_PARSER_SPLIT_MODE, &split);
  if (mpp_init(self->ctx, MPP_CTX_DEC, MPP_VIDEO_CodingAVC) != MPP_OK) {
    GST_INFO_OBJECT(self, "no H.264 on the video unit (mpp_init)");
    mpp_close(self);
    return FALSE;
  }
  RK_S64 wait = MPP_POLL_NON_BLOCK;
  self->mpi->control(self->ctx, MPP_SET_OUTPUT_TIMEOUT, &wait);
  return TRUE;
}

static gboolean ultar_mpp_dec_start(GstVideoDecoder *decoder) {
  return mpp_open(ULTAR_MPP_DEC(decoder));
}

static gboolean ultar_mpp_dec_stop(GstVideoDecoder *decoder) {
  UltarMppDec *self = ULTAR_MPP_DEC(decoder);
  mpp_close(self);
  gst_clear_object(&self->dmabuf_allocator);
  g_clear_pointer(&self->input, gst_video_codec_state_unref);
  return TRUE;
}

static gboolean ultar_mpp_dec_set_format(GstVideoDecoder *decoder, GstVideoCodecState *state) {
  UltarMppDec *self = ULTAR_MPP_DEC(decoder);
  g_clear_pointer(&self->input, gst_video_codec_state_unref);
  self->input = gst_video_codec_state_ref(state);
  return TRUE;
}

static gboolean ultar_mpp_dec_flush(GstVideoDecoder *decoder) {
  UltarMppDec *self = ULTAR_MPP_DEC(decoder);
  if (self->ctx)
    self->mpi->reset(self->ctx);
  self->said_eos = FALSE;
  return TRUE;
}

/* Chooses how pictures leave and tells the next element. */
static gboolean negotiate_output(UltarMppDec *self) {
  GstVideoDecoder *decoder = GST_VIDEO_DECODER(self);
  /* First the decoder's own pictures as dma-buf (no copy at all: a peer on the graphics
   * processor imports them; WebKit's GL video sink does), in the caps of GStreamer 1.24
   * (DMA_DRM) and the older ones; then BGRx (the conversion here is cheaper than any after it);
   * NV12 in ordinary memory for a peer that wants that. */
  if (!self->no_dmabuf && g_getenv("ULTAR_MPP_DMABUF")) {
    for (int drm = 0; drm <= 1; drm++) {
      GstVideoCodecState *out = gst_video_decoder_set_output_state(
          decoder, GST_VIDEO_FORMAT_NV12, self->width, self->height, self->input);
      GstCaps *caps = gst_video_info_to_caps(&out->info);
      if (drm)
        gst_caps_set_simple(caps, "format", G_TYPE_STRING, "DMA_DRM", "drm-format", G_TYPE_STRING, "NV12", NULL);
      gst_caps_set_features(caps, 0, gst_caps_features_new_single(GST_CAPS_FEATURE_MEMORY_DMABUF));
      gst_caps_replace(&out->caps, caps);
      gst_caps_unref(caps);
      gst_video_codec_state_unref(out);
      if (gst_video_decoder_negotiate(decoder)) {
        self->format = GST_VIDEO_FORMAT_NV12;
        self->dmabuf = TRUE;
        if (!self->dmabuf_allocator)
          self->dmabuf_allocator = gst_dmabuf_allocator_new();
        GST_INFO_OBJECT(self, "pictures leave as dma-buf NV12 (%s caps)", drm ? "DMA_DRM" : "NV12");
        return TRUE;
      }
    }
  }
  self->dmabuf = FALSE;
  const GstVideoFormat formats[] = {GST_VIDEO_FORMAT_BGRx, GST_VIDEO_FORMAT_NV12};
  for (guint i = 0; i < G_N_ELEMENTS(formats); i++) {
    GstVideoCodecState *out = gst_video_decoder_set_output_state(
        decoder, formats[i], self->width, self->height, self->input);
    gst_video_codec_state_unref(out);
    if (gst_video_decoder_negotiate(decoder)) {
      self->format = formats[i];
      GST_INFO_OBJECT(self, "pictures leave as %s", gst_video_format_to_string(formats[i]));
      return TRUE;
    }
  }
  return FALSE;
}

/* The output size changed (also before the first picture): tell GStreamer, then the library. */
static gboolean take_info_change(UltarMppDec *self, MppFrame frame) {
  self->width = mpp_frame_get_width(frame);
  self->height = mpp_frame_get_height(frame);
  self->hstride = mpp_frame_get_hor_stride(frame);
  self->vstride = mpp_frame_get_ver_stride(frame);
  MppFrameFormat fmt = mpp_frame_get_fmt(frame) & MPP_FRAME_FMT_MASK;
  GST_INFO_OBJECT(self, "pictures of %ux%u (stride %u, %u lines), format %d", self->width,
                  self->height, self->hstride, self->vstride, (int)fmt);
  self->mpi->control(self->ctx, MPP_DEC_SET_INFO_CHANGE_READY, NULL);
  if (fmt != MPP_FMT_YUV420SP || self->width == 0 || self->height == 0)
    return FALSE; /* 10-bit or another layout: not for this element */
  return negotiate_output(self);
}

static void release_mpp_buffer(gpointer buffer) {
  mpp_buffer_put((MppBuffer)buffer);
}

/* The decoder's own picture as dma-buf, without a copy: the memory holds a reference to the
 * library's buffer until the last user lets go of it. */
static GstFlowReturn push_dmabuf(UltarMppDec *self, GstVideoCodecFrame *codec, MppBuffer buffer) {
  GstVideoDecoder *decoder = GST_VIDEO_DECODER(self);
  int fd = mpp_buffer_get_fd(buffer);
  gsize size = mpp_buffer_get_size(buffer);
  int own = fd >= 0 ? dup(fd) : -1;
  if (own < 0)
    return gst_video_decoder_drop_frame(decoder, codec);
  GstMemory *mem = gst_dmabuf_allocator_alloc(self->dmabuf_allocator, own, size);
  mpp_buffer_inc_ref(buffer);
  static GQuark quark;
  if (!quark)
    quark = g_quark_from_static_string("ultar-mpp-buffer");
  gst_mini_object_set_qdata(GST_MINI_OBJECT(mem), quark, buffer, release_mpp_buffer);
  GstBuffer *out = gst_buffer_new();
  gst_buffer_append_memory(out, mem);
  gsize offsets[GST_VIDEO_MAX_PLANES] = {0, (gsize)self->hstride * self->vstride};
  gint strides[GST_VIDEO_MAX_PLANES] = {(gint)self->hstride, (gint)self->hstride};
  gst_buffer_add_video_meta_full(out, GST_VIDEO_FRAME_FLAG_NONE, GST_VIDEO_FORMAT_NV12, self->width,
                                 self->height, 2, offsets, strides);
  gst_buffer_replace(&codec->output_buffer, out);
  gst_buffer_unref(out);
  GstFlowReturn ret = gst_video_decoder_finish_frame(decoder, codec);
  if (ret == GST_FLOW_NOT_NEGOTIATED) {
    /* refused further down: from now on ordinary memory (this one picture is lost) */
    GST_INFO_OBJECT(self, "dma-buf refused downstream, pictures leave in ordinary memory");
    self->no_dmabuf = TRUE;
    if (negotiate_output(self))
      ret = GST_FLOW_OK;
  }
  return ret;
}

/* Every 120 pictures the mean time to read one out (cached or not) into the log. */
static void note_read(UltarMppDec *self, gint64 started) {
  self->read_us += g_get_monotonic_time() - started;
  if (++self->read_count == 120) {
    GST_INFO_OBJECT(self, "reading a picture out takes %" G_GINT64_FORMAT " us (%s memory)",
                    self->read_us / 120, self->ion >= 0 ? "cached" : "uncached");
    self->read_us = 0;
    self->read_count = 0;
  }
}

/* Copies one decoded NV12 picture into a GStreamer buffer of the frame it belongs to. */
static GstFlowReturn push_picture(UltarMppDec *self, MppFrame frame) {
  GstVideoDecoder *decoder = GST_VIDEO_DECODER(self);
  GstVideoCodecFrame *codec = gst_video_decoder_get_frame(decoder, (int)mpp_frame_get_pts(frame));
  if (!codec) {
    GST_DEBUG_OBJECT(self, "a picture without its frame (after a flush)");
    return GST_FLOW_OK;
  }
  MppBuffer buffer = mpp_frame_get_buffer(frame);
  if (!buffer || mpp_frame_get_discard(frame) || mpp_frame_get_errinfo(frame)) {
    return gst_video_decoder_drop_frame(decoder, codec);
  }
  if (self->dmabuf)
    return push_dmabuf(self, codec, buffer);
  GstFlowReturn ret = gst_video_decoder_allocate_output_frame(decoder, codec);
  if (ret != GST_FLOW_OK) {
    gst_video_decoder_release_frame(decoder, codec);
    return ret;
  }
  GstVideoCodecState *state = gst_video_decoder_get_output_state(decoder);
  GstVideoFrame video;
  if (!state || !gst_video_frame_map(&video, &state->info, codec->output_buffer, GST_MAP_WRITE)) {
    if (state)
      gst_video_codec_state_unref(state);
    return gst_video_decoder_drop_frame(decoder, codec);
  }
  if (!sync_for_cpu(self, buffer)) {
    GST_WARNING_OBJECT(self, "cache sync failed, picture memory read uncached from now on");
    close(self->ion);
    self->ion = -1;
  }
  gint64 started = g_get_monotonic_time();
  const guint8 *src = mpp_buffer_get_ptr(buffer);
  if (self->format == GST_VIDEO_FORMAT_BGRx) {
    guint8 *dst = GST_VIDEO_FRAME_PLANE_DATA(&video, 0);
    gint stride = GST_VIDEO_FRAME_PLANE_STRIDE(&video, 0);
    guint w = MIN(self->width, (guint)GST_VIDEO_FRAME_WIDTH(&video));
    guint h = MIN(self->height, (guint)GST_VIDEO_FRAME_HEIGHT(&video));
    const guint8 *src_uv = src + (gsize)self->hstride * self->vstride;
    for (guint row = 0; row < h; row++)
      umd_nv12_row_bgrx(src + (gsize)row * self->hstride, src_uv + (gsize)(row / 2) * self->hstride,
                        dst + (gsize)row * stride, (int)w);
    note_read(self, started);
    gst_video_frame_unmap(&video);
    gst_video_codec_state_unref(state);
    return gst_video_decoder_finish_frame(decoder, codec);
  }
  guint8 *y = GST_VIDEO_FRAME_PLANE_DATA(&video, 0);
  guint8 *uv = GST_VIDEO_FRAME_PLANE_DATA(&video, 1);
  gint ys = GST_VIDEO_FRAME_PLANE_STRIDE(&video, 0);
  gint uvs = GST_VIDEO_FRAME_PLANE_STRIDE(&video, 1);
  guint w = MIN(self->width, (guint)GST_VIDEO_FRAME_WIDTH(&video));
  guint h = MIN(self->height, (guint)GST_VIDEO_FRAME_HEIGHT(&video));
  for (guint row = 0; row < h; row++)
    memcpy(y + (gsize)row * ys, src + (gsize)row * self->hstride, w);
  const guint8 *src_uv = src + (gsize)self->hstride * self->vstride;
  for (guint row = 0; row < (h + 1) / 2; row++)
    memcpy(uv + (gsize)row * uvs, src_uv + (gsize)row * self->hstride, (w + 1) & ~1u);
  note_read(self, started);
  gst_video_frame_unmap(&video);
  gst_video_codec_state_unref(state);
  return gst_video_decoder_finish_frame(decoder, codec);
}

/* Takes every picture that is ready; `steps` > 0 waits up to that many 10 ms steps for more
 * (a drain), until the library says the stream ended. */
static GstFlowReturn take_pictures(UltarMppDec *self, int steps) {
  GstFlowReturn ret = GST_FLOW_OK;
  for (;;) {
    MppFrame frame = NULL;
    if (self->mpi->decode_get_frame(self->ctx, &frame) != MPP_OK)
      return GST_FLOW_ERROR;
    if (!frame) {
      if (steps-- <= 0)
        return ret;
      g_usleep(10000);
      continue;
    }
    gboolean eos = mpp_frame_get_eos(frame);
    if (mpp_frame_get_info_change(frame)) {
      if (!take_info_change(self, frame))
        ret = GST_FLOW_NOT_NEGOTIATED;
    } else if (self->width && mpp_frame_get_buffer(frame)) {
      GstFlowReturn pushed = push_picture(self, frame);
      if (pushed != GST_FLOW_OK)
        ret = pushed;
    }
    mpp_frame_deinit(&frame);
    if (eos || ret != GST_FLOW_OK)
      return ret;
  }
}

static GstFlowReturn ultar_mpp_dec_handle_frame(GstVideoDecoder *decoder, GstVideoCodecFrame *codec) {
  UltarMppDec *self = ULTAR_MPP_DEC(decoder);
  GstMapInfo map;
  if (!self->ctx || !gst_buffer_map(codec->input_buffer, &map, GST_MAP_READ)) {
    gst_video_decoder_drop_frame(decoder, codec);
    return GST_FLOW_ERROR;
  }
  MppPacket packet = NULL;
  mpp_packet_init(&packet, map.data, map.size);
  mpp_packet_set_pts(packet, codec->system_frame_number);
  /* the frame stays with the decoder base class until its picture comes back; this reference
   * is given up only after the input is unmapped (its picture may come back meanwhile) */
  gint frame_number = codec->system_frame_number;
  GstFlowReturn ret = GST_FLOW_OK;
  /* the library copies the packet; a full queue first gives back pictures */
  for (int tries = 0; tries < 200; tries++) {
    MPP_RET put = self->mpi->decode_put_packet(self->ctx, packet);
    if (put == MPP_OK)
      break;
    GST_VIDEO_DECODER_STREAM_UNLOCK(decoder);
    ret = take_pictures(self, 1);
    GST_VIDEO_DECODER_STREAM_LOCK(decoder);
    if (ret != GST_FLOW_OK || tries == 199) {
      GST_WARNING_OBJECT(self, "the video unit took no packet for frame %d", frame_number);
      break;
    }
  }
  mpp_packet_deinit(&packet);
  gst_buffer_unmap(codec->input_buffer, &map);
  gst_video_codec_frame_unref(codec);
  if (ret != GST_FLOW_OK)
    return ret;
  return take_pictures(self, 0);
}

static GstFlowReturn ultar_mpp_dec_drain(GstVideoDecoder *decoder) {
  UltarMppDec *self = ULTAR_MPP_DEC(decoder);
  if (!self->ctx || self->said_eos)
    return GST_FLOW_OK;
  MppPacket packet = NULL;
  mpp_packet_init(&packet, NULL, 0);
  mpp_packet_set_eos(packet);
  self->mpi->decode_put_packet(self->ctx, packet);
  mpp_packet_deinit(&packet);
  self->said_eos = TRUE;
  GstFlowReturn ret = take_pictures(self, UMD_DRAIN_STEPS);
  /* a new stream may follow (a seek, the next segment): the library starts over */
  self->mpi->reset(self->ctx);
  self->said_eos = FALSE;
  return ret;
}

static GstFlowReturn ultar_mpp_dec_finish(GstVideoDecoder *decoder) {
  return ultar_mpp_dec_drain(decoder);
}

static void ultar_mpp_dec_class_init(UltarMppDecClass *klass) {
  GstElementClass *element_class = GST_ELEMENT_CLASS(klass);
  GstVideoDecoderClass *decoder_class = GST_VIDEO_DECODER_CLASS(klass);
  gst_element_class_set_static_metadata(element_class, "Ultar Rockchip video unit decoder",
                                        "Codec/Decoder/Video/Hardware",
                                        "Decodes H.264 with the Rockchip video unit (MPP)",
                                        "KM Code Craft");
  gst_element_class_add_static_pad_template(element_class, &sink_template);
  gst_element_class_add_static_pad_template(element_class, &src_template);
  decoder_class->start = GST_DEBUG_FUNCPTR(ultar_mpp_dec_start);
  decoder_class->stop = GST_DEBUG_FUNCPTR(ultar_mpp_dec_stop);
  decoder_class->set_format = GST_DEBUG_FUNCPTR(ultar_mpp_dec_set_format);
  decoder_class->flush = GST_DEBUG_FUNCPTR(ultar_mpp_dec_flush);
  decoder_class->handle_frame = GST_DEBUG_FUNCPTR(ultar_mpp_dec_handle_frame);
  decoder_class->drain = GST_DEBUG_FUNCPTR(ultar_mpp_dec_drain);
  decoder_class->finish = GST_DEBUG_FUNCPTR(ultar_mpp_dec_finish);
}

static void ultar_mpp_dec_init(UltarMppDec *self) {
  self->ion = -1;
  gst_video_decoder_set_packetized(GST_VIDEO_DECODER(self), TRUE);
  gst_video_decoder_set_needs_format(GST_VIDEO_DECODER(self), TRUE);
}

static gboolean plugin_init(GstPlugin *plugin) {
  GST_DEBUG_CATEGORY_INIT(ultar_mpp_dec_debug, "ultarmppdec", 0, "Rockchip video unit decoder");
  return gst_element_register(plugin, "ultarmppdec", UMD_RANK, ULTAR_TYPE_MPP_DEC);
}

GST_PLUGIN_DEFINE(GST_VERSION_MAJOR, GST_VERSION_MINOR, ultarmpp,
                  "Video of web pages through the Rockchip video unit", plugin_init, "1.0",
                  "Proprietary", PACKAGE, "https://code-craft.tech")
