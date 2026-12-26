#!/usr/bin/env python3
"""The kernel's DHCP client in a network where the offered address is taken (OFFEN-PLAN 8.5): this script is the
whole network of a QEMU machine – its card's frames come as UDP datagrams (`-netdev dgram`). It gives 192.0.2.50
first, for which another device answers, then 192.0.2.51. Then another router has the address of the one before, as when
the box at home is replaced, or a person goes into a network whose box has the same address (every FRITZ!Box has).

   dhcp-konflikt.py <esp.img>

Right is: the machine asks the network for .50 before it uses it (sender 0.0.0.0), declines it (DHCPDECLINE naming the
address and the server) and never sends anything from it; it takes .51 after its questions stayed unanswered, and says
so in /sys/class/net/<if>/ultar_ipv4. It writes to the new router after half a minute, and at once when the cable was out.
Last line `DHCP-KONFLIKT: ALLES OK` or `DHCP-KONFLIKT: FEHLER …`."""
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

SERVER, TAKEN, FREE = "192.0.2.1", "192.0.2.50", "192.0.2.51"
MY_MAC, OTHER_MAC = bytes.fromhex("020000000001"), bytes.fromhex("020000000050")
ROUTERS = [MY_MAC, bytes.fromhex("020000000002"), bytes.fromhex("020000000003")]
WRITES = f"/bin/busybox sh -c 'while :; do /bin/busybox ping -c 1 -W 1 {SERVER}; /bin/busybox sleep 1; done'"
CODE, VARS = "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"


def ip(text):
    return socket.inet_aton(text)


def checksum(data):
    data += b"\0" * (len(data) % 2)
    total = sum(struct.unpack(f">{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xffff) + (total >> 16)
    return ~total & 0xffff


class Net:
    """The other side of the cable: a DHCP server, which is the router too, and a device that has TAKEN."""

    def __init__(self):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.bind(("127.0.0.1", 0))
        free = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        free.bind(("127.0.0.1", 0))
        self.guest = free.getsockname()
        free.close()
        self.said, self.next, self.used = [], TAKEN, []
        self.router, self.to = MY_MAC, []  # the router's hardware address; when a packet went to which one
        threading.Thread(target=self.run, daemon=True).start()

    def netdev(self):
        here = self.sock.getsockname()
        return (f"dgram,id=n,local.type=inet,local.host=127.0.0.1,local.port={self.guest[1]},"
                f"remote.type=inet,remote.host=127.0.0.1,remote.port={here[1]}")

    def say(self, what):
        self.said.append((time.time(), what))
        print(f"[netz] {what}", flush=True)

    def send(self, frame):
        self.sock.sendto(frame.ljust(60, b"\0"), self.guest)

    def run(self):
        while True:
            f = self.sock.recv(65536)
            if f[12:14] == b"\x08\x00":
                self.to.append((time.time(), f[:6]))
            if f[12:14] == b"\x08\x06" and len(f) >= 42:
                self.arp(f)
            elif f[12:14] == b"\x08\x00" and f[23] == 17:
                self.udp(f)

    def arp(self, f):
        asks, sender, target = f[21] == 1, socket.inet_ntoa(f[28:32]), socket.inet_ntoa(f[38:42])
        if sender != "0.0.0.0":
            self.used.append(sender)
        if not asks:
            return
        if sender == "0.0.0.0":
            self.say(f"probe {target}")
        who = {TAKEN: OTHER_MAC, SERVER: self.router}.get(target)
        if who:
            self.send(f[6:12] + who + f[12:20] + b"\0\2" + who + ip(target) + f[22:32])

    def udp(self, f):
        begin = 14 + (f[14] & 15) * 4
        source = socket.inet_ntoa(f[26:30])
        if source != "0.0.0.0":
            self.used.append(source)
        d = f[begin + 8:]
        if struct.unpack(">H", f[begin + 2:begin + 4])[0] != 67 or len(d) < 241:
            return
        options, p = {}, 240
        while p + 1 < len(d) and d[p] != 255:
            options[d[p]] = d[p + 2:p + 2 + d[p + 1]]
            p += 2 + d[p + 1]
        kind = options.get(53, b"\0")[0]
        wanted = socket.inet_ntoa(options[50]) if 50 in options else ""
        if kind == 1:
            self.answer(d, 2, self.next)
        elif kind == 3:
            self.say(f"request {wanted}")
            self.answer(d, 5, wanted or self.next)
        elif kind == 4:
            self.say(f"decline {wanted} server {socket.inet_ntoa(options.get(54, bytes(4)))}")
            self.next = FREE

    def answer(self, d, kind, address):
        m = bytearray(240)
        m[0:3], m[4:8], m[16:20], m[20:24] = b"\2\1\6", d[4:8], ip(address), ip(SERVER)
        m[28:34], m[236:240] = d[28:34], b"\x63\x82\x53\x63"
        for option, value in ((53, bytes([kind])), (54, ip(SERVER)), (1, ip("255.255.255.0")), (3, ip(SERVER)),
                              (6, ip(SERVER)), (51, struct.pack(">I", 3600))):
            m += bytes([option, len(value)]) + value
        m += b"\xff"
        udp = struct.pack(">4H", 67, 68, 8 + len(m), 0) + m
        head = struct.pack(">BBHHHBBH4s4s", 0x45, 0, 20 + len(udp), 0, 0, 64, 17, 0, ip(SERVER), b"\xff" * 4)
        head = head[:10] + struct.pack(">H", checksum(head)) + head[12:]
        self.send(b"\xff" * 6 + self.router + b"\x08\x00" + head + udp)

    def first(self, mac, since, seconds):
        """Waits at most `seconds` from `since` on for a packet to `mac`; how long it took, None: there was none."""
        while time.time() < since + seconds:
            took = [t - since for t, to in list(self.to) if to == mac and t >= since]
            if took:
                return took[0]
            time.sleep(0.2)
        return None


def monitor(path, line):
    with socket.socket(socket.AF_UNIX) as m:
        m.connect(path)
        m.sendall(line.encode() + b"\n")
        time.sleep(0.5)


def other_router(net, qemu):
    """The router is replaced, first behind a cable nobody touches, then while the cable is out; what is wrong."""
    _, second, third = ROUTERS
    if net.first(MY_MAC, time.time(), 30) is None:
        return ["the machine does not write to its router"]
    net.router, since = second, time.time()
    took = net.first(second, since, 75)  # (30 s and one ping; more on a busy computer)
    if took is None:
        return ["a new router with the address of the old one gets nothing: everything goes to the old one"]
    net.say(f"another router: written to after {took:.0f} s")
    monitor(qemu, "set_link nic0 off")
    time.sleep(3)
    net.router, since = third, time.time()
    monitor(qemu, "set_link nic0 on")
    took = net.first(third, since, 30)
    net.say("the router of another network: " + ("never written to" if took is None else f"written to after {took:.0f} s"))
    late = [t for t, to in list(net.to) if to == second and t >= since]
    if took is None or late:
        return [f"in another network the machine writes to the router of the one before ({len(late)} packets)"]
    return []


def main():
    net = Net()
    with tempfile.TemporaryDirectory() as work:
        subprocess.run(["cp", VARS, f"{work}/vars.fd"], check=True)
        accel = ["-accel", "kvm"] if os.access("/dev/kvm", os.R_OK | os.W_OK) else []
        p = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", *accel, "-m", "1024", "-smp", "2", "-cpu", "max", "-display", "none",
             "-no-reboot", "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive",
             f"if=pflash,format=raw,file={work}/vars.fd", "-drive", f"file={sys.argv[1]},if=none,id=b,format=raw,snapshot=on",
             "-device", "virtio-blk-pci,drive=b", "-netdev", net.netdev(), "-device", "virtio-net-pci,netdev=n,id=nic0",
             "-monitor", f"unix:{work}/mon,server,nowait", "-serial", "stdio"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        out = bytearray()
        threading.Thread(target=lambda: [out.extend(b) for b in iter(lambda: p.stdout.read1(4096), b"")], daemon=True).start()
        end, state, wrong = time.time() + 180, "", []
        try:
            while time.time() < end and f"address={FREE}/24" not in state and p.poll() is None:
                time.sleep(2)
                if re.search(rb"ultar-kern[^\n>]*> ", out):
                    at = len(out)
                    p.stdin.write(b"cat /sys/class/net/eth0/ultar_ipv4\r")
                    p.stdin.flush()
                    time.sleep(1)
                    state = out[at:].decode("utf-8", "replace")
            if f"address={FREE}/24" in state:
                p.stdin.write(WRITES.encode() + b"\r")
                p.stdin.flush()
                wrong += other_router(net, f"{work}/mon")
        finally:
            p.kill()
    said = [what for _, what in net.said]
    at = {what: t for t, what in reversed(net.said)}
    if f"probe {TAKEN}" not in said:
        wrong.append(f"{TAKEN} was not looked for before use")
    if f"decline {TAKEN} server {SERVER}" not in said:
        wrong.append(f"{TAKEN} was not declined")
    if TAKEN in net.used:
        wrong.append(f"something was sent from {TAKEN}, which another device has")
    if said.count(f"probe {FREE}") < 2:
        wrong.append(f"{FREE} was not looked for")
    if f"address={FREE}/24" not in state or "state=bound" not in state:
        wrong.append(f"{FREE} is not in force: {' '.join(state.split())[:300]}")
    waited = at.get(f"request {FREE}", 0) - at.get(f"decline {TAKEN} server {SERVER}", 0)
    if not wrong and waited < 9:
        wrong.append(f"asked again {waited:.0f} s after the decline (at least 10)")
    print("DHCP-KONFLIKT: " + ("FEHLER " + "; ".join(wrong) if wrong else "ALLES OK"))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
