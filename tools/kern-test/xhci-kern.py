#!/usr/bin/env python3
"""The kernel's own xHCI driver with its interrupt on and with a controller that gives up (xhci-kern.sh).
   xhci-kern.py <esp.img> <stick.img> <log> [seconds of pointer movement, default 40]
The image starts a test kernel (features konsole, xhci-irq; ULTAR_TEST_FEHLER=1). Steps, each one line `ok`/`FAIL`:
1. interrupt set up; the mouse moves about a thousand times a second and keys are typed while a program that
   sleeps and wakes keeps core 0 between its main loop and programs; afterwards the console still answers and the
   interrupts announced the reports (a tick may read a report just before its interrupt arrives: up to 5 %);
2. `testfehler xhci`: the controller gives up, the kernel resets it, keyboard, mouse and stick are back;
3. the same again until the kernel stops trying (three restarts in ten minutes): taken off, no loop, still alive."""
import os
import re
import select
import socket
import subprocess
import sys
import tempfile
import time

IMG, STICK, LOG = sys.argv[1:4]
SECONDS = float(sys.argv[4]) if len(sys.argv) > 4 else 40
PROMPT = re.compile(rb"ultar-kern:[^\n>]*> $")


class Vm:
    """QEMU with the serial console on a pipe and the monitor on a socket."""

    def __init__(self, work):
        code, own = "/usr/share/OVMF/OVMF_CODE_4M.fd", f"{work}/vars.fd"
        subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", own], check=True)
        # VT-d without interrupt remapping: the kernel's driver keeps the controller, and a bad address is a DMA fault
        args = ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", os.environ.get("SMP", "4"), "-cpu", "max",
                "-display", "none", "-no-reboot", "-device", "intel-iommu,intremap=off,caching-mode=on",
                "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={own}",
                "-drive", f"file={IMG},if=none,id=b,format=raw", "-device", "nvme,drive=b,serial=start",
                "-device", "qemu-xhci,id=ux", "-device", "usb-kbd,bus=ux.0", "-device", "usb-mouse,bus=ux.0",
                "-drive", f"file={STICK},if=none,id=s,format=raw", "-device", "usb-storage,bus=ux.0,drive=s",
                "-monitor", f"unix:{work}/mon,server,nowait", "-serial", "stdio"]
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.mon_path, self.mon, self.all = f"{work}/mon", None, b""

    def read(self, seconds, until=None, start=None):
        """Reads the console for `seconds`, or until `until` matches what came since `start`."""
        start = len(self.all) if start is None else start
        end = time.time() + seconds
        while time.time() < end:
            if until and until.search(self.all[start:]):
                return True
            if select.select([self.p.stdout], [], [], 0.05)[0]:
                got = os.read(self.p.stdout.fileno(), 65536)
                if not got:
                    return False
                self.all += got
        return bool(until and until.search(self.all[start:]))

    def run(self, cmd, seconds=30):
        """One console command; its output, or None when the prompt did not come back."""
        start = len(self.all)
        self.p.stdin.write(cmd.encode() + b"\r")
        self.p.stdin.flush()
        self.read(0.3)
        return self.all[start:].decode("utf-8", "replace") if self.read(seconds, PROMPT, start) else None

    def monitor(self, *cmds):
        if self.mon is None:
            self.mon = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            self.mon.connect(self.mon_path)
        self.mon.sendall("".join(c + "\n" for c in cmds).encode())
        while select.select([self.mon], [], [], 0)[0] and self.mon.recv(65536):
            pass

    def usb(self):
        text = self.run("/bin/busybox ls /sys/bus/usb/devices") or ""
        return sorted(set(re.findall(r"\b1-\d+\b", text)))


failed = 0


def check(what, good, more=""):
    global failed
    failed += not good
    print(f"{'ok  ' if good else 'FAIL'}  {what}{': ' + more if more else ''}", flush=True)
    return good


def counts(vm):
    m = re.search(r"xhci-irq=(\d+) (\d+) (\d+)", vm.run("/bin/busybox cat /proc/ultar/geraet") or "")
    return tuple(map(int, m.groups())) if m else None


def storm(vm):
    """The pointer moves and keys are typed while a program (xhci-last.sh, in the foreground) sleeps and wakes all the
    time for SECONDS; whether it came to its end, and how many movements there were."""
    start = len(vm.all)
    vm.p.stdin.write(f"/bin/busybox sh /bin/xhci-last.sh {SECONDS:.0f}\r".encode())
    vm.p.stdin.flush()
    vm.read(1)
    end, n = time.time() + SECONDS, 0
    while time.time() < end:
        vm.monitor(*(f"mouse_move {1 if (n + k) % 2 else -1} 1" for k in range(4)))
        if n % 400 == 0:
            vm.monitor("sendkey shift")
        n += 4
        vm.read(0.004)
    return vm.read(60, re.compile(rb"LAST-ENDE\r?\n(?s:.*)ultar-kern:[^\n>]*> $"), start), n


def interrupt(vm):
    check("the controller has its interrupt", b"interrupt vector" in vm.all)
    before = counts(vm)
    done, moved = storm(vm)
    after = counts(vm) if done else None
    if check(f"the console answers after {moved} pointer movements in {SECONDS:.0f} s", after is not None) and before:
        n, delivered, missed = (b - a for a, b in zip(before, after))
        check("interrupts came and announced the reports", n > 100 and delivered > 100 and missed * 20 <= delivered,
              f"{n} interrupts, {delivered} deliveries, {missed} missed")


def gives_up(vm):
    want = vm.usb()
    check("keyboard, mouse and stick are attached", len(want) == 3, " ".join(want))
    for turn in range(1, 5):
        start = len(vm.all)
        vm.run("testfehler xhci")
        word = rb"works again" if turn <= 3 else rb"too often: taken off"
        if not check(f"controller gave up ({turn}): " + ("set up again" if turn <= 3 else "taken off"),
                     vm.read(30, re.compile(word), start)):
            return
        vm.read(3)
        have = vm.usb()
        check(f"devices after it ({turn})", have == (want if turn <= 3 else []), " ".join(have) or "none")
        if turn <= 3:
            disks = vm.run("platten") or ""
            check(f"the stick is a disk again ({turn})", len(re.findall(r"^\d+: usb\S* .*?[1-9]", disks, re.M)) >= 1)
    check("the system goes on", (vm.run("/bin/busybox echo lebt") or "").count("lebt") == 2)


with tempfile.TemporaryDirectory(prefix="xhci-kern-") as folder:
    vm = Vm(folder)
    try:
        if check("the kernel starts", vm.read(90, PROMPT, 0)):
            interrupt(vm)
            gives_up(vm)
        check("no kernel stop", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))
    finally:
        vm.p.kill()
        vm.p.wait()
        with open(LOG, "wb") as f:
            f.write(vm.all)
sys.exit(1 if failed else 0)
