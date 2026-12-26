# A GTK program for tests/files.rs: opens a file with the toolkit's native chooser, prints its path
# and text, saves into it. Usage: files_gtk.py <3|4> [there: only says whether the library is here]
import os, sys, threading
from ctypes import CDLL, CFUNCTYPE, byref, c_char_p, c_int, c_size_t, c_uint, c_void_p

new = sys.argv[1] == "4"
gtk = CDLL("libgtk-4.so.1" if new else "libgtk-3.so.0")
glib = CDLL("libglib-2.0.so.0")
gobject = CDLL("libgobject-2.0.so.0")
gio = CDLL("libgio-2.0.so.0")


def call(lib, name, *args, gives=c_void_p):
    """Texts and whole numbers go as they are, everything else is a pointer."""
    function = getattr(lib, name)
    kinds = {bytes: c_char_p, int: c_int, c_size_t: c_size_t}
    function.restype = gives
    function.argtypes = [kinds.get(type(a), c_void_p) for a in args]
    return function(*args)


def ended():
    # a program that hangs in the toolkit never comes back to its own timer
    print("no answer", flush=True)
    os._exit(1)


if sys.argv[2:] == ["there"]:
    print("there")
    sys.exit()
late = threading.Timer(15, ended)
late.daemon = True
late.start()
call(gtk, "gtk_init", *(() if new else (None, None)))
loop = c_void_p(call(glib, "g_main_loop_new", None, 0))
window = c_void_p(call(gtk, "gtk_window_new", *(() if new else (0,))))
call(gtk, "gtk_window_present", window)


def end(file):
    if file:
        file, text, long = c_void_p(file), c_char_p(), c_size_t()
        call(gio, "g_file_load_contents", file, None, byref(text), byref(long), None, None)
        path = call(gio, "g_file_get_path", file, gives=c_char_p)
        print("opened", path.decode(), text.value.decode(), flush=True)
        said = b"saved by GTK"
        size = c_size_t(len(said))
        call(gio, "g_file_replace_contents", file, said, size, None, 0, 0, None, None, None)
        print("saved", flush=True)
    else:
        print("cancelled", flush=True)
    call(glib, "g_main_loop_quit", loop)


if new:  # the dialog of today, which the runtime of the Android apps opens as well
    chooser = c_void_p(call(gtk, "gtk_file_dialog_new"))
    done = CFUNCTYPE(None, c_void_p, c_void_p, c_void_p)(
        lambda _o, it, _d: end(call(gtk, "gtk_file_dialog_open_finish", chooser, c_void_p(it), None)))
    show = lambda _d: call(gtk, "gtk_file_dialog_open", chooser, window, None, done, None, gives=None) or 0
else:
    chooser = c_void_p(call(gtk, "gtk_file_chooser_native_new", b"Open", window, 0, None, None))
    done = CFUNCTYPE(None, c_void_p, c_int, c_void_p)(
        lambda _o, it, _d: end(call(gtk, "gtk_file_chooser_get_file", chooser) if it == -3 else None))
    call(gobject, "g_signal_connect_data", chooser, b"response", done, None, None, 0)
    show = lambda _d: call(gtk, "gtk_native_dialog_show", chooser, gives=None) or 0
soon = CFUNCTYPE(c_int, c_void_p)(show)
call(glib, "g_timeout_add", 300, soon, None, gives=c_uint)
call(glib, "g_main_loop_run", loop, gives=None)
