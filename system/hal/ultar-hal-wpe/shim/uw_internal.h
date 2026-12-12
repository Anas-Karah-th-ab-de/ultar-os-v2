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

#endif
