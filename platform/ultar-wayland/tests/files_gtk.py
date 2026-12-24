# A GTK program for tests/files.rs: opens a file with the toolkit's native chooser, prints its path
# and text, saves into it. Usage: files_gtk.py <3.0|4.0>
import sys, gi
gi.require_version("Gtk", sys.argv[1])
from gi.repository import Gtk, GLib

loop = GLib.MainLoop()
if sys.argv[1] == "4.0":
    Gtk.init()
window = Gtk.Window()
window.present()
chooser = Gtk.FileChooserNative.new("Open", window, Gtk.FileChooserAction.OPEN, None, None)

def done(chooser, response):
    if response == Gtk.ResponseType.ACCEPT:
        file = chooser.get_file()
        print("opened", file.get_path(), file.load_contents(None)[1].decode(), flush=True)
        file.replace_contents(b"saved by GTK", None, False, 0, None)
        print("saved", flush=True)
    else:
        print("response", response, flush=True)
    loop.quit()

chooser.connect("response", done)
GLib.timeout_add(300, lambda: chooser.show() and False)
GLib.timeout_add_seconds(15, lambda: (print("no answer", flush=True), loop.quit()) and False)
loop.run()
