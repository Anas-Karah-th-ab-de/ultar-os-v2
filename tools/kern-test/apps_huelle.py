"""Part “huelle” of apps-funktion.py: what the desktop shell itself adds to the apps, with the shipped shell in place of its
stand-in (`appstest --huelle`), used over keyboard and pointer:

* the clipboard's history (OFFEN-PLAN 11.14): two texts copied one after the other, the older one pasted with Super+V;
  switched off, nothing is listed any more and nothing is taken in;
* the window menu (11.14): Alt+Space, “Move”, the arrow keys and Enter put the window somewhere else;
* a second display (11.12): it shows the desktop's picture, and with `bar.displays` on “all” a bar of its own.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
FILE = "verlauf.txt"
ARROW = 48  # points an arrow key moves a window (platform/ultar-compositor/src/state/window_menu.rs, STEP)
SECOND = (1024, 768)


def history(af, m):
    path = f"{af.AREAS}/documents/{FILE}"
    m.must(f"sh : > {path} && chown 805:836 {path} && chmod 660 {path}")
    m.start("editor", f"files://documents/{FILE}")
    m.pump(2)
    for word in ("eins", "zwei"):
        m.key("ctrl+a")
        m.type(word)
        m.key("ctrl+a")
        m.key("ctrl+c")
        m.pump(0.5)
    m.key("end")
    m.key("ret")
    m.key("meta_l+v")
    m.says("huelle-verlauf", ["Clipboard", "eins", "zwei"])
    m.click_text("huelle-verlauf", "eins")
    m.pump(1)
    m.key("ctrl+s")
    m.wait(f"not pasted: {af.cat(m, path)!r}", lambda: af.cat(m, path) == "zwei\neins", 15)
    m.must("setze privacy.clipboard_history false")
    m.pump(1)
    m.key("ctrl+a")
    m.key("ctrl+c")
    m.key("meta_l+v")
    m.says("huelle-verlauf-aus", ["history is off"])
    m.key("esc")
    m.must("setze privacy.clipboard_history true")
    m.pump(1)
    m.key("meta_l+v")
    m.says("huelle-verlauf-leer", ["Nothing copied yet"])
    m.key("esc")
    return "the older of two copies pasted; switched off nothing is kept and nothing taken in"


def window_menu(af, m):
    title = FILE.partition(".")[0]
    before = m.wait("the window's title is not on the screen", lambda: m.find("huelle-titel", title))
    m.key("alt+spc")
    m.says("huelle-menue", ["Move", "Resize", "Always on top", "Close"])
    m.click_text("huelle-menue", "Move")
    for key in ("left", "left", "down"):
        m.key(key)
    m.key("ret")
    m.pump(0.5)
    after = m.wait("the window's title is gone", lambda: m.find("huelle-verschoben", title))
    moved = (after[0] - before[0], after[1] - before[1])
    if abs(moved[0] + 2 * ARROW) > 6 or abs(moved[1] - ARROW) > 6:
        raise af.Fehler(f"moved by {moved}, not by {(-2 * ARROW, ARROW)}")
    m.key("left")  # the keys belong to the document again
    m.pump(0.5)
    if m.find("huelle-danach", title) != after:
        raise af.Fehler("the window still moves after Enter")
    return f"moved by {moved} with the arrow keys, then the keys are the document's again"


def second(m, name):
    """The picture of the second display."""
    path = f"{m.prefix}-{name}.ppm"
    if os.path.exists(path):
        os.remove(path)
    m.command("screendump", filename=path, device="gpu0", head=1)
    m.wait("no picture of the second display", lambda: os.path.exists(path) and os.path.getsize(path) > 16, 5)
    with open(path, "rb") as f:
        _, size, _, px = f.read().split(b"\n", 3)
    w, h = map(int, size.split())
    return w, h, px


def share(picture, colour, y0, y1):
    """How much of the rows y0…y1 (from below, when negative) has this colour."""
    w, h, px = picture
    rows = range(h + y0, h + y1) if y0 < 0 else range(y0, y1)
    points = [px[(y * w + x) * 3:][:3] for y in rows for x in range(0, w, 8)]
    return sum(all(abs(p[k] - colour[k]) <= 6 for k in range(3)) for p in points) / max(1, len(points))


def displays(af, m, viewer):
    viewer()
    m.wait("the second display did not come", lambda: second(m, "huelle-zwei")[:2] == SECOND, 60)

    def colours():
        w, h, px = second(m, "huelle-zwei")
        return len({px[(y * w + x) * 3:][:3] for y in range(0, h, 16) for x in range(0, w, 16)})

    seen = m.wait("the second display shows no picture", lambda: colours() if colours() > 4 else 0, 30)
    edges = {"bottom": (-40, -8), "top": (8, 40)}
    bar = af.vmin.BAR
    one = {e: share(second(m, "huelle-zwei"), bar, *rows) for e, rows in edges.items()}
    m.must("setze bar.displays all")
    m.wait("no bar on the second display",
           lambda: any(share(second(m, "huelle-leiste"), bar, *rows) > one[e] + 0.4 for e, rows in edges.items()), 20)
    m.must("setze bar.displays primary")
    m.wait("the bar stays on the second display",
           lambda: all(share(second(m, "huelle-ohne"), bar, *rows) < one[e] + 0.1 for e, rows in edges.items()), 20)
    return f"the picture ({seen} colours) on {SECOND[0]}x{SECOND[1]}, a bar with “all”, none without"


def run(af, machine, prefix, verdict):
    sock = f"{prefix}-huelle.vnc"
    watching = []

    def viewer():
        # a viewer opens the second display; it goes with the viewer
        watching.append(subprocess.Popen([sys.executable, os.path.join(HERE, "vnc-resize.py"), sock, f"{prefix}-huelle.log",
                                          "APPTEST: KONSOLE", str(SECOND[0]), str(SECOND[1]), "900"]))

    def shell(m):
        m.must("setze region.language en")
        af.latin(m)
        verdict(m, "huelle", "verlauf", lambda: history(af, m))
        verdict(m, "huelle", "fenstermenue", lambda: window_menu(af, m))
        verdict(m, "huelle", "bildschirme", lambda: displays(af, m, viewer))

    try:
        # (the later -vga wins over the one of the class)
        machine("huelle", "/data/huelle", "/apptest", shell, " --dienste --huelle",
                ["-vga", "none", "-device", "virtio-gpu-pci,id=gpu0,max_outputs=2", "-vnc", f"unix:{sock},display=gpu0,head=1"])
    finally:
        for p in watching:
            p.kill()
            p.wait()
