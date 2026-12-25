/* The engine host's use of WebKit (see uw.h): tabs, what pages report, pictures, input,
 * site permissions, downloads and the content filter. Single-threaded: every function here is
 * called from the thread that runs uw_iterate. Nothing calls back into the Rust side; what
 * happened is queued as events. */
#include "uw_internal.h"

#include <sys/mman.h>

#include <errno.h>
#include <stdio.h>
#include <glib-unix.h>
#include <glib/gstdio.h>
#include <math.h>
#include <string.h>

/* Bounds: a page cannot make the host hold more than this. */
#define UW_MAX_REQUESTS 64
#define UW_MAX_DOWNLOADS 16
#define UW_MAX_EVENTS 4096

typedef struct {
    uint32_t id;
    uint32_t home;                     /* port of its gate for a page of the home network, else 0 */
    char *again;                       /* its load failed and is made anew in a moment (home_certificate) */
    gboolean refused;                  /* its load failed and the browser knows why: nothing is said of the end */
    WebKitWebView *web_view;
    WPEView *view;                     /* owned by web_view */
    WebKitUserContentManager *content;
    WPEBuffer *pending;                /* rendered, the browser has not read it yet */
    WPEBuffer *committed;              /* the picture the browser has */
    gboolean protection;
    gboolean filter_added;
    guint buttons;                     /* pointer buttons held, as WPE modifier bits */
    double scale;
    double pointer_x, pointer_y;       /* last pointer position, device pixels (context menu) */
} UwTab;

static struct {
    gboolean running;
    WPEDisplay *display;
    WebKitWebContext *context;
    WebKitNetworkSession *session;
    WebKitNetworkSession *private_session;
    WebKitSettings *settings;
    WebKitUserContentFilter *filter;
    uint32_t filter_state; /* what uw_filter says */
    gboolean filter_sought; /* a compiled filter is looked for (filter_wait) */
    GHashTable *tabs;      /* id → UwTab */
    GHashTable *requests;  /* id → WebKitPermissionRequest */
    GHashTable *downloads; /* id → WebKitDownload */
    GQueue events;
    char *proxy;
    uint32_t next_request;
    uint32_t next_download;
    guint socket_source;
    gboolean socket_queued;
} uw;

/* ---- events ---- */

static UwEvent *event_new(uint32_t kind, uint32_t tab)
{
    UwEvent *event = g_new0(UwEvent, 1);
    event->kind = kind;
    event->tab = tab;
    /* A full queue means the Rust side is not reading (it is gone): drop the oldest. */
    if (g_queue_get_length(&uw.events) >= UW_MAX_EVENTS) {
        UwEvent *old = g_queue_pop_head(&uw.events);
        if (old->kind == UW_EVENT_SOCKET)
            uw.socket_queued = FALSE;
        uw_event_clear(old);
        g_free(old);
    }
    g_queue_push_tail(&uw.events, event);
    return event;
}

int32_t uw_next_event(UwEvent *event)
{
    UwEvent *next = g_queue_pop_head(&uw.events);
    if (!next)
        return 0;
    if (next->kind == UW_EVENT_SOCKET)
        uw.socket_queued = FALSE;
    *event = *next;
    g_free(next);
    return 1;
}

void uw_event_clear(UwEvent *event)
{
    g_clear_pointer(&event->text, g_free);
    g_clear_pointer(&event->text2, g_free);
}

void uw_string_free(char *text)
{
    g_free(text);
}

void uw_iterate(int32_t may_block)
{
    g_main_context_iteration(NULL, may_block != 0);
    if (uw.display)
        uw_page_clipboard(uw.display);
}

static gboolean on_socket(gint fd, GIOCondition condition, gpointer data)
{
    (void)fd;
    (void)condition;
    (void)data;
    if (!uw.socket_queued) {
        uw.socket_queued = TRUE;
        event_new(UW_EVENT_SOCKET, 0);
    }
    return G_SOURCE_CONTINUE;
}

/* ---- what a page reports ---- */

static UwTab *tab_of(uint32_t id)
{
    return uw.tabs ? g_hash_table_lookup(uw.tabs, GUINT_TO_POINTER(id)) : NULL;
}

UwEvent *uw_host_event(uint32_t kind, uint32_t tab)
{
    return event_new(kind, tab);
}

WebKitWebView *uw_host_web_view(uint32_t id)
{
    UwTab *tab = tab_of(id);
    return tab ? tab->web_view : NULL;
}

void uw_host_pointer(uint32_t id, double *x, double *y)
{
    UwTab *tab = tab_of(id);
    *x = tab ? tab->pointer_x : 0;
    *y = tab ? tab->pointer_y : 0;
}

double uw_host_scale(uint32_t id)
{
    UwTab *tab = tab_of(id);
    return tab && tab->scale > 0 ? tab->scale : 1;
}

static void emit_navigated(UwTab *tab)
{
    const char *uri = webkit_web_view_get_uri(tab->web_view);
    UwEvent *event = event_new(UW_EVENT_NAVIGATED, tab->id);
    event->text = g_strdup(uri ? uri : "");
    event->a = webkit_web_view_can_go_back(tab->web_view) ? 1 : 0;
    event->b = webkit_web_view_can_go_forward(tab->web_view) ? 1 : 0;
}

static void emit_progress(UwTab *tab)
{
    UwEvent *event = event_new(UW_EVENT_PROGRESS, tab->id);
    double progress = webkit_web_view_get_estimated_load_progress(tab->web_view);
    event->a = webkit_web_view_is_loading(tab->web_view) ? 1 : 0;
    event->value = isfinite(progress) ? CLAMP(progress, 0.0, 1.0) : 0.0;
}

static void emit_security(UwTab *tab)
{
    const char *uri = webkit_web_view_get_uri(tab->web_view);
    GTlsCertificate *certificate = NULL;
    GTlsCertificateFlags errors = 0;
    gboolean secure = uri && g_str_has_prefix(uri, "https://")
        && webkit_web_view_get_tls_info(tab->web_view, &certificate, &errors) && certificate && !errors;
    event_new(UW_EVENT_SECURITY, tab->id)->a = secure ? 1 : 0;
}

static void on_uri(WebKitWebView *web_view, GParamSpec *pspec, gpointer data)
{
    UwTab *tab = data;
    (void)web_view;
    (void)pspec;
    if (!tab->again && !tab->refused)
        emit_navigated(tab);
}

static void on_title(WebKitWebView *web_view, GParamSpec *pspec, gpointer data)
{
    UwTab *tab = data;
    const char *title = webkit_web_view_get_title(web_view);
    (void)pspec;
    event_new(UW_EVENT_TITLE, tab->id)->text = g_strdup(title ? title : "");
}

static void on_progress(WebKitWebView *web_view, GParamSpec *pspec, gpointer data)
{
    UwTab *tab = data;
    (void)web_view;
    (void)pspec;
    if (!tab->again)
        emit_progress(tab);
}

static void on_load_changed(WebKitWebView *web_view, WebKitLoadEvent load_event, gpointer data)
{
    UwTab *tab = data;
    (void)web_view;
    if (tab->again)
        return;
    if (tab->refused) {
        tab->refused = load_event != WEBKIT_LOAD_FINISHED;
        return;
    }
    if (load_event == WEBKIT_LOAD_COMMITTED || load_event == WEBKIT_LOAD_FINISHED) {
        /* the history behind and ahead is known now */
        emit_navigated(tab);
        emit_security(tab);
    }
    emit_progress(tab);
}

static gboolean load_again(gpointer id)
{
    UwTab *tab = tab_of(GPOINTER_TO_UINT(id));
    char *address = tab ? g_steal_pointer(&tab->again) : NULL;
    if (address)
        webkit_web_view_load_uri(tab->web_view, address);
    g_free(address);
    return G_SOURCE_REMOVE;
}

/* The load of `address` in `tab` has just failed. What the queue says of it already, that the tab is back at the
 * page before or has no address any more, is taken back: the browser would tell the person that the page crashed. */
static void unsay_address(UwTab *tab, const char *address)
{
    for (GList *at = uw.events.head, *next; at; at = next) {
        UwEvent *event = at->data;
        next = at->next;
        if (event->kind == UW_EVENT_NAVIGATED && event->tab == tab->id && strcmp(event->text, address) != 0) {
            uw_event_clear(event);
            g_free(event);
            g_queue_delete_link(&uw.events, at);
        }
    }
}

/* The load of `address` that has just failed is made anew. */
static void load_anew(UwTab *tab, const char *address)
{
    unsay_address(tab, address);
    g_free(tab->again);
    tab->again = g_strdup(address);
    g_idle_add(load_again, GUINT_TO_POINTER(tab->id));
}

/* A device at home has a certificate it made itself: nobody vouches for it, and without it the browser
 * would have to speak to the device in the clear. The first one a host shows is taken for as long as the
 * session lasts, and the page stays marked as not secure (emit_security); another one after it is refused
 * as everywhere. Only in a tab whose gate leads to that one device, and only where its address stands, not
 * a name: the exception may count for every session of WebKit's network process, and a name can be one of
 * the internet, too – an address of the home network no other gate lets through. */
static gboolean home_certificate(UwTab *tab, const char *address, GTlsCertificate *certificate)
{
    WebKitNetworkSession *session = webkit_web_view_get_network_session(tab->web_view);
    GUri *parsed = g_uri_parse(address, G_URI_FLAGS_NONE, NULL);
    const char *host = parsed ? g_uri_get_host(parsed) : NULL;
    gboolean address_only = host && g_hostname_is_ip_address(host);
    char *name = address_only ? g_strdup_printf("uw-certificate %s:%d", host, g_uri_get_port(parsed)) : NULL;
    gboolean first = name && certificate && !g_object_get_data(G_OBJECT(session), name);
    if (first) {
        g_object_set_data_full(G_OBJECT(session), name, g_object_ref(certificate), g_object_unref);
        webkit_network_session_allow_tls_certificate_for_host(session, certificate, host);
        load_anew(tab, address);
    }
    g_free(name);
    g_clear_pointer(&parsed, g_uri_unref);
    return first;
}

/* Seconds since 1970; 0 for none. */
static uint64_t moment(GDateTime *when)
{
    gint64 seconds = when ? g_date_time_to_unix(when) : 0;
    g_clear_pointer(&when, g_date_time_unref);
    return seconds > 0 ? (uint64_t)seconds : 0;
}

/* The page is never loaded. What is wrong with the certificate is for the browser to say: WebKit would show a
 * sentence of its own in English, and there is no way past it. */
static gboolean on_tls_errors(WebKitWebView *web_view, const char *failing_uri, GTlsCertificate *certificate,
                              GTlsCertificateFlags errors, gpointer data)
{
    UwTab *tab = data;
    UwEvent *event;
    (void)web_view;
    event_new(UW_EVENT_SECURITY, tab->id)->a = 0;
    if (tab->home && home_certificate(tab, failing_uri, certificate))
        return TRUE;
    unsay_address(tab, failing_uri);
    event = event_new(UW_EVENT_CERTIFICATE, tab->id);
    event->text = g_strdup(failing_uri);
    event->a = (uint32_t)errors;
    event->n0 = moment(certificate ? g_tls_certificate_get_not_valid_before(certificate) : NULL);
    event->n1 = moment(certificate ? g_tls_certificate_get_not_valid_after(certificate) : NULL);
    tab->refused = TRUE;
    return TRUE;
}

static WebKitWebView *on_create(WebKitWebView *web_view, WebKitNavigationAction *action, gpointer data)
{
    UwTab *tab = data;
    WebKitURIRequest *request = webkit_navigation_action_get_request(action);
    const char *uri = request ? webkit_uri_request_get_uri(request) : NULL;
    (void)web_view;
    if (uri && *uri)
        event_new(UW_EVENT_NEW_TAB, tab->id)->text = g_strdup(uri);
    return NULL; /* the browser opens the tab, never the page */
}

static void on_terminated(WebKitWebView *web_view, WebKitWebProcessTerminationReason reason, gpointer data)
{
    UwTab *tab = data;
    (void)web_view;
    /* why, in the app's log: on the TV box a page that only ended silently could not be told apart */
    fprintf(stderr, "ultar-web-engine: page process of tab %u ended: %s\n", tab->id,
        reason == WEBKIT_WEB_PROCESS_EXCEEDED_MEMORY_LIMIT ? "exceeded the memory limit"
        : reason == WEBKIT_WEB_PROCESS_TERMINATED_BY_API ? "ended by the engine"
        : "crashed");
    event_new(UW_EVENT_CRASHED, tab->id);
}

/* ---- video in the formats the device decodes ----
 * YouTube offers a page VP9 and AV1 first; on a small processor (the TV box: four Cortex-A7, no
 * decoder of its own for either) they cannot be decoded in time and fill the page's memory. The
 * page is told that only H.264 and AAC/Opus exist - what the box's video unit and every processor
 * here decode - so it sends those, as YouTube does for televisions. Above 1080 lines nothing is
 * offered either. Only on YouTube's own addresses; other pages see the real answers. */
static const char *const MEDIA_SCRIPT =
    "(function(){"
    "var no=/vp0?9|vp8|av01|hev1|hvc1|dvh/i;"
    "function tall(t){var m=/height=(\\d+)/.exec(t);return m&&+m[1]>1080;}"
    "var M=window.MediaSource;"
    "if(M&&M.isTypeSupported){var s=M.isTypeSupported.bind(M);"
    "M.isTypeSupported=function(t){return no.test(t)||tall(t)?false:s(t);};}"
    "var E=window.HTMLMediaElement;"
    "if(E&&E.prototype.canPlayType){var c=E.prototype.canPlayType;"
    "E.prototype.canPlayType=function(t){return no.test(t)?'':c.call(this,t);};}"
    "var C=navigator.mediaCapabilities;"
    "if(C&&C.decodingInfo){var d=C.decodingInfo.bind(C);"
    "C.decodingInfo=function(q){var v=q&&q.video;"
    "if(v&&(no.test(v.contentType||'')||v.height>1080))"
    "return Promise.resolve({supported:false,smooth:false,powerEfficient:false});return d(q);};}"
    "})();";

static const char *const MEDIA_SCRIPT_SITES[] = {
    "https://www.youtube.com/*", "https://m.youtube.com/*", "https://youtube.com/*",
    "https://www.youtube-nocookie.com/*", NULL};

static void media_script_add(WebKitUserContentManager *content)
{
    WebKitUserScript *script = webkit_user_script_new(MEDIA_SCRIPT, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
        WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START, MEDIA_SCRIPT_SITES, NULL);
    webkit_user_content_manager_add_script(content, script);
    webkit_user_script_unref(script);
}

/* ---- site permissions ---- */

/* The right a page asks for: 1 camera, 2 microphone, 3 location, 4 notifications; 0 for anything
 * the browser has no question for (it is refused). Camera and microphone in one request are
 * refused too: one answer must not grant two rights. */
static uint32_t permission_kind(WebKitPermissionRequest *request)
{
    if (WEBKIT_IS_GEOLOCATION_PERMISSION_REQUEST(request))
        return 3;
    if (WEBKIT_IS_NOTIFICATION_PERMISSION_REQUEST(request))
        return 4;
    if (WEBKIT_IS_USER_MEDIA_PERMISSION_REQUEST(request)) {
        WebKitUserMediaPermissionRequest *media = WEBKIT_USER_MEDIA_PERMISSION_REQUEST(request);
        gboolean audio = webkit_user_media_permission_is_for_audio_device(media);
        gboolean video = webkit_user_media_permission_is_for_video_device(media);
        if (video && !audio)
            return 1;
        if (audio && !video)
            return 2;
    }
    return 0;
}

static gboolean on_permission(WebKitWebView *web_view, WebKitPermissionRequest *request, gpointer data)
{
    UwTab *tab = data;
    uint32_t kind = permission_kind(request);
    if (!kind || g_hash_table_size(uw.requests) >= UW_MAX_REQUESTS) {
        webkit_permission_request_deny(request);
        return TRUE;
    }
    do {
        uw.next_request++;
    } while (!uw.next_request || g_hash_table_contains(uw.requests, GUINT_TO_POINTER(uw.next_request)));
    g_hash_table_insert(uw.requests, GUINT_TO_POINTER(uw.next_request), g_object_ref(request));
    UwEvent *event = event_new(UW_EVENT_PERMISSION, tab->id);
    event->id = uw.next_request;
    event->a = kind;
    const char *uri = webkit_web_view_get_uri(web_view);
    GUri *parsed = uri ? g_uri_parse(uri, G_URI_FLAGS_NONE, NULL) : NULL;
    const char *host = parsed ? g_uri_get_host(parsed) : NULL;
    event->text = g_strdup(host ? host : "");
    g_clear_pointer(&parsed, g_uri_unref);
    return TRUE;
}

void uw_permission_answer(uint32_t request, int32_t allow)
{
    WebKitPermissionRequest *pending = uw.requests ? g_hash_table_lookup(uw.requests, GUINT_TO_POINTER(request)) : NULL;
    if (!pending)
        return;
    if (allow)
        webkit_permission_request_allow(pending);
    else
        webkit_permission_request_deny(pending);
    g_hash_table_remove(uw.requests, GUINT_TO_POINTER(request));
}

/* ---- downloads ---- */

static uint32_t download_id(WebKitDownload *download)
{
    return GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(download), "uw-id"));
}

static gboolean on_download_destination(WebKitDownload *download, const char *suggested, gpointer data)
{
    WebKitURIRequest *request = webkit_download_get_request(download);
    const char *uri = request ? webkit_uri_request_get_uri(request) : NULL;
    UwEvent *event = event_new(UW_EVENT_DOWNLOAD_ASKED, 0);
    (void)data;
    event->id = download_id(download);
    event->text = g_strdup(uri ? uri : "");
    event->text2 = g_strdup(suggested ? suggested : "");
    return TRUE; /* the Rust side names the file (uw_download_destination) */
}

static void on_download_data(WebKitDownload *download, guint64 length, gpointer data)
{
    WebKitURIResponse *response = webkit_download_get_response(download);
    UwEvent *event = event_new(UW_EVENT_DOWNLOAD_PROGRESS, 0);
    (void)length;
    (void)data;
    event->id = download_id(download);
    event->n0 = webkit_download_get_received_data_length(download);
    event->n1 = response ? webkit_uri_response_get_content_length(response) : 0;
}

static void on_download_failed(WebKitDownload *download, GError *error, gpointer data)
{
    (void)error;
    (void)data;
    g_object_set_data(G_OBJECT(download), "uw-failed", GUINT_TO_POINTER(1));
}

static void on_download_finished(WebKitDownload *download, gpointer data)
{
    UwEvent *event = event_new(UW_EVENT_DOWNLOAD_FINISHED, 0);
    (void)data;
    event->id = download_id(download);
    event->a = g_object_get_data(G_OBJECT(download), "uw-failed") ? 0 : 1;
    g_signal_handlers_disconnect_by_data(download, &uw);
    g_hash_table_remove(uw.downloads, GUINT_TO_POINTER(event->id));
}

static void on_download_started(WebKitNetworkSession *session, WebKitDownload *download, gpointer data)
{
    (void)session;
    (void)data;
    if (g_hash_table_size(uw.downloads) >= UW_MAX_DOWNLOADS) {
        webkit_download_cancel(download);
        return;
    }
    do {
        uw.next_download++;
    } while (!uw.next_download || g_hash_table_contains(uw.downloads, GUINT_TO_POINTER(uw.next_download)));
    g_object_set_data(G_OBJECT(download), "uw-id", GUINT_TO_POINTER(uw.next_download));
    g_hash_table_insert(uw.downloads, GUINT_TO_POINTER(uw.next_download), g_object_ref(download));
    g_signal_connect(download, "decide-destination", G_CALLBACK(on_download_destination), &uw);
    g_signal_connect(download, "received-data", G_CALLBACK(on_download_data), &uw);
    g_signal_connect(download, "failed", G_CALLBACK(on_download_failed), &uw);
    g_signal_connect(download, "finished", G_CALLBACK(on_download_finished), &uw);
}

void uw_download_destination(uint32_t id, const char *path)
{
    WebKitDownload *download = uw.downloads ? g_hash_table_lookup(uw.downloads, GUINT_TO_POINTER(id)) : NULL;
    if (!download)
        return;
    if (path && *path)
        webkit_download_set_destination(download, path);
    else
        webkit_download_cancel(download);
}

void uw_download_cancel(uint32_t id)
{
    WebKitDownload *download = uw.downloads ? g_hash_table_lookup(uw.downloads, GUINT_TO_POINTER(id)) : NULL;
    if (download)
        webkit_download_cancel(download);
}

/* ---- the content filter ---- */

uint32_t uw_filter(void)
{
    return uw.filter_sought ? 1 : uw.filter_state;
}

/* The search for a compiled filter is over, or compiling it: the browser is told what became of it. */
static void filter_became(uint32_t state)
{
    uw.filter_sought = FALSE;
    uw.filter_state = state;
    event_new(UW_EVENT_FILTER, 0)->a = state;
}

static void tab_apply_filter(UwTab *tab)
{
    gboolean want = tab->protection && uw.filter;
    if (want && !tab->filter_added)
        webkit_user_content_manager_add_filter(tab->content, uw.filter);
    else if (!want && tab->filter_added)
        webkit_user_content_manager_remove_filter(tab->content, uw.filter);
    tab->filter_added = want;
}

/* The compiled filter (WebKit's automaton) is named after the list it came from: the content
 * hash in "<list>.id" beside it (written with the list into the bundle), else its size and time
 * of change. It is looked up first in "<list>.store" beside the list – the bundle carries it
 * compiled by the same WebKit for ARMv7, read only –, then in the profile; only when neither
 * has it, WebKit compiles the list into the profile (on the TV box a minute and some 300 MB).
 * The probe external/wpe-host/examples/shot.rs waits for "ContentRuleList-" + this name. */
typedef struct {
    WebKitUserContentFilterStore *store;  /* the profile's */
    char *identifier;
    char *path;
    gint64 started;
    gboolean keep_none;                   /* the bundle's was taken: the profile keeps nothing */
} UwFilterJob;

static void filter_job_free(UwFilterJob *job)
{
    g_object_unref(job->store);
    g_free(job->identifier);
    g_free(job->path);
    g_free(job);
}

/* The most memory this process has held so far in KiB (VmHWM), 0 if unknown: WebKit compiles the
 * filter in this process, and the box has 1 GB for everything. */
static guint64 peak_kib(void)
{
    char *status = NULL;
    guint64 kib = 0;
    if (g_file_get_contents("/proc/self/status", &status, NULL, NULL)) {
        const char *line = strstr(status, "VmHWM:");
        if (line)
            kib = g_ascii_strtoull(line + strlen("VmHWM:"), NULL, 10);
        g_free(status);
    }
    return kib;
}

static void filter_use(WebKitUserContentFilter *filter)
{
    if (!uw.running || uw.filter) {
        webkit_user_content_filter_unref(filter);
        return;
    }
    GHashTableIter iter;
    gpointer tab;
    uw.filter = filter;
    g_hash_table_iter_init(&iter, uw.tabs);
    while (g_hash_table_iter_next(&iter, NULL, &tab))
        tab_apply_filter(tab);
    filter_became(2);
}

static double seconds_since(gint64 started)
{
    return (double)(g_get_monotonic_time() - started) / G_USEC_PER_SEC;
}

/* What the profile holds besides the list in use is never loaded again: it goes (an earlier
 * list, a compilation that was cut off). */
static void on_filter_identifiers(GObject *source, GAsyncResult *result, gpointer data)
{
    UwFilterJob *job = data;
    gchar **identifiers =
        webkit_user_content_filter_store_fetch_identifiers_finish(WEBKIT_USER_CONTENT_FILTER_STORE(source), result);
    for (gchar **id = identifiers; id && *id; id++)
        if (job->keep_none || strcmp(*id, job->identifier) != 0)
            webkit_user_content_filter_store_remove(job->store, *id, NULL, NULL, NULL);
    g_strfreev(identifiers);
    filter_job_free(job);
}

static void filter_tidy(UwFilterJob *job)
{
    webkit_user_content_filter_store_fetch_identifiers(job->store, NULL, on_filter_identifiers, job);
}

static void on_filter_compiled(GObject *source, GAsyncResult *result, gpointer data)
{
    UwFilterJob *job = data;
    GError *error = NULL;
    WebKitUserContentFilter *filter =
        webkit_user_content_filter_store_save_finish(WEBKIT_USER_CONTENT_FILTER_STORE(source), result, &error);
    if (!filter) {
        g_printerr("ultar-web-engine: content filter: %s\n", error ? error->message : "not compiled");
        g_clear_error(&error);
        filter_job_free(job);
        if (uw.running)
            filter_became(0);
        return;
    }
    g_printerr("ultar-web-engine: content filter: compiled in %.1f s, peak memory of the engine %" G_GUINT64_FORMAT
               " MiB\n",
               seconds_since(job->started), peak_kib() / 1024);
    filter_use(filter);
    filter_tidy(job);
}

static void on_filter_loaded(GObject *source, GAsyncResult *result, gpointer data)
{
    UwFilterJob *job = data;
    WebKitUserContentFilter *filter =
        webkit_user_content_filter_store_load_finish(WEBKIT_USER_CONTENT_FILTER_STORE(source), result, NULL);
    if (filter) {
        g_printerr("ultar-web-engine: content filter: loaded from the profile in %.1f s\n", seconds_since(job->started));
        filter_use(filter);
        filter_tidy(job);
        return;
    }
    if (uw.running)
        filter_became(1);
    GFile *file = g_file_new_for_path(job->path);
    webkit_user_content_filter_store_save_from_file(job->store, job->identifier, file, NULL, on_filter_compiled, job);
    g_object_unref(file);
}

static void on_bundle_filter_loaded(GObject *source, GAsyncResult *result, gpointer data)
{
    UwFilterJob *job = data;
    WebKitUserContentFilter *filter =
        webkit_user_content_filter_store_load_finish(WEBKIT_USER_CONTENT_FILTER_STORE(source), result, NULL);
    g_object_unref(source);
    if (filter) {
        g_printerr("ultar-web-engine: content filter: loaded from the bundle in %.1f s\n", seconds_since(job->started));
        filter_use(filter);
        job->keep_none = TRUE;
        filter_tidy(job);
        return;
    }
    webkit_user_content_filter_store_load(job->store, job->identifier, NULL, on_filter_loaded, job);
}

/* "ultar-" + the content hash from "<list>.id" (8 to 64 hexadecimal digits), else size and time of
 * change of the list; NULL when the list is not there. */
static char *filter_identifier(const char *list)
{
    char *id_path = g_strconcat(list, ".id", NULL);
    char *text = NULL;
    char *identifier = NULL;
    if (g_file_get_contents(id_path, &text, NULL, NULL)) {
        char *hash = g_strstrip(text);
        size_t length = strlen(hash);
        gboolean hex = length >= 8 && length <= 64;
        for (size_t i = 0; hex && i < length; i++)
            hex = g_ascii_isxdigit(hash[i]) && !g_ascii_isupper(hash[i]);
        if (hex)
            identifier = g_strconcat("ultar-", hash, NULL);
        g_free(text);
    }
    g_free(id_path);
    GStatBuf meta;
    if (!identifier && g_stat(list, &meta) == 0)
        identifier = g_strdup_printf("ultar-%" G_GINT64_FORMAT "-%" G_GINT64_FORMAT, (gint64)meta.st_size,
                                     (gint64)meta.st_mtime);
    return identifier;
}

static void filter_load(const UwConfig *config)
{
    char *identifier = filter_identifier(config->filter);
    if (!identifier) {
        g_printerr("ultar-web-engine: content filter: %s: %s\n", config->filter, g_strerror(errno));
        return;
    }
    char *folder = config->profile ? g_build_filename(config->profile, "filter", NULL)
                                   : g_dir_make_tmp("ultar-web-filter-XXXXXX", NULL);
    if (!folder) {
        g_free(identifier);
        return;
    }
    uw.filter_sought = TRUE;
    UwFilterJob *job = g_new0(UwFilterJob, 1);
    job->store = webkit_user_content_filter_store_new(folder);
    job->identifier = identifier;
    job->path = g_strdup(config->filter);
    job->started = g_get_monotonic_time();
    char *bundled = g_strconcat(config->filter, ".store", NULL);
    if (g_file_test(bundled, G_FILE_TEST_IS_DIR)) {
        WebKitUserContentFilterStore *store = webkit_user_content_filter_store_new(bundled);
        webkit_user_content_filter_store_load(store, job->identifier, NULL, on_bundle_filter_loaded, job);
    } else {
        webkit_user_content_filter_store_load(job->store, job->identifier, NULL, on_filter_loaded, job);
    }
    g_free(bundled);
    g_free(folder);
}

/* Until the stores have been looked through (each a file to read; at most five seconds): no page
 * loads before a filter that is compiled already. Compiling one is not waited for. */
static void filter_wait(void)
{
    gint64 until = g_get_monotonic_time() + 5 * G_USEC_PER_SEC;
    while (uw.filter_sought && g_get_monotonic_time() < until)
        if (!g_main_context_iteration(NULL, FALSE))
            g_usleep(1000);
}

/* ---- pictures ---- */

void uw_host_buffer_rendered(WPEView *view, WPEBuffer *buffer)
{
    UwTab *tab = g_object_get_data(G_OBJECT(view), "uw-tab");
    if (!tab)
        return;
    g_set_object(&tab->pending, buffer);
    event_new(UW_EVENT_FRAME, tab->id);
}

/* ---- text fields ---- */

void uw_host_text_field(WPEView *view, gboolean focused, uint32_t kind)
{
    UwTab *tab = view ? g_object_get_data(G_OBJECT(view), "uw-tab") : NULL;
    if (!tab)
        return;
    UwEvent *event = event_new(UW_EVENT_TEXT_FIELD, tab->id);
    event->a = focused ? 1 : 0;
    event->b = focused ? kind : 0;
}

static void uw_unmap(gpointer data)
{
    GBytes *bytes = data;
    gsize len = 0;
    gconstpointer p = g_bytes_get_data(bytes, &len);
    munmap((void *)p, len);
    g_bytes_unref(bytes);
}

/* A picture the graphics processor rendered (ULTAR_WEB_GPU): a linear ARGB/XRGB dma-buf, read by
 * mapping it. The mapping stays with the buffer, which WebKit uses again for later pictures. */
static gboolean uw_dma_buf_pixels(WPEBufferDMABuf *buffer, int height, GBytes **bytes, guint *stride)
{
    GBytes *mapped = g_object_get_data(G_OBJECT(buffer), "uw-map");
    if (!mapped) {
        guint32 format = wpe_buffer_dma_buf_get_format(buffer);
        guint64 modifier = wpe_buffer_dma_buf_get_modifier(buffer);
        if (wpe_buffer_dma_buf_get_n_planes(buffer) != 1 || (modifier != 0 && modifier != 0x00ffffffffffffffULL)
            || (format != 0x34325241 && format != 0x34325258))
            return FALSE;
        guint32 offset = wpe_buffer_dma_buf_get_offset(buffer, 0);
        gsize len = (gsize)offset + (gsize)wpe_buffer_dma_buf_get_stride(buffer, 0) * (gsize)height;
        void *p = mmap(NULL, len, PROT_READ, MAP_SHARED, wpe_buffer_dma_buf_get_fd(buffer, 0), 0);
        if (p == MAP_FAILED)
            return FALSE;
        GBytes *whole = g_bytes_new_with_free_func(p, len, NULL, NULL);
        g_object_set_data_full(G_OBJECT(buffer), "uw-map", whole, uw_unmap);
        g_object_set_data_full(G_OBJECT(buffer), "uw-pixels", g_bytes_new_from_bytes(whole, offset, len - offset),
                               (GDestroyNotify)g_bytes_unref);
    }
    *bytes = g_object_get_data(G_OBJECT(buffer), "uw-pixels");
    *stride = wpe_buffer_dma_buf_get_stride(buffer, 0);
    return *bytes != NULL;
}

int32_t uw_tab_frame(uint32_t id, UwFrame *frame)
{
    UwTab *tab = tab_of(id);
    GBytes *bytes = NULL;
    guint stride = 0;
    if (!tab || !tab->pending)
        return 0;
    int width = wpe_buffer_get_width(tab->pending);
    int height = wpe_buffer_get_height(tab->pending);
    if (WPE_IS_BUFFER_DMA_BUF(tab->pending)) {
        if (!uw_dma_buf_pixels(WPE_BUFFER_DMA_BUF(tab->pending), height, &bytes, &stride))
            return 0;
    } else if (WPE_IS_BUFFER_SHM(tab->pending)) {
        WPEBufferSHM *shm = WPE_BUFFER_SHM(tab->pending);
        if (wpe_buffer_shm_get_format(shm) != WPE_PIXEL_FORMAT_ARGB8888)
            return 0;
        bytes = wpe_buffer_shm_get_data(shm);
        stride = wpe_buffer_shm_get_stride(shm);
    } else {
        bytes = wpe_buffer_import_to_pixels(tab->pending, NULL);
        stride = width > 0 ? (guint)width * 4 : 0;
    }
    if (!bytes || width <= 0 || height <= 0)
        return 0;
    gsize len = 0;
    const guint8 *pixels = g_bytes_get_data(bytes, &len);
    if (!pixels || stride < (guint)width * 4 || len / stride < (gsize)height)
        return 0;
    frame->pixels = pixels; /* the buffer keeps the bytes; the tab keeps the buffer */
    frame->len = len;
    frame->width = (uint32_t)width;
    frame->height = (uint32_t)height;
    frame->stride = stride;
    return 1;
}

void uw_tab_frame_done(uint32_t id)
{
    UwTab *tab = tab_of(id);
    if (!tab || !tab->pending)
        return;
    if (tab->committed) {
        wpe_view_buffer_released(tab->view, tab->committed);
        g_clear_object(&tab->committed);
    }
    tab->committed = g_steal_pointer(&tab->pending);
    wpe_view_buffer_rendered(tab->view, tab->committed);
}

/* ---- tabs ---- */

static void session_setup(WebKitNetworkSession *session, const char *proxy)
{
    if (proxy) {
        WebKitNetworkProxySettings *settings = webkit_network_proxy_settings_new(proxy, NULL);
        webkit_network_session_set_proxy_settings(session, WEBKIT_NETWORK_PROXY_MODE_CUSTOM, settings);
        webkit_network_proxy_settings_free(settings);
    } else {
        webkit_network_session_set_proxy_settings(session, WEBKIT_NETWORK_PROXY_MODE_NO_PROXY, NULL);
    }
    g_signal_connect(session, "download-started", G_CALLBACK(on_download_started), NULL);
}

static void tab_free(gpointer data)
{
    UwTab *tab = data;
    g_signal_handlers_disconnect_by_data(tab->web_view, tab);
    g_object_set_data(G_OBJECT(tab->view), "uw-tab", NULL);
    g_clear_object(&tab->pending);
    g_clear_object(&tab->committed);
    g_clear_object(&tab->web_view);
    g_clear_object(&tab->content);
    g_free(tab->again);
    g_free(tab);
}

static int32_t tab_new(uint32_t id, WebKitNetworkSession *session, uint32_t home)
{
    UwTab *tab = g_new0(UwTab, 1);
    tab->id = id;
    tab->home = home;
    tab->protection = TRUE;
    tab->scale = 1.0;
    tab->content = webkit_user_content_manager_new();
    media_script_add(tab->content);
    uw_form_connect(tab->content, id);
    tab->web_view = WEBKIT_WEB_VIEW(g_object_new(WEBKIT_TYPE_WEB_VIEW,
        "display", uw.display,
        "web-context", uw.context,
        "network-session", session,
        "settings", uw.settings,
        "user-content-manager", tab->content,
        NULL));
    tab->view = webkit_web_view_get_wpe_view(tab->web_view);
    if (!tab->view) {
        g_clear_object(&tab->web_view);
        g_clear_object(&tab->content);
        g_free(tab);
        return -1;
    }
    g_object_set_data(G_OBJECT(tab->view), "uw-tab", tab);
    g_signal_connect(tab->web_view, "notify::uri", G_CALLBACK(on_uri), tab);
    g_signal_connect(tab->web_view, "notify::title", G_CALLBACK(on_title), tab);
    g_signal_connect(tab->web_view, "notify::estimated-load-progress", G_CALLBACK(on_progress), tab);
    g_signal_connect(tab->web_view, "load-changed", G_CALLBACK(on_load_changed), tab);
    g_signal_connect(tab->web_view, "load-failed-with-tls-errors", G_CALLBACK(on_tls_errors), tab);
    g_signal_connect(tab->web_view, "create", G_CALLBACK(on_create), tab);
    g_signal_connect(tab->web_view, "permission-request", G_CALLBACK(on_permission), tab);
    g_signal_connect(tab->web_view, "web-process-terminated", G_CALLBACK(on_terminated), tab);
    uw_page_connect(tab->web_view, tab->id);
    g_hash_table_insert(uw.tabs, GUINT_TO_POINTER(id), tab);
    tab_apply_filter(tab);
    return 0;
}

int32_t uw_tab_create(uint32_t id, int32_t is_private)
{
    if (!uw.running || tab_of(id))
        return -1;
    if (is_private && !uw.private_session) {
        uw.private_session = webkit_network_session_new_ephemeral();
        session_setup(uw.private_session, uw.proxy);
    }
    return tab_new(id, is_private ? uw.private_session : uw.session, 0);
}

/* The session of the tabs that go through this gate; it ends with the last of them. */
static WebKitNetworkSession *home_session(uint32_t gate)
{
    GHashTableIter iter;
    gpointer other;
    g_hash_table_iter_init(&iter, uw.tabs);
    while (g_hash_table_iter_next(&iter, NULL, &other))
        if (((UwTab *)other)->home == gate)
            return g_object_ref(webkit_web_view_get_network_session(((UwTab *)other)->web_view));
    WebKitNetworkSession *session = webkit_network_session_new_ephemeral();
    char *proxy = g_strdup_printf("http://127.0.0.1:%u", gate);
    session_setup(session, proxy);
    g_free(proxy);
    return session;
}

int32_t uw_tab_create_home(uint32_t id, uint32_t gate)
{
    if (!uw.running || tab_of(id) || !gate || gate > 65535)
        return -1;
    WebKitNetworkSession *session = home_session(gate);
    int32_t made = tab_new(id, session, gate);
    g_object_unref(session);
    return made;
}

void uw_tab_close(uint32_t id)
{
    if (uw.tabs)
        g_hash_table_remove(uw.tabs, GUINT_TO_POINTER(id));
}

void uw_tab_load(uint32_t id, const char *address)
{
    UwTab *tab = tab_of(id);
    if (!tab || !address)
        return;
    g_clear_pointer(&tab->again, g_free);
    tab->refused = FALSE;
    webkit_web_view_load_uri(tab->web_view, address);
}

void uw_tab_back(uint32_t id)
{
    UwTab *tab = tab_of(id);
    if (tab)
        webkit_web_view_go_back(tab->web_view);
}

void uw_tab_forward(uint32_t id)
{
    UwTab *tab = tab_of(id);
    if (tab)
        webkit_web_view_go_forward(tab->web_view);
}

void uw_tab_reload(uint32_t id)
{
    UwTab *tab = tab_of(id);
    if (tab)
        webkit_web_view_reload(tab->web_view);
}

void uw_tab_stop(uint32_t id)
{
    UwTab *tab = tab_of(id);
    if (tab)
        webkit_web_view_stop_loading(tab->web_view);
}

void uw_tab_resize(uint32_t id, uint32_t width, uint32_t height, double scale)
{
    UwTab *tab = tab_of(id);
    WPEToplevel *toplevel = tab ? wpe_view_get_toplevel(tab->view) : NULL;
    if (!toplevel || !width || !height || !(scale > 0.0) || !isfinite(scale))
        return;
    /* WebKit sizes a view in units of the page and renders width × scale pixels */
    tab->scale = scale;
    wpe_toplevel_scale_changed(toplevel, scale);
    wpe_toplevel_resize(toplevel, MAX(1, (int)lround(width / scale)), MAX(1, (int)lround(height / scale)));
}

void uw_tab_visible(uint32_t id, int32_t visible)
{
    UwTab *tab = tab_of(id);
    if (!tab)
        return;
    wpe_view_set_visible(tab->view, visible != 0);
    if (visible)
        wpe_view_focus_in(tab->view);
    else
        wpe_view_focus_out(tab->view);
}

void uw_tab_protection(uint32_t id, int32_t on)
{
    UwTab *tab = tab_of(id);
    if (!tab)
        return;
    tab->protection = on != 0;
    tab_apply_filter(tab);
}

void uw_tab_zoom(uint32_t id, uint32_t percent)
{
    UwTab *tab = tab_of(id);
    if (!tab)
        return;
    if (percent < 30)
        percent = 30;
    if (percent > 300)
        percent = 300;
    webkit_web_view_set_zoom_level(tab->web_view, (double)percent / 100.0);
}

/* ---- input ---- */

static guint32 event_time(void)
{
    return (guint32)(g_get_monotonic_time() / 1000);
}

static guint button_bit(uint32_t button)
{
    switch (button) {
    case 1:
        return WPE_MODIFIER_POINTER_BUTTON1;
    case 2:
        return WPE_MODIFIER_POINTER_BUTTON2;
    case 3:
        return WPE_MODIFIER_POINTER_BUTTON3;
    default:
        return 0;
    }
}

void uw_tab_pointer(uint32_t id, int32_t kind, uint32_t button, double x, double y, double dx, double dy,
                    uint32_t modifiers)
{
    UwTab *tab = tab_of(id);
    WPEEvent *event = NULL;
    if (!tab || !isfinite(x) || !isfinite(y) || !isfinite(dx) || !isfinite(dy))
        return;
    guint32 time = event_time();
    tab->pointer_x = x;
    tab->pointer_y = y;
    /* positions arrive in device pixels, WebKit counts in units of the page */
    x /= tab->scale;
    y /= tab->scale;
    switch (kind) {
    case 0:
        event = wpe_event_pointer_move_new(WPE_EVENT_POINTER_MOVE, tab->view, WPE_INPUT_SOURCE_MOUSE, time,
                                           modifiers | tab->buttons, x, y, 0, 0);
        break;
    case 1: {
        guint count = wpe_view_compute_press_count(tab->view, x, y, button, time);
        event = wpe_event_pointer_button_new(WPE_EVENT_POINTER_DOWN, tab->view, WPE_INPUT_SOURCE_MOUSE, time,
                                             modifiers | tab->buttons, button, x, y, count);
        tab->buttons |= button_bit(button);
        break;
    }
    case 2:
        event = wpe_event_pointer_button_new(WPE_EVENT_POINTER_UP, tab->view, WPE_INPUT_SOURCE_MOUSE, time,
                                             modifiers | tab->buttons, button, x, y, 0);
        tab->buttons &= ~button_bit(button);
        break;
    case 3:
        /* the browser counts "towards the end" as positive, WebKit "towards the start" */
        event = wpe_event_scroll_new(tab->view, WPE_INPUT_SOURCE_MOUSE, time, modifiers | tab->buttons,
                                     -dx / tab->scale, -dy / tab->scale, TRUE, FALSE, x, y);
        break;
    default:
        return;
    }
    wpe_view_event(tab->view, event);
    wpe_event_unref(event);
}

void uw_tab_key(uint32_t id, int32_t pressed, uint32_t keycode, uint32_t keyval, uint32_t modifiers)
{
    UwTab *tab = tab_of(id);
    if (!tab)
        return;
    WPEEvent *event = wpe_event_keyboard_new(pressed ? WPE_EVENT_KEYBOARD_KEY_DOWN : WPE_EVENT_KEYBOARD_KEY_UP,
                                             tab->view, WPE_INPUT_SOURCE_KEYBOARD, event_time(), modifiers,
                                             keycode, keyval);
    wpe_view_event(tab->view, event);
    wpe_event_unref(event);
}

/* ---- start and end ---- */

static void settings_setup(const UwConfig *config)
{
    uw.settings = webkit_settings_new();
    /* no graphics processor here: WebGL through a software rasteriser only stalls the page */
    webkit_settings_set_enable_webgl(uw.settings, FALSE);
    webkit_settings_set_enable_2d_canvas_acceleration(uw.settings, FALSE);
    webkit_settings_set_enable_developer_extras(uw.settings, FALSE);
    webkit_settings_set_enable_spatial_navigation(uw.settings, config->spatial != 0);
    /* diagnosis only (`shot`): the pages' console on standard output; the browser clears it */
    if (g_getenv("ULTAR_WEB_CONSOLE"))
        webkit_settings_set_enable_write_console_messages_to_stdout(uw.settings, TRUE);
}

int32_t uw_init(const UwConfig *config, char **error)
{
    GError *failure = NULL;
    if (uw.running) {
        *error = g_strdup("started twice");
        return -1;
    }
    if (!config->direct && !(config->proxy && *config->proxy)) {
        *error = g_strdup("no way out named: neither a proxy nor the direct route");
        return -1;
    }
    uw.display = uw_display_new();
    if (!wpe_display_connect(uw.display, &failure)) {
        *error = g_strdup(failure ? failure->message : "display");
        g_clear_error(&failure);
        g_clear_object(&uw.display);
        return -1;
    }
    uw.proxy = config->direct ? NULL : g_strdup(config->proxy);
    uw.tabs = g_hash_table_new_full(g_direct_hash, g_direct_equal, NULL, tab_free);
    uw.requests = g_hash_table_new_full(g_direct_hash, g_direct_equal, NULL, g_object_unref);
    uw.downloads = g_hash_table_new_full(g_direct_hash, g_direct_equal, NULL, g_object_unref);
    g_queue_init(&uw.events);
    if (config->memory_limit_mb) {
        WebKitMemoryPressureSettings *memory = webkit_memory_pressure_settings_new();
        webkit_memory_pressure_settings_set_memory_limit(memory, config->memory_limit_mb);
        uw.context = WEBKIT_WEB_CONTEXT(g_object_new(WEBKIT_TYPE_WEB_CONTEXT, "memory-pressure-settings", memory, NULL));
        webkit_memory_pressure_settings_free(memory);
    } else {
        uw.context = webkit_web_context_new();
    }
    if (config->profile) {
        char *data = g_build_filename(config->profile, "data", NULL);
        char *cache = g_build_filename(config->profile, "cache", NULL);
        uw.session = webkit_network_session_new(data, cache);
        g_free(data);
        g_free(cache);
    } else {
        uw.session = webkit_network_session_new_ephemeral();
    }
    session_setup(uw.session, uw.proxy);
    settings_setup(config);
    uw.running = TRUE;
    if (config->filter && *config->filter)
        filter_load(config);
    filter_wait();
    if (config->socket_fd >= 0)
        uw.socket_source = g_unix_fd_add(config->socket_fd, G_IO_IN | G_IO_HUP | G_IO_ERR, on_socket, NULL);
    return 0;
}

void uw_shutdown(void)
{
    UwEvent *event;
    if (!uw.running)
        return;
    uw.running = FALSE;
    g_clear_handle_id(&uw.socket_source, g_source_remove);
    uw_page_shutdown();
    g_clear_pointer(&uw.tabs, g_hash_table_destroy);
    g_clear_pointer(&uw.requests, g_hash_table_destroy);
    g_clear_pointer(&uw.downloads, g_hash_table_destroy);
    g_clear_pointer(&uw.filter, webkit_user_content_filter_unref);
    uw.filter_state = 0;
    g_clear_object(&uw.settings);
    g_clear_object(&uw.private_session);
    g_clear_object(&uw.session);
    g_clear_object(&uw.context);
    g_clear_object(&uw.display);
    g_clear_pointer(&uw.proxy, g_free);
    while ((event = g_queue_pop_head(&uw.events))) {
        uw_event_clear(event);
        g_free(event);
    }
    uw.socket_queued = FALSE;
}
