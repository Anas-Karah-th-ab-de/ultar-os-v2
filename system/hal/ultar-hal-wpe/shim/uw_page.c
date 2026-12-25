/* What a page asks the person (OFFEN-PLAN 2.10b): its dialogs (alert, confirm, prompt, the question
 * before leaving), the list of a <select>, the files of <input type=file> and its context menu. WebKit
 * would show none of them in WPE; here each becomes an event (uw.h: UW_EVENT_DIALOG … UW_EVENT_CONTEXT)
 * and waits for the browser's answer, which draws its own dialog or menu. A page cannot make the host
 * hold more than UW_MAX_ASKS questions: the next one gets "cancel" at once. Single-threaded like uw.c. */
#include "uw_internal.h"

#include <string.h>

#define UW_MAX_ASKS 32
#define UW_MAX_OPTIONS 256

enum { ASK_DIALOG = 1, ASK_OPTIONS = 2, ASK_FILES = 3 };

typedef struct {
    int type;
    gpointer object; /* WebKitScriptDialog (boxed) or a GObject */
} UwAsk;

static GHashTable *asks; /* id → UwAsk */
static uint32_t next_ask;

/* Cancels and lets go of a question nobody answered. */
static void ask_free(gpointer data)
{
    UwAsk *ask = data;
    switch (ask->type) {
    case ASK_DIALOG:
        webkit_script_dialog_close(ask->object);
        webkit_script_dialog_unref(ask->object);
        break;
    case ASK_OPTIONS:
        webkit_option_menu_close(ask->object);
        g_object_unref(ask->object);
        break;
    case ASK_FILES:
        webkit_file_chooser_request_cancel(ask->object);
        g_object_unref(ask->object);
        break;
    default:
        break;
    }
    g_free(ask);
}

/* Keeps `object` until the browser answers; 0 when too many wait (the caller cancels). */
static uint32_t ask_keep(int type, gpointer object)
{
    if (!asks)
        asks = g_hash_table_new_full(g_direct_hash, g_direct_equal, NULL, ask_free);
    if (g_hash_table_size(asks) >= UW_MAX_ASKS)
        return 0;
    do {
        next_ask++;
    } while (!next_ask || g_hash_table_contains(asks, GUINT_TO_POINTER(next_ask)));
    UwAsk *ask = g_new0(UwAsk, 1);
    ask->type = type;
    ask->object = object;
    g_hash_table_insert(asks, GUINT_TO_POINTER(next_ask), ask);
    return next_ask;
}

/* The question `id` of `type`, taken out of the table (the caller frees it), NULL for none. */
static UwAsk *ask_take(uint32_t id, int type)
{
    UwAsk *ask = asks ? g_hash_table_lookup(asks, GUINT_TO_POINTER(id)) : NULL;
    if (!ask || ask->type != type)
        return NULL;
    g_hash_table_steal(asks, GUINT_TO_POINTER(id));
    return ask;
}

/* A label on one line: line breaks become spaces. */
static void one_line(GString *out, const char *text)
{
    for (const char *c = text ? text : ""; *c; c++)
        g_string_append_c(out, (*c == '\n' || *c == '\r') ? ' ' : *c);
}

/* ---- dialogs ---- */

static gboolean on_script_dialog(WebKitWebView *web_view, WebKitScriptDialog *dialog, gpointer data)
{
    uint32_t tab = GPOINTER_TO_UINT(data);
    (void)web_view;
    uint32_t kind;
    switch (webkit_script_dialog_get_dialog_type(dialog)) {
    case WEBKIT_SCRIPT_DIALOG_ALERT: kind = 0; break;
    case WEBKIT_SCRIPT_DIALOG_CONFIRM: kind = 1; break;
    case WEBKIT_SCRIPT_DIALOG_PROMPT: kind = 2; break;
    case WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM: kind = 3; break;
    default: return TRUE; /* a kind the browser has no dialog for: handled, nothing shown */
    }
    uint32_t id = ask_keep(ASK_DIALOG, webkit_script_dialog_ref(dialog));
    if (!id) {
        webkit_script_dialog_unref(dialog);
        return TRUE; /* WebKit answers "cancel" for a dialog that is closed without an answer */
    }
    UwEvent *event = uw_host_event(UW_EVENT_DIALOG, tab);
    event->id = id;
    event->a = kind;
    event->text = g_strdup(webkit_script_dialog_get_message(dialog));
    event->text2 = g_strdup(kind == 2 ? webkit_script_dialog_prompt_get_default_text(dialog) : "");
    return TRUE;
}

void uw_dialog_answer(uint32_t request, int32_t ok, const char *text)
{
    UwAsk *ask = ask_take(request, ASK_DIALOG);
    if (!ask)
        return;
    WebKitScriptDialog *dialog = ask->object;
    switch (webkit_script_dialog_get_dialog_type(dialog)) {
    case WEBKIT_SCRIPT_DIALOG_CONFIRM:
    case WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM:
        webkit_script_dialog_confirm_set_confirmed(dialog, ok != 0);
        break;
    case WEBKIT_SCRIPT_DIALOG_PROMPT:
        /* "Cancel" leaves the prompt's text unset: the page gets null */
        if (ok)
            webkit_script_dialog_prompt_set_text(dialog, text ? text : "");
        break;
    default:
        break;
    }
    ask_free(ask);
}

/* ---- <select> ---- */

static gboolean on_option_menu(WebKitWebView *web_view, WebKitOptionMenu *menu, WebKitRectangle *rect, gpointer data)
{
    uint32_t tab = GPOINTER_TO_UINT(data);
    (void)web_view;
    uint32_t id = ask_keep(ASK_OPTIONS, g_object_ref(menu));
    if (!id) {
        webkit_option_menu_close(menu);
        g_object_unref(menu);
        return TRUE;
    }
    double scale = uw_host_scale(tab);
    GString *list = g_string_new(NULL);
    guint n = MIN(webkit_option_menu_get_n_items(menu), UW_MAX_OPTIONS);
    for (guint i = 0; i < n; i++) {
        WebKitOptionMenuItem *item = webkit_option_menu_get_item(menu, i);
        int flags = (webkit_option_menu_item_is_enabled(item) ? 1 : 0)
                    | (webkit_option_menu_item_is_selected(item) ? 2 : 0)
                    | (webkit_option_menu_item_is_group_label(item) ? 4 : 0);
        if (i)
            g_string_append_c(list, '\n');
        g_string_append_c(list, (char)('0' + flags));
        one_line(list, webkit_option_menu_item_get_label(item));
    }
    UwEvent *event = uw_host_event(UW_EVENT_OPTIONS, tab);
    event->id = id;
    event->n0 = rect && rect->x > 0 ? (uint64_t)(rect->x * scale) : 0;
    event->n1 = rect && rect->y > 0 ? (uint64_t)((rect->y + rect->height) * scale) : 0;
    event->text = g_string_free(list, FALSE);
    return TRUE;
}

void uw_options_answer(uint32_t request, int32_t index)
{
    UwAsk *ask = ask_take(request, ASK_OPTIONS);
    if (!ask)
        return;
    WebKitOptionMenu *menu = ask->object;
    if (index >= 0 && (guint)index < webkit_option_menu_get_n_items(menu)) {
        WebKitOptionMenuItem *item = webkit_option_menu_get_item(menu, (guint)index);
        if (webkit_option_menu_item_is_enabled(item) && !webkit_option_menu_item_is_group_label(item))
            webkit_option_menu_activate_item(menu, (guint)index);
    }
    ask_free(ask); /* closes the list */
}

/* ---- <input type=file> ---- */

static gboolean on_file_chooser(WebKitWebView *web_view, WebKitFileChooserRequest *request, gpointer data)
{
    uint32_t tab = GPOINTER_TO_UINT(data);
    (void)web_view;
    uint32_t id = ask_keep(ASK_FILES, g_object_ref(request));
    if (!id) {
        webkit_file_chooser_request_cancel(request);
        g_object_unref(request);
        return TRUE;
    }
    GString *types = g_string_new(NULL);
    const gchar *const *mime = webkit_file_chooser_request_get_mime_types(request);
    for (guint i = 0; mime && mime[i] && i < 32; i++) {
        if (i)
            g_string_append_c(types, '\n');
        one_line(types, mime[i]);
    }
    UwEvent *event = uw_host_event(UW_EVENT_FILES, tab);
    event->id = id;
    event->a = webkit_file_chooser_request_get_select_multiple(request) ? 1 : 0;
    event->text = g_string_free(types, FALSE);
    return TRUE;
}

void uw_files_answer(uint32_t request, const char *paths)
{
    UwAsk *ask = ask_take(request, ASK_FILES);
    if (!ask)
        return;
    if (paths && *paths) {
        gchar **files = g_strsplit(paths, "\n", 17);
        WebKitFileChooserRequest *chooser = ask->object;
        /* one file for a field that takes one */
        if (!webkit_file_chooser_request_get_select_multiple(chooser) && files[0] && files[1]) {
            g_free(files[1]);
            files[1] = NULL;
        }
        webkit_file_chooser_request_select_files(chooser, (const gchar *const *)files);
        g_strfreev(files);
        g_object_unref(chooser);
        g_free(ask);
        return;
    }
    ask_free(ask); /* cancels */
}

/* ---- context menu ---- */

static gboolean on_context_menu(WebKitWebView *web_view, WebKitContextMenu *menu, WebKitHitTestResult *hit,
                                gpointer data)
{
    uint32_t tab = GPOINTER_TO_UINT(data);
    (void)web_view;
    (void)menu;
    UwEvent *event = uw_host_event(UW_EVENT_CONTEXT, tab);
    double x, y;
    uw_host_pointer(tab, &x, &y);
    event->n0 = x > 0 ? (uint64_t)x : 0;
    event->n1 = y > 0 ? (uint64_t)y : 0;
    event->a = (webkit_hit_test_result_context_is_editable(hit) ? 1 : 0)
               | (webkit_hit_test_result_context_is_selection(hit) ? 2 : 0);
    const char *link = webkit_hit_test_result_context_is_link(hit) ? webkit_hit_test_result_get_link_uri(hit) : NULL;
    const char *image = webkit_hit_test_result_context_is_image(hit) ? webkit_hit_test_result_get_image_uri(hit) : NULL;
    event->text = g_strdup(link ? link : "");
    event->text2 = g_strdup(image ? image : "");
    return TRUE; /* the browser shows its own menu */
}

void uw_tab_edit(uint32_t tab, uint32_t command)
{
    static const char *const commands[] = {WEBKIT_EDITING_COMMAND_CUT, WEBKIT_EDITING_COMMAND_COPY,
                                           WEBKIT_EDITING_COMMAND_PASTE, WEBKIT_EDITING_COMMAND_SELECT_ALL};
    WebKitWebView *web_view = uw_host_web_view(tab);
    if (!web_view || command >= G_N_ELEMENTS(commands))
        return;
    webkit_web_view_execute_editing_command(web_view, commands[command]);
}

/* An editable part of a page that takes formatted text shows a line break in a text as a space:
 * there every line but the first begins a paragraph, as when WebKit pastes plain text itself. A
 * field of a form takes the text as it is, with its own rules (its longest text, one line or
 * several). */
static void insert_lines(GObject *object, GAsyncResult *result, gpointer data)
{
    WebKitWebView *web_view = WEBKIT_WEB_VIEW(object);
    gchar *text = data;
    if (webkit_web_view_can_execute_editing_command_finish(web_view, result, NULL)) {
        gchar **lines = g_strsplit(text, "\n", -1);
        for (gchar **line = lines; *line; line++) {
            if (line != lines)
                webkit_web_view_execute_editing_command(web_view, "InsertParagraph");
            if (**line)
                webkit_web_view_execute_editing_command_with_argument(web_view, "InsertText", *line);
        }
        g_strfreev(lines);
    } else {
        webkit_web_view_execute_editing_command_with_argument(web_view, "InsertText", text);
    }
    g_free(text);
}

void uw_tab_insert(uint32_t tab, const char *text)
{
    WebKitWebView *web_view = uw_host_web_view(tab);
    if (!web_view || !text || !*text)
        return;
    if (!strchr(text, '\n')) {
        webkit_web_view_execute_editing_command_with_argument(web_view, "InsertText", text);
        return;
    }
    /* only where formatted text can stand this command is allowed ("InsertHTML" also is in a form's fields) */
    webkit_web_view_can_execute_editing_command(web_view, "Bold", NULL, insert_lines, g_strdup(text));
}

void uw_tab_download(uint32_t tab, const char *address)
{
    WebKitWebView *web_view = uw_host_web_view(tab);
    WebKitDownload *download;
    if (!web_view || !address || !*address)
        return;
    /* the session's download-started names it like every other download (uw.c) */
    download = webkit_web_view_download_uri(web_view, address);
    if (download)
        g_object_unref(download);
}

/* Largest copied text handed on (the compositor takes 1 MiB per chunk). */
#define UW_MAX_COPIED 1000000

void uw_page_clipboard(WPEDisplay *display)
{
    static gint64 seen;
    WPEClipboard *clipboard = wpe_display_get_clipboard(display);
    WPEClipboardContent *content;
    const char *text;
    gint64 count;
    UwEvent *event;
    if (!clipboard)
        return;
    count = wpe_clipboard_get_change_count(clipboard);
    if (count == seen)
        return;
    seen = count;
    /* only what WebKit itself put there (local content); the clipboard is never filled from outside */
    content = wpe_clipboard_get_content(clipboard);
    text = content ? wpe_clipboard_content_get_text(content) : NULL;
    if (!text || !*text)
        return;
    event = uw_host_event(UW_EVENT_COPIED, 0);
    event->text = g_strndup(text, UW_MAX_COPIED);
}

void uw_page_connect(WebKitWebView *web_view, uint32_t tab)
{
    gpointer data = GUINT_TO_POINTER(tab);
    g_signal_connect(web_view, "script-dialog", G_CALLBACK(on_script_dialog), data);
    g_signal_connect(web_view, "show-option-menu", G_CALLBACK(on_option_menu), data);
    g_signal_connect(web_view, "run-file-chooser", G_CALLBACK(on_file_chooser), data);
    g_signal_connect(web_view, "context-menu", G_CALLBACK(on_context_menu), data);
}

void uw_page_shutdown(void)
{
    g_clear_pointer(&asks, g_hash_table_destroy);
}
