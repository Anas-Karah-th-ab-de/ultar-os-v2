/* The WPE platform of the engine host: a display without a screen. WebKit renders every page
 * into memory buffers and hands each finished picture to the view (render_buffer); the view
 * gives it to the host, and only when the browser has read it is WebKit told that the picture
 * was shown (uw_tab_frame_done). So WebKit never renders faster than the browser reads – on a
 * slow processor no picture is rendered for nothing. Modelled on WebKit's own headless platform
 * (WPEPlatform/wpe/headless), which shows every picture on a timer instead. */
#include "uw_internal.h"

/* ---- the view ---- */

#define UW_TYPE_VIEW (uw_view_get_type())
G_DECLARE_FINAL_TYPE(UwView, uw_view, UW, VIEW, WPEView)

struct _UwView {
    WPEView parent;
    guint focus_source;
};

G_DEFINE_FINAL_TYPE(UwView, uw_view, WPE_TYPE_VIEW)

static gboolean uw_view_focus_idle(gpointer data)
{
    UwView *self = UW_VIEW(data);
    self->focus_source = 0;
    if (wpe_view_get_mapped(WPE_VIEW(self)))
        wpe_view_focus_in(WPE_VIEW(self));
    return G_SOURCE_REMOVE;
}

static void uw_view_toplevel_changed(WPEView *view, GParamSpec *pspec, gpointer data)
{
    UwView *self = UW_VIEW(view);
    WPEToplevel *toplevel = wpe_view_get_toplevel(view);
    (void)pspec;
    (void)data;
    if (!toplevel) {
        g_clear_handle_id(&self->focus_source, g_source_remove);
        wpe_view_focus_out(view);
        wpe_view_unmap(view);
        return;
    }
    int width = 0, height = 0;
    wpe_toplevel_get_size(toplevel, &width, &height);
    if (width > 0 && height > 0)
        wpe_view_resized(view, width, height);
    wpe_view_map(view);
    /* The focus comes one turn of the main loop later: WebKit then sees the page get it. */
    if (!self->focus_source)
        self->focus_source = g_idle_add(uw_view_focus_idle, self);
}

static void uw_view_constructed(GObject *object)
{
    G_OBJECT_CLASS(uw_view_parent_class)->constructed(object);
    g_signal_connect(object, "notify::toplevel", G_CALLBACK(uw_view_toplevel_changed), NULL);
}

static void uw_view_dispose(GObject *object)
{
    UwView *self = UW_VIEW(object);
    g_clear_handle_id(&self->focus_source, g_source_remove);
    G_OBJECT_CLASS(uw_view_parent_class)->dispose(object);
}

static gboolean uw_view_render_buffer(WPEView *view, WPEBuffer *buffer, const WPERectangle *damage_rects,
                                      guint n_damage_rects, GError **error)
{
    (void)damage_rects;
    (void)n_damage_rects;
    (void)error;
    uw_host_buffer_rendered(view, buffer);
    return TRUE;
}

static void uw_view_class_init(UwViewClass *klass)
{
    GObjectClass *object_class = G_OBJECT_CLASS(klass);
    WPEViewClass *view_class = WPE_VIEW_CLASS(klass);
    object_class->constructed = uw_view_constructed;
    object_class->dispose = uw_view_dispose;
    view_class->render_buffer = uw_view_render_buffer;
}

static void uw_view_init(UwView *self)
{
    (void)self;
}

/* ---- the window of a view: only keeps size and state ---- */

#define UW_TYPE_TOPLEVEL (uw_toplevel_get_type())
G_DECLARE_FINAL_TYPE(UwToplevel, uw_toplevel, UW, TOPLEVEL, WPEToplevel)

struct _UwToplevel {
    WPEToplevel parent;
};

G_DEFINE_FINAL_TYPE(UwToplevel, uw_toplevel, WPE_TYPE_TOPLEVEL)

static void uw_toplevel_constructed(GObject *object)
{
    G_OBJECT_CLASS(uw_toplevel_parent_class)->constructed(object);
    wpe_toplevel_state_changed(WPE_TOPLEVEL(object), WPE_TOPLEVEL_STATE_ACTIVE);
}

static gboolean uw_toplevel_resize_view(WPEToplevel *toplevel, WPEView *view, gpointer data)
{
    int width = 0, height = 0;
    (void)data;
    wpe_toplevel_get_size(toplevel, &width, &height);
    wpe_view_resized(view, width, height);
    return FALSE;
}

static gboolean uw_toplevel_resize(WPEToplevel *toplevel, int width, int height)
{
    wpe_toplevel_resized(toplevel, width, height);
    wpe_toplevel_foreach_view(toplevel, uw_toplevel_resize_view, NULL);
    return TRUE;
}

static void uw_toplevel_class_init(UwToplevelClass *klass)
{
    G_OBJECT_CLASS(klass)->constructed = uw_toplevel_constructed;
    WPE_TOPLEVEL_CLASS(klass)->resize = uw_toplevel_resize;
}

static void uw_toplevel_init(UwToplevel *self)
{
    (void)self;
}

/* ---- the text field of a page ---- */

/* The host shows no keyboard of its own: the on-screen keyboard is the system's and belongs to
 * the browser's window. WebKit tells this object when a text field of the page gets or loses
 * the keyboard and what is typed there; the host passes that on (UW_EVENT_TEXT_FIELD). What
 * the keyboard types comes back as key presses, so nothing is composed here. */
#define UW_TYPE_TEXT_FIELD (uw_text_field_get_type())
G_DECLARE_FINAL_TYPE(UwTextField, uw_text_field, UW, TEXT_FIELD, WPEInputMethodContext)

struct _UwTextField {
    WPEInputMethodContext parent;
    gboolean focused;
};

G_DEFINE_FINAL_TYPE(UwTextField, uw_text_field, WPE_TYPE_INPUT_METHOD_CONTEXT)

static uint32_t uw_text_field_kind(WPEInputPurpose purpose)
{
    switch (purpose) {
    case WPE_INPUT_PURPOSE_PASSWORD:
        return 2;
    case WPE_INPUT_PURPOSE_PIN:
        return 3;
    case WPE_INPUT_PURPOSE_PHONE:
        return 4;
    case WPE_INPUT_PURPOSE_DIGITS:
    case WPE_INPUT_PURPOSE_NUMBER:
        return 5;
    case WPE_INPUT_PURPOSE_EMAIL:
        return 6;
    case WPE_INPUT_PURPOSE_URL:
        return 7;
    case WPE_INPUT_PURPOSE_SEARCH:
        return 8;
    default:
        return 0;
    }
}

static void uw_text_field_report(UwTextField *self)
{
    WPEInputMethodContext *context = WPE_INPUT_METHOD_CONTEXT(self);
    /* a page that shows keys of its own (inputmode="none") wants no keyboard */
    gboolean wanted = self->focused
        && !(wpe_input_method_context_get_input_hints(context) & WPE_INPUT_HINT_INHIBIT_OSK);
    uw_host_text_field(wpe_input_method_context_get_view(context), wanted,
                       uw_text_field_kind(wpe_input_method_context_get_input_purpose(context)));
}

static void uw_text_field_focus_in(WPEInputMethodContext *context)
{
    UW_TEXT_FIELD(context)->focused = TRUE;
    uw_text_field_report(UW_TEXT_FIELD(context));
}

static void uw_text_field_focus_out(WPEInputMethodContext *context)
{
    UW_TEXT_FIELD(context)->focused = FALSE;
    uw_text_field_report(UW_TEXT_FIELD(context));
}

/* The kind of the focused field changed without the focus moving. */
static void uw_text_field_changed(GObject *object, GParamSpec *pspec, gpointer data)
{
    (void)pspec;
    (void)data;
    if (UW_TEXT_FIELD(object)->focused)
        uw_text_field_report(UW_TEXT_FIELD(object));
}

static void uw_text_field_get_preedit_string(WPEInputMethodContext *context, gchar **text, GList **underlines,
                                             guint *cursor_offset)
{
    (void)context;
    if (text)
        *text = g_strdup("");
    if (underlines)
        *underlines = NULL;
    if (cursor_offset)
        *cursor_offset = 0;
}

static void uw_text_field_constructed(GObject *object)
{
    G_OBJECT_CLASS(uw_text_field_parent_class)->constructed(object);
    g_signal_connect(object, "notify::input-purpose", G_CALLBACK(uw_text_field_changed), NULL);
    g_signal_connect(object, "notify::input-hints", G_CALLBACK(uw_text_field_changed), NULL);
}

static void uw_text_field_class_init(UwTextFieldClass *klass)
{
    WPEInputMethodContextClass *context_class = WPE_INPUT_METHOD_CONTEXT_CLASS(klass);
    G_OBJECT_CLASS(klass)->constructed = uw_text_field_constructed;
    context_class->get_preedit_string = uw_text_field_get_preedit_string;
    context_class->focus_in = uw_text_field_focus_in;
    context_class->focus_out = uw_text_field_focus_out;
}

static void uw_text_field_init(UwTextField *self)
{
    (void)self;
}

/* ---- the display ---- */

#define UW_TYPE_DISPLAY (uw_display_get_type())
G_DECLARE_FINAL_TYPE(UwDisplay, uw_display, UW, DISPLAY, WPEDisplay)

struct _UwDisplay {
    WPEDisplay parent;
    WPEClipboard *clipboard; /* what WebKit copies; uw_page.c hands it to the browser */
};

G_DEFINE_FINAL_TYPE(UwDisplay, uw_display, WPE_TYPE_DISPLAY)

static gboolean uw_display_connect(WPEDisplay *display, GError **error)
{
    (void)display;
    (void)error;
    return TRUE;
}

static WPEView *uw_display_create_view(WPEDisplay *display)
{
    return WPE_VIEW(g_object_new(UW_TYPE_VIEW, "display", display, NULL));
}

static WPEToplevel *uw_display_create_toplevel(WPEDisplay *display, guint max_views)
{
    return WPE_TOPLEVEL(g_object_new(UW_TYPE_TOPLEVEL, "display", display, "max-views", max_views, NULL));
}

static WPEInputMethodContext *uw_display_create_input_method_context(WPEDisplay *display, WPEView *view)
{
    (void)display;
    return WPE_INPUT_METHOD_CONTEXT(g_object_new(UW_TYPE_TEXT_FIELD, "view", view, NULL));
}

/* The graphics processor (Mali-400 through Ultar's own driver, system/hal/ultar-hal-mali): only
 * when the engine is started with ULTAR_WEB_GPU=1 and the driver preloaded. Then WebKit renders
 * into buffers of the render node, linear ARGB/XRGB, so the host can read them by mapping the
 * dma-buf. Otherwise no device: pages are painted by the CPU. */
#define UW_FOURCC(a, b, c, d) ((guint32)(a) | ((guint32)(b) << 8) | ((guint32)(c) << 16) | ((guint32)(d) << 24))
#define UW_DRM_FORMAT_ARGB8888 UW_FOURCC('A', 'R', '2', '4')
#define UW_DRM_FORMAT_XRGB8888 UW_FOURCC('X', 'R', '2', '4')
#define UW_DRM_MOD_LINEAR 0

static const char *uw_render_node(void)
{
    const char *gpu = g_getenv("ULTAR_WEB_GPU");
    if (!gpu || g_strcmp0(gpu, "1") != 0)
        return NULL;
    const char *node = g_getenv("ULTAR_MALI_NODE");
    return node && *node ? node : "/dev/dri/renderD128";
}

static WPEDRMDevice *uw_display_get_drm_device(WPEDisplay *display)
{
    (void)display;
    const char *node = uw_render_node();
    return node ? wpe_drm_device_new(NULL, node) : NULL;
}

static WPEBufferFormats *uw_display_get_preferred_buffer_formats(WPEDisplay *display)
{
    (void)display;
    const char *node = uw_render_node();
    if (!node)
        return NULL;
    WPEDRMDevice *device = wpe_drm_device_new(NULL, node);
    WPEBufferFormatsBuilder *builder = wpe_buffer_formats_builder_new(device);
    wpe_buffer_formats_builder_append_group(builder, device, WPE_BUFFER_FORMAT_USAGE_RENDERING);
    wpe_buffer_formats_builder_append_format(builder, UW_DRM_FORMAT_ARGB8888, UW_DRM_MOD_LINEAR);
    wpe_buffer_formats_builder_append_format(builder, UW_DRM_FORMAT_XRGB8888, UW_DRM_MOD_LINEAR);
    WPEBufferFormats *formats = wpe_buffer_formats_builder_end(builder);
    wpe_buffer_formats_builder_unref(builder);
    wpe_drm_device_unref(device);
    return formats;
}

/* The display's own clipboard: WebKit writes what a page copies into it ("Copy", Ctrl+C);
 * uw_page.c reads it after each turn and reports it to the browser, which offers it to the
 * system's clipboard. */
static WPEClipboard *uw_display_get_clipboard(WPEDisplay *display)
{
    UwDisplay *self = UW_DISPLAY(display);
    if (!self->clipboard)
        self->clipboard = wpe_clipboard_new(display);
    return self->clipboard;
}

static void uw_display_dispose(GObject *object)
{
    g_clear_object(&UW_DISPLAY(object)->clipboard);
    G_OBJECT_CLASS(uw_display_parent_class)->dispose(object);
}

static void uw_display_class_init(UwDisplayClass *klass)
{
    WPEDisplayClass *display_class = WPE_DISPLAY_CLASS(klass);
    G_OBJECT_CLASS(klass)->dispose = uw_display_dispose;
    display_class->get_clipboard = uw_display_get_clipboard;
    display_class->connect = uw_display_connect;
    display_class->create_view = uw_display_create_view;
    display_class->create_toplevel = uw_display_create_toplevel;
    display_class->create_input_method_context = uw_display_create_input_method_context;
    display_class->get_drm_device = uw_display_get_drm_device;
    display_class->get_preferred_buffer_formats = uw_display_get_preferred_buffer_formats;
}

static void uw_display_init(UwDisplay *self)
{
    (void)self;
}

WPEDisplay *uw_display_new(void)
{
    return WPE_DISPLAY(g_object_new(UW_TYPE_DISPLAY, NULL));
}
