#!/usr/bin/env python3
"""The access point of ultar-netd against Linux and a foreign station (OFFEN-PLAN 4.3f, 8.1): two made-up Wi-Fi cards
(mac80211_hwsim), the program `zugangspunkt` on one, wpa_supplicant on the other. As root on a computer for tests, never in the CI.

   zugangspunkt-hwsim.py <program zugangspunkt> [directory for the logs]

The module is loaded without a card (radios=0) and only if it was not there; the cards are made inside a network namespace of
this run and go with it: the computer's own networks, and whoever manages them, never see them. Whatever happens, at the end the
module is taken out again and the list of modules and networks is shown.
Last line: `ZUGANGSPUNKT-LINUX: ALLES OK` or `ZUGANGSPUNKT-LINUX: FEHLER …`."""
import os
import re
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time

NAME, PASSWORD, MODULE = "Ultar-Probe", "probe-ohne-inhalt", "mac80211_hwsim"
NEW_RADIO, DESTROY_ON_CLOSE = 4, 16  # HWSIM_CMD_NEW_RADIO, HWSIM_ATTR_DESTROY_RADIO_ON_CLOSE
GET_INTERFACE, SET_WIPHY_NETNS = 5, 49  # NL80211_CMD_…
WIPHY, IFNAME, PID = 1, 4, 82  # NL80211_ATTR_…
HERE, THERE = "10.99.0.1", "10.99.0.2"
wrong = []


def right(ok, what, more=""):
    print(("ok     " if ok else "FEHLER ") + what + ("" if ok else f" ({more})"), flush=True)
    if not ok:
        wrong.append(what)


def attr(kind, data=b""):
    return struct.pack("HH", 4 + len(data), kind) + data + b"\0" * (-len(data) % 4)


def attrs(p):
    """Number and content of every attribute of an answer."""
    p, found = p[4:], {}
    while len(p) >= 4:
        size, kind = struct.unpack_from("HH", p)
        found[kind], p = p[4:size], p[size + 3 & ~3:]
    return found


class Genl:
    """One socket of generic netlink; what it made goes when it is closed."""

    def __init__(self):
        self.s = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 16)
        self.s.bind((0, 0))
        self.n = 0

    def call(self, family, command, more=b"", version=1, flags=5):
        """The answers (`flags`: 5 a request with a receipt, 0x301 a list)."""
        self.n += 1
        body = struct.pack("BBH", command, version, 0) + more
        self.s.send(struct.pack("IHHII", 16 + len(body), family, flags, self.n, 0) + body)
        answers = []
        while True:
            d, at = self.s.recv(65536), 0
            while at < len(d):
                size, kind = struct.unpack_from("IH", d, at)
                p, at = d[at + 16:at + size], at + (size + 3 & ~3)
                error = struct.unpack_from("i", p)[0] if kind == 2 else 0
                if error < 0:
                    raise OSError(-error, f"{os.strerror(-error)} (command {command})")
                if kind in (2, 3):
                    return answers
                answers.append(p)

    def family(self, name):
        answer = self.call(16, 3, attr(2, name.encode() + b"\0"), 2)[0]
        return struct.unpack("H", attrs(answer)[1])[0]

    def cards(self):
        """Name and number of every Wi-Fi card of this namespace."""
        found = [attrs(p) for p in self.call(self.family("nl80211"), GET_INTERFACE, flags=0x301)]
        return sorted((a[IFNAME].rstrip(b"\0").decode(), struct.unpack("I", a[WIPHY])[0]) for a in found if IFNAME in a)


def run(*command, **more):
    return subprocess.run(command, capture_output=True, text=True, **more)


def loaded():
    with open("/proc/modules", encoding="ascii") as f:
        return any(line.split()[0] == MODULE for line in f)


def read(path, start=0):
    with open(path, "rb") as f:
        f.seek(start)
        return f.read().decode("utf-8", "replace")


def until(path, pattern, seconds, start=0):
    end = time.time() + seconds
    while time.time() < end:
        if m := re.search(pattern, read(path, start)):
            return m
        time.sleep(0.2)
    return None


class Station:
    """wpa_supplicant on the second card, in a namespace of its own."""

    def __init__(self, logs, tag, lines):
        self.log = f"{logs}/station-{tag}.txt"
        conf = f"{logs}/station-{tag}.conf"
        with open(conf, "w", encoding="utf-8") as f:
            f.write(f"network={{\n ssid=\"{NAME}\"\n scan_freq=2412 2437 2462\n " + "\n ".join(lines) + "\n}\n")
        with open(self.log, "w", encoding="utf-8") as out:
            self.p = subprocess.Popen([*there, "wpa_supplicant", "-D", "nl80211", "-i", second, "-c", conf], stdout=out, stderr=out)

    def end(self):
        self.p.send_signal(signal.SIGTERM)
        self.p.wait(10)


# the station's side of [`answers`]: how many of its datagrams come back as they went
ASK = """import socket, sys
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(2); n = 0
for i in range(20):
    d = bytes([i]) * 1200; s.sendto(d, (sys.argv[1], 7007))
    try: n += s.recv(2000) == d
    except OSError: pass
print(n)"""


def answers():
    """How many of 20 datagrams of the station come back from this side."""
    run("ip", "address", "replace", HERE + "/24", "dev", first)
    run(*there, "ip", "address", "replace", THERE + "/24", "dev", second)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as echo:
        echo.bind((HERE, 7007))
        echo.settimeout(3)
        asks = subprocess.Popen([*there, "python3", "-c", ASK, HERE], stdout=subprocess.PIPE, text=True)
        while asks.poll() is None:
            try:
                data, who = echo.recvfrom(2000)
                echo.sendto(data, who)
            except OSError:
                continue
    return int(asks.stdout.read() or 0)


def check(program, logs):
    log = f"{logs}/zugangspunkt.txt"
    with open(log, "w", encoding="utf-8") as out:
        tower = subprocess.Popen([program, first, "75", NAME, PASSWORD], stdout=out, stderr=out)
    try:
        on = until(log, r"on: .* channel (\d+)", 40)
        right(on, "Linux takes the beacon: the network is on", read(log)[-300:])
        if not on:
            return
        for tag, lines in (("wpa2", ["key_mgmt=WPA-PSK", f"psk=\"{PASSWORD}\"", "ieee80211w=0"]),
                           ("wpa3", ["key_mgmt=SAE", f"sae_password=\"{PASSWORD}\"", "ieee80211w=2"])):
            start = os.path.getsize(log)
            s = Station(logs, tag, lines)
            joined = until(s.log, r"CTRL-EVENT-CONNECTED", 20)
            right(joined, f"{tag}: wpa_supplicant joins", read(s.log)[-500:])
            back = answers() if joined else 0
            right(back >= 19, f"{tag}: data both ways, under the keys", f"{back} of 20 datagrams")
            s.end()
            gone = until(log, r"guests \[\[[^\n]*\n(?:[^\n]*\n)*?[^\n]*guests \[\]", 10, start)
            right(gone, f"{tag}: it was a guest, says good-bye and is gone", read(log, start))
        s = Station(logs, "falsch", ["key_mgmt=WPA-PSK", "psk=\"ein anderes Wort\""])
        refused = until(s.log, r"WRONG_KEY|4-Way Handshake failed|pre-shared key may be incorrect", 25)
        text = read(s.log)
        right(refused and "CTRL-EVENT-CONNECTED" not in text, "a wrong password does not come in", text[-500:])
        s.end()
        tower.wait(90)
        text = read(log)
        right("ZUGANGSPUNKT: ALLES OK" in text, "the card is a station again", text[-400:])
    finally:
        if tower.poll() is None:
            tower.kill()


def main():
    global first, second, there
    program = os.path.abspath(sys.argv[1])
    logs = sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp(prefix="zugangspunkt-")
    os.makedirs(logs, exist_ok=True)
    before, was = run("ip", "-br", "link").stdout, loaded()
    if not was:
        subprocess.run(["modprobe", MODULE, "radios=0"], check=True)
    child = os.fork()
    if child == 0:
        code, other = 1, None
        try:
            os.unshare(os.CLONE_NEWNET)
            air = Genl()
            for _ in range(2):
                air.call(air.family("MAC80211_HWSIM"), NEW_RADIO, attr(DESTROY_ON_CLOSE))
            time.sleep(1)
            (first, _), (second, number) = air.cards()
            other = subprocess.Popen(["unshare", "-n", "sleep", "300"])
            time.sleep(1)
            air.call(air.family("nl80211"), SET_WIPHY_NETNS, attr(WIPHY, struct.pack("I", number)) + attr(PID, struct.pack("I", other.pid)))
            there = ["nsenter", "-t", str(other.pid), "-n"]
            print(f"       cards {first} here, {second} in a namespace of its own; logs in {logs}", flush=True)
            for command in (["ip", "link", "set", first, "up"], [*there, "ip", "link", "set", second, "up"]):
                subprocess.run(command, check=True)
            check(program, logs)
            code = bool(wrong)
        except Exception as e:  # noqa: BLE001
            right(False, "the run", repr(e))
        finally:
            if other:
                other.kill()
                other.wait()
            print("ZUGANGSPUNKT-LINUX: " + ("ALLES OK" if not wrong else "FEHLER " + "; ".join(wrong)), flush=True)
            os._exit(code)
    _, status = os.waitpid(child, 0)
    if not was:
        time.sleep(1)
        run("rmmod", MODULE)
    print(f"       module there afterwards: {loaded()} (before: {was}); the computer's networks as before: {run('ip', '-br', 'link').stdout == before}")
    return os.waitstatus_to_exitcode(status)


if __name__ == "__main__":
    sys.exit(main())
