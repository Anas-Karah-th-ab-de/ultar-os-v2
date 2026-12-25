#!/usr/bin/env python3
"""The access point of ultar-netd against Linux and a foreign station (OFFEN-PLAN 4.3f, 8.1): two made-up Wi-Fi cards
(mac80211_hwsim), the program `zugangspunkt` on one, wpa_supplicant on the other. As root on a computer for tests, never in the CI.

   zugangspunkt-hwsim.py <program zugangspunkt> [directory for the logs]

The cards, their namespaces and how it cleans up: `hwsim.py`.
Last line: `ZUGANGSPUNKT-LINUX: ALLES OK` or `ZUGANGSPUNKT-LINUX: FEHLER …`."""
import os
import signal
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hwsim import read, right, run, stage, until  # noqa: E402

NAME, PASSWORD = "Ultar-Probe", "probe-ohne-inhalt"
HERE, THERE = "10.99.0.1", "10.99.0.2"


class Station:
    """wpa_supplicant on the second card, in a namespace of its own."""

    def __init__(self, card, logs, tag, lines):
        self.log = f"{logs}/station-{tag}.txt"
        conf = f"{logs}/station-{tag}.conf"
        with open(conf, "w", encoding="utf-8") as f:
            f.write(f"network={{\n ssid=\"{NAME}\"\n scan_freq=2412 2437 2462\n " + "\n ".join(lines) + "\n}\n")
        self.p = card.start(self.log, "wpa_supplicant", "-D", "nl80211", "-i", card.name, "-c", conf)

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


def answers(first, second):
    """How many of 20 datagrams of the station come back from this side."""
    run("ip", "address", "replace", HERE + "/24", "dev", first.name)
    second.run("ip", "address", "replace", THERE + "/24", "dev", second.name)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as echo:
        echo.bind((HERE, 7007))
        echo.settimeout(3)
        asks = subprocess.Popen([*second.inside, "python3", "-c", ASK, HERE], stdout=subprocess.PIPE, text=True)
        while asks.poll() is None:
            try:
                data, who = echo.recvfrom(2000)
                echo.sendto(data, who)
            except OSError:
                continue
    return int(asks.stdout.read() or 0)


# the station's side of [`everybody`]: how many of the 20 it hears
HEAR = """import socket, time
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("", 7008)); s.settimeout(1); n, end = 0, time.time() + 6
print("ready", flush=True)
while n < 20 and time.time() < end:
    try: n += len(s.recv(2000)) == 1000
    except OSError: pass
print(n)"""


def everybody(first, second):
    """How many of 20 datagrams to everybody arrive at the station: they go under the network's key for all."""
    hears = subprocess.Popen([*second.inside, "python3", "-c", HEAR], stdout=subprocess.PIPE, text=True)
    hears.stdout.readline()
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        s.setsockopt(socket.SOL_SOCKET, socket.SO_BINDTODEVICE, first.name.encode())
        for _ in range(20):
            s.sendto(bytes(1000), ("255.255.255.255", 7008))
            time.sleep(0.05)
    return int(hears.stdout.read() or 0)


def check(cards, logs):
    first, second = cards
    log = f"{logs}/zugangspunkt.txt"
    tower = first.start(log, os.path.abspath(sys.argv[1]), first.name, "75", NAME, PASSWORD)
    try:
        on = until(log, r"on: .* channel (\d+)", 40)
        right(on, "Linux takes the beacon: the network is on", read(log)[-300:])
        if not on:
            return
        for tag, lines in (("wpa2", ["key_mgmt=WPA-PSK", f"psk=\"{PASSWORD}\"", "ieee80211w=0"]),
                           ("wpa3", ["key_mgmt=SAE", f"sae_password=\"{PASSWORD}\"", "ieee80211w=2"])):
            start = os.path.getsize(log)
            s = Station(second, logs, tag, lines)
            joined = until(s.log, r"CTRL-EVENT-CONNECTED", 20)
            right(joined, f"{tag}: wpa_supplicant joins", read(s.log)[-500:])
            back = answers(first, second) if joined else 0
            right(back >= 19, f"{tag}: data both ways, under the keys", f"{back} of 20 datagrams")
            all_ = everybody(first, second) if joined else 0
            right(all_ >= 19, f"{tag}: what goes to everybody arrives", f"{all_} of 20 datagrams")
            s.end()
            gone = until(log, r"guests \[\[[^\n]*\n(?:[^\n]*\n)*?[^\n]*guests \[\]", 10, start)
            right(gone, f"{tag}: it was a guest, says good-bye and is gone", read(log, start))
        s = Station(second, logs, "falsch", ["key_mgmt=WPA-PSK", "psk=\"ein anderes Wort\""])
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


if __name__ == "__main__":
    sys.exit(stage("ZUGANGSPUNKT-LINUX", 2, check, *sys.argv[2:3]))
