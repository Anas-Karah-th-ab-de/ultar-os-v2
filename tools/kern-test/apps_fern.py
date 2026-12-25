"""Part “fern” of apps-funktion.py (OFFEN-PLAN 11.18): the app “Remote view” used by a person at one machine to see and
operate the screen of another. Two machines with the image's services hang on one cable; the device mesh of each finds the
other by itself. They are paired and the shown one lets the other control it (as the page of the paired devices in Settings
does, `verbund` in appstest); everything after that goes over screen, keyboard and pointer:

* the person at the shown machine declines: the app says so, nothing was shown;
* they allow it: its screen stands in the app, in the colours and words it has there, and the frame around it says that
  somebody watches;
* what is typed into the picture arrives in the document there and is saved there with Ctrl+S;
* when the app ends, the frame goes and a key pressed here changes nothing there any more.
"""
import shutil
import socket
import threading

SHOWN, VIEWER = "tisch", "tasche"
FILE = "fern.txt"


class Cable:
    """The frames of each machine's card go to the other one (QEMU's `-netdev dgram`)."""

    def __init__(self):
        self.ends = [socket.socket(socket.AF_INET, socket.SOCK_DGRAM) for _ in range(2)]
        self.cards = []
        for end in self.ends:
            end.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
            end.bind(("127.0.0.1", 0))
            free = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            free.bind(("127.0.0.1", 0))
            self.cards.append(free.getsockname())
            free.close()
        for n in (0, 1):
            threading.Thread(target=self.carry, args=(n, 1 - n), daemon=True).start()

    def carry(self, one, other):
        while True:
            try:
                self.ends[other].sendto(self.ends[one].recv(65536), self.cards[other])
            except OSError:
                pass  # that machine is not there (yet)

    def netdev(self, n):
        here, there = self.cards[n][1], self.ends[n].getsockname()[1]
        return (f"dgram,id=n,local.type=inet,local.host=127.0.0.1,local.port={here},"
                f"remote.type=inet,remote.host=127.0.0.1,remote.port={there}")


def machines(af, img, disk, prefix, cable):
    """Both machines, each with a disk of its own. The one that is not asked something is read along (its console must not
    fill the pipe)."""

    class One(af.Machine):
        other = None

        def pump(self, timeout):
            if self.other and self.other.p.poll() is None:
                af.Machine.pump(self.other, 0)
            return super().pump(timeout)

    made = []
    for n, name in enumerate((SHOWN, VIEWER)):
        own = f"{disk}.{name}"
        shutil.copy(disk, own)
        m = One(img, own, f"{prefix}-fern-{name}", cable.netdev(n), card=f"virtio-net-pci,netdev=n,mac=52:54:00:00:00:{n:02x}")
        m.address = f"192.0.2.{50 + n}/24 192.0.2.1"
        made.append(m)
    made[0].other, made[1].other = made[1], made[0]
    return made


def pair(af, shown, viewer):
    for m in (shown, viewer):
        m.wait("the mesh does not answer", lambda m=m: m.ask("verbund an")[0], 60)
    viewer.wait("the mesh found no other device", lambda: "gekoppelt=" in viewer.ask("verbund stand")[1], 90)
    code = shown.must("verbund zeigt")[0].removeprefix("code=")
    # (the shown machine is called as its person called it, `sharing.device_name`)
    viewer.peer = viewer.must(f"verbund nimmt {code}", 60)[0].partition("mit=")[2]
    shown.wait("not paired", lambda: "gekoppelt=true" in shown.ask("verbund stand")[1], 60)
    shown.must("verbund darf")
    viewer.wait("the paired device is not reachable",
                lambda: "gekoppelt=true erreichbar=true" in viewer.ask("verbund stand")[1], 90)
    return "found by themselves, paired with the code, control allowed"


def framed(af, m, name):
    """Whether the edge of the screen is the frame that says that somebody watches (4 points in the colour `info`)."""
    s, info = m.shot(name), af.vmin._dark("info")[0]
    row = [s.px[((s.h - 2) * s.w + x) * 3:][:3] for x in range(200, s.w - 200, 8)]
    return sum(all(abs(p[k] - info[k]) <= 24 for k in range(3)) for p in row) > len(row) * 0.9


def connect(af, viewer):
    viewer.says("fern-auswahl", ["Screen of another device", viewer.peer], 60)
    viewer.click_filled("fern-verbinden", af.ACCENT)  # “Connect” (tesseract does not read its dark word)
    viewer.says("fern-wartet", ["Waiting for"], 20)


def declined(af, shown, viewer):
    viewer.start("remote")
    connect(af, viewer)
    shown.says("fern-frage", ["wants to see", "control"], 30)
    if framed(af, shown, "fern-frage"):
        raise af.Fehler("shown before the person allowed it")
    af.press(shown, "fern-ablehnen", 1)  # “Deny”, beside the main button of the system's question
    viewer.says("fern-abgelehnt", ["did not accept"], 30)
    return "asked at the shown machine, declined there, said here"


def allowed(af, shown, viewer):
    viewer.click_filled("fern-nochmal", af.ACCENT)  # “Try again”
    shown.says("fern-frage-zwei", ["wants to see", "Whole screen"], 40)
    af.press(shown, "fern-erlauben", 0)  # “Allow” (the chosen “Whole screen” has a golden edge, wider than it)
    viewer.says("fern-laeuft", ["Viewing"], 40)
    viewer.key("f11")  # the picture as large as it goes: tesseract reads it then
    viewer.says("fern-bild", ["GERAET ZWEI"], 40)
    shown.wait("no frame says that somebody watches", lambda: framed(af, shown, "fern-rahmen"), 10)
    return "its screen is seen here, its frame says that somebody watches"


def operated(af, shown, viewer):
    path = f"{af.AREAS}/documents/{FILE}"
    viewer.click_text("fern-hinein", "GERAET ZWEI")  # into the document over there
    viewer.pump(1)
    viewer.key("ctrl+end")
    viewer.type(" von der tasche")
    viewer.key("ctrl+s")
    want = "GERAET ZWEI von der tasche"
    shown.wait(f"not typed and saved over there: {af.cat(shown, path)!r}", lambda: af.cat(shown, path) == want, 30)
    viewer.says("fern-getippt", ["von der tasche"], 20)
    return "typed and saved in the document over there, seen here"


def ended(af, shown, viewer):
    viewer.stop("remote")
    shown.wait("the frame stays after the end", lambda: not framed(af, shown, "fern-ende"), 30)
    viewer.type("x")
    shown.pump(2)
    path = f"{af.AREAS}/documents/{FILE}"
    if "tasche" not in (af.cat(shown, path) or ""):
        raise af.Fehler("the document over there is gone")
    text = shown.read("fern-danach")
    if "taschex" in text.replace(" ", ""):
        raise af.Fehler("a key pressed here still arrives there")
    return "the frame is gone, a key pressed here arrives nowhere"


def run(af, img, disk, prefix, verdict):
    shown, viewer = machines(af, img, disk, prefix, Cable())
    try:
        for m in (shown, viewer):
            m.boot("/bin/appstest --bin /bin --work /data/fern --apps /apptest --group-root /sys/fs/cgroup --konsole"
                   " --shell /bin/busybox --dienste --verbund")
            m.must("setze region.language en")
            af.latin(m)
            m.must("sh sh /apptest/daten/anlegen.sh " + af.AREAS)
        doc = f"{af.AREAS}/documents"
        shown.must(f"sh cd {doc} && printf 'GERAET ZWEI' > {FILE} && chown 805:836 {FILE} && chmod 660 {FILE}")
        shown.start("editor", f"files://documents/{FILE}")
        for name, step in (("koppeln", pair), ("abgelehnt", declined), ("gesehen", allowed), ("bedient", operated),
                           ("beendet", ended)):
            if not verdict(viewer, "fern", name, lambda step=step: step(af, shown, viewer)):
                break  # each step stands on the one before
    except af.Fehler as e:
        # (what failed before the first step has no verdict of its own)
        def broken(e=e):
            raise e
        verdict(viewer, "fern", "maschinen", broken)
    finally:
        for m in (shown, viewer):
            m.close()
