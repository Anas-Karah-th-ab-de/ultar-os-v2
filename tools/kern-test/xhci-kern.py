#!/usr/bin/env python3
"""The kernel's own xHCI driver with its interrupt on and with a controller that gives up (xhci-kern.sh).
   xhci-kern.py <esp.img> <stick.img> <log> [seconds of pointer movement, default 40]
The image starts a test kernel (features konsole, xhci-irq; ULTAR_TEST_FEHLER=1). Steps, each one line `ok`/`FAIL`:
1. interrupt set up; the mouse moves about a thousand times a second and keys are typed while a program that
   sleeps and wakes keeps core 0 between its main loop and programs; afterwards the console still answers and the
   interrupts announced the reports (one read just before its interrupt arrives is counted apart; up to 5 % may
   still count as missed, more on a busy host: the machine of the emulator sees an interrupt only when the host
   runs it, wirt.py);
2. `testfehler xhci`: the controller gives up, the kernel resets it, keyboard, mouse and stick are back;
3. the same again until the kernel stops trying (three restarts in ten minutes): taken off, no loop, still alive."""
import re
import sys
import tempfile
import time
import wirt
from qemu_konsole import PROMPT, Checks, Vm

IMG, STICK, LOG = sys.argv[1:4]
SECONDS = float(sys.argv[4]) if len(sys.argv) > 4 else 40
ENOUGH, ROUNDS = 100, 4


def usb(vm):
    text = vm.run("/bin/busybox ls /sys/bus/usb/devices") or ""
    return sorted(set(re.findall(r"\b1-\d+\b", text)))


check = Checks()


def counts(vm):
    m = re.search(r"xhci-irq=(\d+) (\d+) (\d+) (\d+)", vm.run("/bin/busybox cat /proc/ultar/geraet") or "")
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
    before, after, moved, rounds = counts(vm), None, 0, 0
    computer = wirt.Host(vm.p.pid)
    start = computer.times()
    # a busy host runs the guest seldom (88 deliveries in 40 s, 24.12.2026): the pointer moves on until there is enough
    # to judge, the share of missed reports stays what it is
    while before and rounds < ROUNDS and (not rounds or after and after[1] - before[1] <= ENOUGH):
        rounds += 1
        done, n = storm(vm)
        moved += n
        after = counts(vm) if done else None
    if check(f"the console answers after {moved} pointer movements in {rounds} x {SECONDS:.0f} s", after is not None):
        n, delivered, missed, early = (b - a for a, b in zip(before, after))
        most = computer.allows(delivered / 20, start)
        check("interrupts came and announced the reports", n > ENOUGH and delivered > ENOUGH and missed <= most,
              f"{n} interrupts, {delivered} deliveries, {early} shortly before theirs, {missed} missed (allowed: {most:.0f})")


def gives_up(vm):
    want = usb(vm)
    check("keyboard, mouse and stick are attached", len(want) == 3, " ".join(want))
    for turn in range(1, 5):
        start = len(vm.all)
        vm.run("testfehler xhci")
        word = rb"works again" if turn <= 3 else rb"too often: taken off"
        if not check(f"controller gave up ({turn}): " + ("set up again" if turn <= 3 else "taken off"),
                     vm.read(30, re.compile(word), start)):
            return
        vm.read(3)
        have = usb(vm)
        check(f"devices after it ({turn})", have == (want if turn <= 3 else []), " ".join(have) or "none")
        if turn <= 3:
            disks = vm.run("platten") or ""
            check(f"the stick is a disk again ({turn})", len(re.findall(r"^\d+: usb\S* .*?[1-9]", disks, re.M)) >= 1)
    check("the system goes on", (vm.run("/bin/busybox echo lebt") or "").count("lebt") == 2)


with tempfile.TemporaryDirectory(prefix="xhci-kern-") as folder:
    vm = Vm(IMG, folder, ["-device", "qemu-xhci,id=ux", "-device", "usb-kbd,bus=ux.0", "-device", "usb-mouse,bus=ux.0",
                          "-drive", f"file={STICK},if=none,id=s,format=raw", "-device", "usb-storage,bus=ux.0,drive=s"])
    try:
        if check("the kernel starts", vm.read(90, PROMPT, 0)):
            interrupt(vm)
            gives_up(vm)
        check("no kernel stop", not re.search(rb"kernel panic|PANIK|AUSNAHME", vm.all))
    finally:
        vm.end(LOG)
sys.exit(1 if check.failed else 0)
