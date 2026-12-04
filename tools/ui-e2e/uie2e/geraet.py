"""The test device over the developer access (ultar-sshd, port 2222).

Every command is one SSH call with the command line as it is typed in the developer access
(`tippen 0.5 0.5`, `zustand appearance.theme`). Nothing here changes the device on its own:
only the steps of a scenario do.
"""

import shlex
import subprocess

# Commands the developer access has had from the start (P0 report §3.2).
BASIS = {"bildschirm", "tippen", "wischen", "taste", "text"}
# Commands of the extended remote control (the help text names them).
NEU = {"rollen", "taste_kombi", "text_unicode", "oeffne", "zustand", "lesen", "dienst"}
# Read-only stand-in for `zustand` on older images: usettings over the shell's bus socket.
ERSATZ_ZUSTAND = "usettings --lang en --socket /run/ultar/bus/desktop.sock get {key}"


class GeraetFehler(Exception):
    """A command of the device failed (exit code or `fehler:` answer)."""


class Geraet:
    """One device reached with ssh (optionally through a jump host)."""

    def __init__(self, ziel, port=2222, schluessel=None, sprung=None, zeit=30):
        self.ziel = ziel
        self.port = port
        self.schluessel = schluessel
        self.sprung = sprung
        self.zeit = zeit
        self._faehig = None

    def _ssh(self):
        cmd = ["ssh", "-n", "-p", str(self.port), "-o", "BatchMode=yes",
               "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
               "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=6"]
        if self.schluessel:
            cmd += ["-i", self.schluessel]
        if self.sprung:
            cmd += ["-J", self.sprung]
        return cmd + [self.ziel]

    def roh(self, zeile, binaer=False):
        """Runs one command line; returns (exit code, output)."""
        r = subprocess.run(self._ssh() + [zeile], capture_output=True, timeout=self.zeit)
        out = r.stdout if binaer else r.stdout.decode("utf-8", "replace")
        return r.returncode, out

    def befehl(self, zeile):
        """Runs one command; raises GeraetFehler unless it went through."""
        code, out = self.roh(zeile)
        if code != 0 or out.startswith("fehler:"):
            raise GeraetFehler(f"{zeile}: {out.strip() or 'Rückgabe ' + str(code)}")
        return out

    def faehigkeiten(self):
        """What the developer access of this image can do (read from its help text)."""
        if self._faehig is None:
            _, hilfe = self.roh("ultar-hilfe")
            f = set(BASIS)
            if "rollen" in hilfe and "zustand" in hilfe:
                f |= NEU
            code, _ = self.roh("command -v usettings")
            if code == 0:
                f.add("zustand_ersatz")
            self._faehig = f
        return self._faehig

    def foto(self):
        """Screenshot: (PNG bytes, width, height). The answer names path and size."""
        antwort = self.befehl("bildschirm").split()
        pfad, groesse = antwort[0], antwort[1] if len(antwort) > 1 else "0x0"
        code, daten = self.roh(f"cat {shlex.quote(pfad)}", binaer=True)
        if code != 0 or not daten.startswith(b"\x89PNG"):
            raise GeraetFehler(f"Foto {pfad} nicht lesbar")
        w, h = (int(x) for x in groesse.split("x"))
        return daten, w, h

    def zustand(self, key):
        """The value of one setting as text (over the bus)."""
        if "zustand" in self.faehigkeiten():
            out = self.befehl(f"zustand {key}")
        elif "zustand_ersatz" in self.faehigkeiten():
            out = self.befehl(ERSATZ_ZUSTAND.format(key=shlex.quote(key)))
        else:
            raise GeraetFehler("kein Weg, den Zustand zu lesen")
        return wert_aus(out, key)

    def dienst(self, name):
        """The state of one service (running, stopped …)."""
        return wert_aus(self.befehl(f"zustand dienst {name}"), name)

    def lesen(self):
        """Lines of text on the screen: [(x, y, w, h, sure, text)] in screen pixels."""
        return zeilen_aus(self.befehl("lesen"))


def wert_aus(antwort, key):
    """`KEY = value` → value (the first such line)."""
    for zeile in antwort.splitlines():
        links, gleich, rechts = zeile.partition(" = ")
        if gleich and links.strip() == key:
            return rechts.strip()
    raise GeraetFehler(f"keine Antwort für {key}: {antwort.strip()}")


def zeilen_aus(antwort):
    """Lines of `lesen` (`x y w h sure text`)."""
    out = []
    for zeile in antwort.splitlines():
        teile = zeile.split(" ", 5)
        if len(teile) == 6 and all(t.isdigit() for t in teile[:5]):
            x, y, w, h, s = (int(t) for t in teile[:5])
            out.append((x, y, w, h, s, teile[5]))
    return out
