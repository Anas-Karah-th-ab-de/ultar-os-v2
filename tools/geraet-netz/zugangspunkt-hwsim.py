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
SET_WIPHY_NETNS, WIPHY, PID = 49, 1, 82  # NL80211_CMD_SET_WIPHY_NETNS, NL80211_ATTR_WIPHY, NL80211_ATTR_PID
HERE, THERE = "10.99.0.1", "10.99.0.2"
wrong = []


def right(ok, what, more=""):
    print(("ok     " if ok else "FEHLER ") + what + ("" if ok else f" ({more})"), flush=True)
    if not ok:
        wrong.append(what)


def attr(kind, data=b""):
    return struct.pack("HH", 4 + len(data), kind) + data + b"\0" * (-len(data) % 4)


class Genl:
    """One socket of generic netlink; what it made goes when it is closed."""

    def __init__(self):
        self.s = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 16)
        self.s.bind((0, 0))
        self.n = 0

    def call(self, family, command, attrs, version=1):
        self.n += 1
        body = struct.pack("BBH", command, version, 0) + attrs
        self.s.send(struct.pack("IHHII", 16 + len(body), family, 5, self.n, 0) + body)
        answer = b""
        while True:
            d, at = self.s.recv(65536), 0
            while at < len(d):
                size, kind = struct.unpack_from("IH", d, at)
                p, at = d[at + 16:at + size], at + (size + 3 & ~3)
                if kind != 2:
                    answer = p
                    continue
                error = struct.unpack_from("i", p)[0]
                if error < 0:
                    raise OSError(-error, f"{os.strerror(-error)} (command {command})")
                return answer

    def family(self, name):
        p = self.call(16, 3, attr(2, name.encode() + b"\0"), 2)[4:]
        while p:
            size, kind = struct.unpack_from("HH", p)
            if kind == 1:
                return struct.unpack_from("H", p, 4)[0]
            p = p[size + 3 & ~3:]
        raise OSError(f"no family {name}")


def run(*command, **more):
    return subprocess.run(command, capture_output=True, text=True, **more)


def loaded():
    with open("/proc/modules", encoding="ascii") as f:
        return any(line.split()[0] == MODULE for line in f)


def phys():
    """Wi-Fi card (number) of every wireless interface of this namespace."""
    found = {}
    for n in run("ip", "-o", "link").stdout.splitlines():
        name = n.split(": ")[1].split("@")[0]
        try:
            with open(f"/sys/class/net/{name}/phy80211/index", encoding="ascii") as f:
                found[name] = int(f.read())
        except OSError:
            continue
    return found


def until(path, pattern, seconds):
    end = time.time() + seconds
    while time.time() < end:
        with open(path, encoding="utf-8", errors="replace") as f:
            if m := re.search(pattern, f.read()):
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


def pings():
    run("ip", "address", "replace", HERE + "/24", "dev", first)
    run(*there, "ip", "address", "replace", THERE + "/24", "dev", second)
    p = run(*there, "ping", "-c", "3", "-i", "0.3", "-W", "2", HERE)
    return re.search(r"(\d) received", p.stdout), p.stdout[-200:]


def check(program, logs):
    log = f"{logs}/zugangspunkt.txt"
    with open(log, "w", encoding="utf-8") as out:
        tower = subprocess.Popen([program, first, "75", NAME, PASSWORD], stdout=out, stderr=out)
    try:
        on = until(log, r"on: .* channel (\d+)", 40)
        right(on, "Linux takes the beacon: the network is on", open(log, encoding="utf-8").read()[-300:])
        if not on:
            return
        for tag, lines in (("wpa2", ["key_mgmt=WPA-PSK", f"psk=\"{PASSWORD}\"", "ieee80211w=0"]),
                           ("wpa3", ["key_mgmt=SAE", f"sae_password=\"{PASSWORD}\"", "ieee80211w=2"])):
            s = Station(logs, tag, lines)
            joined = until(s.log, r"CTRL-EVENT-CONNECTED", 20)
            right(joined, f"{tag}: wpa_supplicant joins", open(s.log, encoding="utf-8").read()[-500:])
            got, said = pings() if joined else (None, "not joined")
            right(got and got[1] == "3", f"{tag}: data both ways, under the keys", said)
            s.end()
            right(until(log, r"guests \[\[.*\n(.*\n)*.*guests \[\]", 10), f"{tag}: it says good-bye and is gone")
            with open(log, "r+", encoding="utf-8") as f:  # (the next one is looked for in what comes after)
                f.write(f.read().replace("guests [", "guest was ["))
        s = Station(logs, "falsch", ["key_mgmt=WPA-PSK", "psk=\"ein anderes Wort\""])
        refused = until(s.log, r"WRONG_KEY|4-Way Handshake failed|pre-shared key may be incorrect", 25)
        text = open(s.log, encoding="utf-8").read()
        right(refused and "CTRL-EVENT-CONNECTED" not in text, "a wrong password does not come in", text[-500:])
        s.end()
        tower.wait(90)
        text = open(log, encoding="utf-8").read()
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
            cards = phys()
            (first, _), (second, number) = sorted(cards.items())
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
