/* Shared between the two files of the C layer (see uw.h). */
#ifndef ULTAR_WEB_UW_INTERNAL_H
#define ULTAR_WEB_UW_INTERNAL_H

#include <wpe/webkit.h>
#include <wpe/wpe-platform.h>

#include "uw.h"

/* The display WebKit renders to: no screen, pictures go to the browser (uw_platform.c). */
WPEDisplay *uw_display_new(void);

/* WebKit rendered `buffer` for `view` (uw.c): the tab keeps it until the browser has it. */
void uw_host_buffer_rendered(WPEView *view, WPEBuffer *buffer);

/* A text field of the page in `view` got (`focused`) or lost the keyboard (uw.c); `kind` is
 * the kind code of UW_EVENT_TEXT_FIELD. */
void uw_host_text_field(WPEView *view, gboolean focused, uint32_t kind);

/* What a page asks (uw_page.c, OFFEN-PLAN 2.10b): dialogs, <select> lists, file fields and the
 * context menu of `web_view`, the tab `tab`, are queued as events and answered by the browser. */
void uw_page_connect(WebKitWebView *web_view, uint32_t tab);
/* After each turn of the loop: what WebKit copied into the clipboard of `display` since the last
 * turn becomes UW_EVENT_COPIED. */
void uw_page_clipboard(WPEDisplay *display);
/* Forgets every open question (WebKit gets "cancel" for each). */
void uw_page_shutdown(void);

/* What a field of a form lacks when the person sends it off becomes UW_EVENT_FORM of the tab `tab`, whose pages
 * `content` belongs to (uw_form.c). */
void uw_form_connect(WebKitUserContentManager *content, uint32_t tab);

/* From uw.c for uw_page.c: a new event of `kind` for `tab`, owned by the queue; the web view of
 * a tab (NULL for none); where the pointer was last on the tab, in device pixels; the tab's scale. */
UwEvent *uw_host_event(uint32_t kind, uint32_t tab);
WebKitWebView *uw_host_web_view(uint32_t tab);
void uw_host_pointer(uint32_t tab, double *x, double *y);
double uw_host_scale(uint32_t tab);

#endif
