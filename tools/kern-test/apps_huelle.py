"""Part “huelle” of apps-funktion.py: what the desktop shell itself adds to the apps, with the shipped shell in place of its
stand-in (`appstest --huelle`), used over keyboard and pointer:

* the clipboard's history (OFFEN-PLAN 11.14): two texts copied one after the other, the older one pasted with Super+V;
  switched off, nothing is listed any more and nothing is taken in;
* the window menu (11.14): Alt+Space, “Move”, the arrow keys and Enter put the window somewhere else;
* the free half beside a docked window (11.12): Super+arrow, and the window chosen there fills it;
* an app falls (killed with SIGSEGV): a notice says so and opens it again; one that was asked to end says nothing;
* a second display (11.12): plugged in while the session runs, it has the desktop's ground; the picture the person chooses
  in Pictures (“As background”) stands on it too, and with `bar.displays` on “all” a bar of its own.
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


def title_bar(m, name, y):
    """The rows of the screen around the title of a window (nothing else there changes by itself)."""
    s = m.shot(name)
    return s.px[(y - 12) * s.w * 3:(y + 12) * s.w * 3]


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
    bar = title_bar(m, "huelle-verschoben", after[1])
    m.key("left")  # the keys belong to the document again
    m.pump(0.5)
    if title_bar(m, "huelle-danach", after[1]) != bar:
        raise af.Fehler("the window still moves after Enter")
    return f"moved by {moved} with the arrow keys, then the keys are the document's again"


def docked(af, m):
    """Files in front of the editor, docked to the left half: the other half is offered, and the editor fills it."""
    title, middle = FILE.partition(".")[0], m.size[0] // 2
    m.start("files")
    m.key("meta_l+left")
    m.says("huelle-haelfte", ["A window for the other half", title])
    m.click_text("huelle-haelfte", title)
    m.wait("the chosen window does not fill the other half",
           lambda: (at := m.find("huelle-haelften", title)) and at[0] > middle
           and (left := m.find("huelle-haelften", "Documents")) and left[0] < middle, 15)
    m.stop("files")
    return "docked to one half, the other window chosen for the other one"


def fallen(af, m):
    """An app falls: the person hears of it and opens it again from the notice. One that they end says nothing."""
    first = m.start("calendar")
    af.kill(m, "calendar", "SEGV")
    m.says("huelle-absturz", ["closed unexpectedly", "Open again"], 30)
    # the banner goes after four seconds, less than it takes to read a picture here: the notice stays in the list
    m.key("meta_l+n")
    x, y = m.wait("the list does not name it", lambda: m.find("huelle-liste", "closed unexpectedly"), 30)
    m.click_text("huelle-liste", "Open again", (x - 200, y + 20, x + 200, y + 100))

    def again():
        now = m.state("calendar")
        return now["state"] == "running" and now["pid"] != str(first)
    m.wait("not opened again", again, 60)
    m.wait("the notice still stands there", lambda: "unexpectedly" not in m.read("huelle-wieder"), 30)
    m.key("alt+f4")
    m.wait("the calendar did not close", lambda: m.state("calendar")["state"] == "stopped", 30)
    m.start("disks")
    m.stop("disks")
    m.pump(4)
    if "unexpectedly" in (text := m.read("huelle-still")):
        raise af.Fehler(f"an end that was wanted is told: {text[:200]}")
    return "killed: told, and opened again from the notice; closed and ended as asked: nothing is said"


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


PICTURE, PAPER = "bild2.png", (0xff, 0xe0, 0xa0)  # what apps-funktion-daten.py draws, and the colour of its paper


def as_background(af, m):
    """The person's own picture: Pictures, "More", "As background"."""
    m.must("sh sh /apptest/daten/anlegen.sh " + af.AREAS)
    # (the title of the editor has the word “Text” too: its window is gone before the button is looked for)
    m.wait("the editor's window is still there", lambda: "Text editor" not in m.read("huelle-leer"), 60)
    m.start("images", f"files://media-pictures/{PICTURE}")
    m.says("huelle-bild", ["ZWEITES"], 60)
    x, y = m.wait("no button “Text”", lambda: m.find("huelle-bild", "Text"), 30)
    m.click(x + 53, y)  # "More" stands behind it, a sign without a word
    m.says("huelle-mehr", ["As background"], 60)
    m.click_text("huelle-mehr", "As background")
    m.says("huelle-hintergrund", ["now the background"], 60)
    m.stop("images")


def displays(af, m, viewer):
    m.stop("editor")
    viewer()
    m.wait("the second display did not come", lambda: second(m, "huelle-zwei")[:2] == SECOND, 60)
    ground, bar = af.vmin._dark("ground")[0], af.vmin.BAR
    m.wait("the second display does not have the desktop's ground",
           lambda: share(second(m, "huelle-zwei"), ground, 0, SECOND[1]) > 0.99, 30)
    as_background(af, m)
    paper = m.wait("the person's picture is not on the second display",
                   lambda: (n := share(second(m, "huelle-zwei"), PAPER, 0, SECOND[1])) > 0.5 and n, 20)
    edges = {"bottom": (-40, -8), "top": (8, 40)}
    one = {e: share(second(m, "huelle-zwei"), bar, *rows) for e, rows in edges.items()}
    m.must("setze bar.displays all")
    m.wait("no bar on the second display",
           lambda: any(share(second(m, "huelle-leiste"), bar, *rows) > one[e] + 0.4 for e, rows in edges.items()), 20)
    m.must("setze bar.displays primary")
    m.wait("the bar stays on the second display",
           lambda: all(share(second(m, "huelle-ohne"), bar, *rows) < one[e] + 0.1 for e, rows in edges.items()), 20)
    return f"the person's picture ({paper:.0%} paper) on {SECOND[0]}x{SECOND[1]}, a bar with “all”, none without"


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
        verdict(m, "huelle", "andocken", lambda: docked(af, m))
        verdict(m, "huelle", "absturz", lambda: fallen(af, m))
        verdict(m, "huelle", "bildschirme", lambda: displays(af, m, viewer))

    try:
        # (the later -vga wins over the one of the class)
        machine("huelle", "/data/huelle", "/apptest", shell, " --dienste --huelle",
                ["-vga", "none", "-device", "virtio-gpu-pci,id=gpu0,max_outputs=2", "-vnc", f"unix:{sock},display=gpu0,head=1"])
    finally:
        for p in watching:
            p.kill()
            p.wait()
