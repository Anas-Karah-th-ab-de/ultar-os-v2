"""A kernel in QEMU for the gates that talk to the console and the QEMU monitor at the same time
(xhci-kern.py, platten-fehler.py): the serial console on a pipe, the monitor on a socket."""
import os
import re
import select
import socket
import subprocess
import time

# the prompt at the end; lines of the kernel may follow it (a message that came while it was printed)
PROMPT = re.compile(rb"ultar-kern:[^\n>]*> (?:\[[^\n]*\n)*$")


class Gone(Exception):
    """QEMU ended by itself: the guest restarted (-no-reboot: exit 0) or QEMU fell over (exit below 0: a signal)."""


class Vm:
    """QEMU with the serial console on a pipe and the monitor on a socket."""

    def __init__(self, img, work, devices, boot=("nvme,drive=b,serial=start",), machine="q35", iommu="intel-iommu,intremap=off,caching-mode=on"):
        code, own = "/usr/share/OVMF/OVMF_CODE_4M.fd", f"{work}/vars.fd"
        subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", own], check=True)
        # VT-d without interrupt remapping: the kernel's driver keeps the controller, and a bad address is a DMA fault
        args = ["qemu-system-x86_64", "-machine", machine, "-m", "1024", "-smp", os.environ.get("SMP", "4"), "-cpu", "max",
                "-display", "none", "-no-reboot", *(["-device", iommu] if iommu else []),
                "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={own}",
                "-drive", f"file={img},if=none,id=b,format=raw", "-device", *boot, *devices,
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

    def gone(self):
        """The error for a QEMU that ended by itself: how, and the last lines of its console."""
        self.read(2)
        try:
            code = self.p.wait(10)
        except subprocess.TimeoutExpired:
            code = "none, it still runs"
        last = "\n      ".join(self.all.decode("utf-8", "replace").replace("\r", "").strip().split("\n")[-25:])
        return Gone(f"QEMU ended by itself (exit {code}), its last lines:\n      {last}")

    def run(self, cmd, seconds=30):
        """One console command; its output, or None when the prompt did not come back."""
        start = len(self.all)
        try:
            self.p.stdin.write(cmd.encode() + b"\r")
            self.p.stdin.flush()
        except BrokenPipeError:
            raise self.gone() from None
        self.read(0.3)
        return self.all[start:].decode("utf-8", "replace") if self.read(seconds, PROMPT, start) else None

    def monitor(self, *cmds, answer=0.0):
        """Monitor commands; what the monitor said within `answer` seconds (0: does not wait for it)."""
        try:
            if self.mon is None:
                self.mon = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                self.mon.connect(self.mon_path)
            self.mon.sendall("".join(c + "\n" for c in cmds).encode())
        except ConnectionError:
            raise self.gone() from None
        said, end = b"", time.time() + answer
        while select.select([self.mon], [], [], max(0.0, end - time.time()))[0]:
            got = self.mon.recv(65536)
            if not got:
                break
            said += got
        return said.decode("utf-8", "replace")

    def end(self, log):
        """QEMU off, the console's whole text into the file `log`."""
        self.p.kill()
        self.p.wait()
        with open(log, "wb") as f:
            f.write(self.all)


class Checks:
    """One line per check, `failed` counts the bad ones."""

    def __init__(self):
        self.failed = 0

    def __call__(self, what, good, more=""):
        self.failed += not good
        print(f"{'ok  ' if good else 'FAIL'}  {what}{': ' + more if more else ''}", flush=True)
        return good
