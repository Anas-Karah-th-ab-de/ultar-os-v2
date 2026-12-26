// A Linux program that asks for a file as today's programs do (OFFEN-PLAN 9.6d): a GTK 4 window whose button opens the
// toolkit's own dialog, GtkFileDialog. In its cell that must be the system's file window; GTK's own would show an empty
// folder. What it read stands on the button, and it writes a line into the file. The toolkit comes out of the Linux area and
// is loaded when the program runs: building it (gcc -o dateidialog dateidialog.c) needs no headers and no library.
// It says: "DATEIDIALOG: asked", "… read <first line>", "… cancelled", "… GTK's own dialog" (the portal was not used).
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

typedef void *P;
static P gtk, gio;
static P window, button, dialog;

static P in(P lib, const char *name) {
    P f = dlsym(lib, name);
    if (!f) { printf("DATEIDIALOG: no %s\n", name); fflush(stdout); }
    return f;
}

static void say(const char *what, const char *more) {
    char text[256];
    snprintf(text, sizeof text, "%s %s", what, more);
    ((void (*)(P, const char *))in(gtk, "gtk_button_set_label"))(button, text);
    printf("DATEIDIALOG: %s\n", text);
    fflush(stdout);
}

static void answered(P from, P result, P data) {
    (void)from; (void)data;
    P file = ((P (*)(P, P, P *))in(gtk, "gtk_file_dialog_open_finish"))(dialog, result, NULL);
    char *text = NULL;
    size_t len = 0;
    if (!file) { say("cancelled", ""); return; }
    if (!((int (*)(P, P, char **, size_t *, P, P))in(gio, "g_file_load_contents"))(file, NULL, &text, &len, NULL, NULL)) {
        say("not readable", "");
        return;
    }
    char line[128], more[512];
    snprintf(line, sizeof line, "%.*s", (int)strcspn(text, "\n"), text);
    int n = snprintf(more, sizeof more, "%s\nwritten by the program\n", line);
    int ok = ((int (*)(P, const char *, size_t, const char *, int, int, P, P, P))in(gio, "g_file_replace_contents"))(
        file, more, (size_t)n, NULL, 0, 0, NULL, NULL, NULL);
    say(ok ? "read" : "read, not written:", line);
}

// (GtkFileDialog keeps a dialog of its own ready also when it asks the portal, but shows it only without one)
static int look(P data) {
    (void)data;
    P open = ((P (*)(void))in(gtk, "gtk_window_get_toplevels"))();
    unsigned n = ((unsigned (*)(P))in(gio, "g_list_model_get_n_items"))(open), shown = 0;
    for (unsigned i = 0; i < n; i++)
        shown += ((int (*)(P))in(gtk, "gtk_widget_get_mapped"))(((P (*)(P, unsigned))in(gio, "g_list_model_get_item"))(open, i)) != 0;
    if (shown > 1) {
        printf("DATEIDIALOG: GTK's own dialog\n");
        fflush(stdout);
    }
    return 0;
}

static void pressed(P from, P data) {
    (void)from; (void)data;
    printf("DATEIDIALOG: asked\n");
    fflush(stdout);
    ((void (*)(P, P, P, void (*)(P, P, P), P))in(gtk, "gtk_file_dialog_open"))(dialog, window, NULL, answered, NULL);
    ((unsigned (*)(unsigned, int (*)(P), P))in(gio, "g_timeout_add"))(1500, look, NULL);
}

int main(void) {
    gtk = dlopen("libgtk-4.so.1", RTLD_NOW | RTLD_GLOBAL);
    gio = dlopen("libgio-2.0.so.0", RTLD_NOW | RTLD_GLOBAL);
    if (!gtk || !gio) { printf("DATEIDIALOG: %s\n", dlerror()); return 1; }
    ((void (*)(void))in(gtk, "gtk_init"))();
    window = ((P (*)(void))in(gtk, "gtk_window_new"))();
    button = ((P (*)(const char *))in(gtk, "gtk_button_new_with_label"))("Press to open a file");
    dialog = ((P (*)(void))in(gtk, "gtk_file_dialog_new"))();
    ((void (*)(P, const char *))in(gtk, "gtk_window_set_title"))(window, "File dialog");
    ((void (*)(P, int, int))in(gtk, "gtk_window_set_default_size"))(window, 640, 360);
    ((void (*)(P, P))in(gtk, "gtk_window_set_child"))(window, button);
    ((unsigned long (*)(P, const char *, void (*)(P, P), P, P, int))in(gio, "g_signal_connect_data"))(button, "clicked", pressed, NULL, NULL, 0);
    ((void (*)(P))in(gtk, "gtk_window_present"))(window);
    P open = ((P (*)(void))in(gtk, "gtk_window_get_toplevels"))();
    while (((unsigned (*)(P))in(gio, "g_list_model_get_n_items"))(open) > 0)
        ((int (*)(P, int))in(gio, "g_main_context_iteration"))(NULL, 1);
    return 0;
}
