/* The C layer of ultar-hal-wpe: everything that touches WebKit's GObject API, for the WPE WebKit
 * engine host of the Ultar Browser (external/wpe-host). The Rust side (src/ffi.rs) drives it from
 * one thread and reads what happened as plain events (uw_next_event) – this layer never calls
 * back into Rust. One engine per process. */
#ifndef ULTAR_WEB_UW_H
#define ULTAR_WEB_UW_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What happened (UwEvent.kind). */
enum {
    UW_EVENT_NONE = 0,
    UW_EVENT_SOCKET = 1,            /* the browser socket can be read (or was closed) */
    UW_EVENT_NAVIGATED = 2,         /* tab, text = address, a = can go back, b = can go forward */
    UW_EVENT_TITLE = 3,             /* tab, text = title */
    UW_EVENT_PROGRESS = 4,          /* tab, a = loading, value = share loaded 0..1 */
    UW_EVENT_SECURITY = 5,          /* tab, a = verified encrypted connection */
    UW_EVENT_FRAME = 6,             /* tab: a rendered picture waits (uw_tab_frame) */
    UW_EVENT_PERMISSION = 7,        /* tab, id = request, a = kind (1 camera … 4 notifications), text = host */
    UW_EVENT_DOWNLOAD_ASKED = 8,    /* id, text = address, text2 = name the page suggests */
    UW_EVENT_DOWNLOAD_PROGRESS = 9, /* id, n0 = bytes received, n1 = bytes expected (0 unknown) */
    UW_EVENT_DOWNLOAD_FINISHED = 10,/* id, a = complete */
    UW_EVENT_NEW_TAB = 11,          /* tab = opener, text = address */
    UW_EVENT_CRASHED = 12,          /* tab */
    UW_EVENT_TEXT_FIELD = 13,       /* tab, a = a text field of the page has the keyboard, b = its kind
                                       (0 text, 2 password, 3 PIN, 4 phone, 5 number, 6 e-mail,
                                       7 address, 8 search: the codes of the system's keyboard) */
    UW_EVENT_DIALOG = 14,           /* tab, id = request, a = 0 alert, 1 confirm, 2 prompt, 3 before leaving,
                                       text = the page's message, text2 = the prompt's preset text */
    UW_EVENT_OPTIONS = 15,          /* tab, id = request, n0/n1 = where the list opens (device pixels),
                                       text = one option per line: a digit of flags (1 enabled, 2 selected,
                                       4 group heading) and the label (line breaks of labels made spaces) */
    UW_EVENT_FILES = 16,            /* tab, id = request, a = several files, text = the accepted types, one per line */
    UW_EVENT_CONTEXT = 17,          /* tab, a = 1 editable | 2 selection, n0/n1 = where (device pixels),
                                       text = the link's address, text2 = the picture's address */
    UW_EVENT_COPIED = 18,           /* text = what a page copied ("Copy", Ctrl+C), at most 1000000 bytes */
    UW_EVENT_FILTER = 19,           /* a = whether the content filter is at work now (uw_filter) */
    UW_EVENT_CERTIFICATE = 20,      /* tab: the page was not loaded, its certificate is not taken; text = address,
                                       a = what is wrong with it (GTlsCertificateFlags), n0/n1 = since and until
                                       when it counts (seconds since 1970, 0 unknown) */
    UW_EVENT_FORM = 21              /* tab: a form was not sent, the field with the keyboard lacks something;
                                       a = 1 empty, 2 not ticked, 3 none of the choices, 4 nothing from the list,
                                       5 no file, 6 no e-mail address, 7 no web address, 8 another format, 9 too
                                       short, 10 too long, 11 too small, 12 too large, 13 no number, 14 does not
                                       fit, 15 the page's own words; text = the number or the page's words */
};

typedef struct {
    uint32_t kind;
    uint32_t tab;
    uint32_t id;
    uint32_t a;
    uint32_t b;
    double value;
    uint64_t n0;
    uint64_t n1;
    char *text;  /* owned by the event until uw_event_clear */
    char *text2;
} UwEvent;

/* How the host was started (strings may be NULL). */
typedef struct {
    const char *profile;    /* folder for cookies, storage and cache; NULL keeps nothing */
    const char *filter;     /* content-blocker list (JSON), NULL for none */
    const char *proxy;      /* the only way out (http://user:password@host:port); NULL with direct */
    int32_t direct;         /* straight to the internet, no proxy (the TV box) */
    int32_t spatial;        /* arrow keys move the focus from link to link (a remote control) */
    int32_t socket_fd;      /* the browser socket: readable → UW_EVENT_SOCKET; -1 for none */
    uint32_t memory_limit_mb; /* a page process above this is ended by WebKit; 0 for no limit */
} UwConfig;

/* The rendered picture of a tab: premultiplied BGRA rows, valid until uw_tab_frame_done. */
typedef struct {
    const uint8_t *pixels;
    size_t len;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
} UwFrame;

/* Starts WebKit. 0 on success; otherwise *error names the reason (free with uw_string_free). A content
 * filter that is compiled already is at work when this returns, so no page loads before it. */
int32_t uw_init(const UwConfig *config, char **error);
void uw_string_free(char *text);
/* The content filter: 0 none (no list, or one WebKit cannot use), 1 being compiled, 2 at work. */
uint32_t uw_filter(void);
/* Runs the main loop once; waits for something to do when may_block is not 0. */
void uw_iterate(int32_t may_block);
/* The next event, 0 when there is none. The caller clears every event it got. */
int32_t uw_next_event(UwEvent *event);
void uw_event_clear(UwEvent *event);

int32_t uw_tab_create(uint32_t tab, int32_t is_private);
/* A tab for the pages of one address in the home network: a session of its own, which keeps nothing and is
 * shared only with other tabs of the same gate, and the proxy on 127.0.0.1:gate as its only way out. */
int32_t uw_tab_create_home(uint32_t tab, uint32_t gate);
void uw_tab_close(uint32_t tab);
void uw_tab_load(uint32_t tab, const char *address);
void uw_tab_back(uint32_t tab);
void uw_tab_forward(uint32_t tab);
void uw_tab_reload(uint32_t tab);
void uw_tab_stop(uint32_t tab);
/* Size in device pixels and the scale of the screen. */
void uw_tab_resize(uint32_t tab, uint32_t width, uint32_t height, double scale);
void uw_tab_visible(uint32_t tab, int32_t visible);
/* kind: 0 move, 1 button down, 2 button up, 3 scroll (dx, dy in pixels, positive = towards the end).
 * Positions in device pixels; modifiers as WPE bits (uw_tab_key). */
void uw_tab_pointer(uint32_t tab, int32_t kind, uint32_t button, double x, double y, double dx, double dy,
                    uint32_t modifiers);
/* keycode: hardware code (evdev + 8); keyval: key symbol; modifiers: 1 Ctrl, 2 Shift, 4 Alt, 8 Meta. */
void uw_tab_key(uint32_t tab, int32_t pressed, uint32_t keycode, uint32_t keyval, uint32_t modifiers);
void uw_tab_protection(uint32_t tab, int32_t on);
/* The zoom of the page in percent (30..300; others are clamped). */
void uw_tab_zoom(uint32_t tab, uint32_t percent);
/* The waiting picture of the tab (after UW_EVENT_FRAME); 0 when there is none. */
int32_t uw_tab_frame(uint32_t tab, UwFrame *frame);
/* The browser has the picture: WebKit may render the next one. */
void uw_tab_frame_done(uint32_t tab);

void uw_permission_answer(uint32_t request, int32_t allow);
/* Answers UW_EVENT_DIALOG: ok (OK, Leave) or not (Cancel, Stay), the prompt's text (NULL for none). */
void uw_dialog_answer(uint32_t request, int32_t ok, const char *text);
/* Answers UW_EVENT_OPTIONS with the index of the chosen option, -1 for none. */
void uw_options_answer(uint32_t request, int32_t index);
/* Answers UW_EVENT_FILES with the chosen paths, one per line; NULL or empty cancels. */
void uw_files_answer(uint32_t request, const char *paths);
/* An editing command for the focused field or the selection: 0 cut, 1 copy, 2 paste, 3 select all. */
void uw_tab_edit(uint32_t tab, uint32_t command);
/* Puts `text` (UTF-8) into the focused field as a paste of plain text does: line breaks stay in a field of
 * several lines and become spaces in one of a single line; the page gets no key press. */
void uw_tab_insert(uint32_t tab, const char *text);
/* Downloads `address` in the tab's session (the picture of the context menu's "save picture"); it is
 * reported as UW_EVENT_DOWNLOAD_ASKED like every download. */
void uw_tab_download(uint32_t tab, const char *address);
/* Where a download asked for with UW_EVENT_DOWNLOAD_ASKED is written; NULL refuses it. */
void uw_download_destination(uint32_t id, const char *path);
void uw_download_cancel(uint32_t id);
/* Closes every tab and lets go of WebKit. */
void uw_shutdown(void);

#ifdef __cplusplus
}
#endif

#endif
