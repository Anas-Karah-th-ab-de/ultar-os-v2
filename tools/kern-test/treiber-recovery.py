#!/usr/bin/env python3
"""Faults of every driver class that runs as a process, and what is left afterwards (treiber-recovery.sh).
   treiber-recovery.py <esp.img> <work dir> [<class> ...]
One VM per class: a test kernel (ULTAR_TEST_FEHLER) whose console orders the faults at the device handle
(kernel/ultar-kern/src/svcdev/pci/einspeisen.rs), the driver of the class started from the console, and a second
driver process (virtio-rng) that must not notice any of it. Per fault: the fault, the device used meanwhile, the
driver ended (by itself, by the kernel or - when it recovered - by the test), started again, the device used.
At the end six more kills and restarts: memory, vectors, handles and processes as before.
Writes the table class x fault to <work dir>/tabelle.md. Environment: SMP, KEEP=1 (serial logs stay)."""
import os, re, select, subprocess, sys, time

IMG, WORK = sys.argv[1], sys.argv[2]
# ART=<fault,…>: only these faults (to look for one that shows now and then)
ALLE = ["toetet", "mitten", "haengt", "unsinn", "dma-weg", "domaene"]
FAULTS = [a for a in ALLE if a in os.environ.get("ART", ",".join(ALLE)).split(",")]
DISK = dict(use=[("platten probe 1", "PLATTEN-PROBE: ALLES OK", 40)], ready="/bin/plattenproz warte", readyok="PLATTENPROZ-WARTE: ALLES OK", disk=True)
NET = dict(use=[("ping 10.0.2.2", "Antwort von 10.0.2.2 in", 15)], ready="/bin/netzproz warte %s", readyok="NETZPROZ-WARTE: ALLES OK",
           once="ipfest 10.0.2.15/24 10.0.2.2")
# id: the device for the console; start: what follows `treiberprozess`; dev: QEMU's device (t: its disk image)
KLASSEN = {
    "virtio-blk": dict(DISK, id="1af4:1042", start="/bin/ultar-blocktreiber 1af4:1042", dev="-device virtio-blk-pci,drive=t,disable-legacy=on,iommu_platform=on"),
    "nvme": dict(DISK, id="1b36:0010", start="/bin/ultar-blocktreiber 1b36:0010 -- --nvme", dev="-device nvme,drive=t,serial=ultarzwei"),
    "ahci": dict(DISK, id="8086:2922", start="/bin/ultar-blocktreiber 8086:2922 -- --ahci", dev="-device ide-hd,drive=t,bus=ide.0"),
    "sdhci": dict(DISK, id="1b36:0007", start="/bin/ultar-blocktreiber 1b36:0007 -- --sdhci", dev="-device sdhci-pci -device sd-card,drive=t", ohne_dma=True),
    "ide": dict(DISK, id="8086:7010", start="/bin/ultar-blocktreiber 8086:7010 -- --ide", dev="-device piix3-ide,id=pide -device ide-hd,drive=t,bus=pide.0", ohne_dma=True),
    "xhci": dict(DISK, id="1b36:000d", start="/bin/ultar-usbtreiber 1b36:000d +eingabe", dev="-device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-storage,bus=xhci.0,drive=t"),
    "virtio-net": dict(NET, id="1af4:1041", start="/bin/ultar-netztreiber 1af4:1041 1af4:1000", dev="-device virtio-net-pci,netdev=n,disable-legacy=on,iommu_platform=on", arg=""),
    "e1000e": dict(NET, id="8086:10d3", start="/bin/ultar-netztreiber 8086:fffc -- --e1000", dev="-device e1000e,netdev=n", arg="8086:fffc"),
    "igb": dict(NET, id="8086:10c9", start="/bin/ultar-netztreiber 8086:fffb -- --igb", dev="-device igb,netdev=n", arg="8086:fffb"),
    "rtl8139": dict(NET, id="10ec:8139", start="/bin/ultar-netztreiber 10ec:8139 10ec:8138 -- --rtl8139", dev="-device rtl8139,netdev=n", arg="10ec:8139"),
    "vmxnet3": dict(NET, id="15ad:07b0", start="/bin/ultar-netztreiber 15ad:07b0 -- --vmxnet3", dev="-device vmxnet3,netdev=n", arg="15ad:07b0"),
    "hda": dict(id="8086:2668", start="/bin/ultar-tontreiber 8086:fffd", dev="-audiodev none,id=snd -device intel-hda -device hda-duplex,audiodev=snd",
                ready="/bin/tonproz warte", readyok="TONPROZ-WARTE: ALLES OK", use=[("/bin/pcmtest --output-only", "PCM: ALLES OK", 30)]),
}
# only with `alle` (the gate stays under 6 minutes): the code of igb is that of e1000e, a controller without DMA
# (sdhci, ide) has only the faults that need no buffer
MEHR = ("sdhci", "ide", "igb", "e1000e")
PROMPT = re.compile(rb"ultar-kern[^\n>]*> ")
BEAT = b"zufallsquelle: runde "
FREI = b"freigegeben: bus-master aus, meldungen aus"


class Vm:
    def __init__(self, name, k):
        self.name, self.log = name, b""
        esp, vars_ = f"{WORK}/{name}.img", f"{WORK}/{name}.fd"
        subprocess.run(["cp", IMG, esp], check=True)
        subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", vars_], check=True)
        open(f"{WORK}/{name}.schalter", "w").write(f"{k['id']} 1af4:1044\n")
        subprocess.run(["mcopy", "-o", "-i", esp, f"{WORK}/{name}.schalter", "::/ultar/treiberprozess"], check=True)
        disk = []
        if k.get("disk"):
            with open(f"{WORK}/{name}.platte", "wb") as f:
                f.truncate(64 << 20)
            disk = ["-drive", f"file={WORK}/{name}.platte,if=none,id=t,format=raw"]
        net = [] if k.get("arg") is not None else ["-device", "virtio-net-pci,netdev=n"]
        args = ["qemu-system-x86_64", "-machine", "q35,kernel-irqchip=split", "-m", "1024", "-smp", os.environ.get("SMP", "2"),
                "-cpu", "max,+smep,+smap", "-display", "none", "-no-reboot", "-monitor", "none",
                "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd", "-drive", f"if=pflash,format=raw,file={vars_}",
                "-device", "intel-iommu,intremap=on,eim=off,caching-mode=on",
                "-drive", f"file={esp},if=none,id=b,format=raw", "-device", "virtio-blk-pci,drive=b",
                "-netdev", "user,id=n", *net, *disk, *k["dev"].split(),
                "-device", "virtio-rng-pci,disable-legacy=on,iommu_platform=on", "-serial", "stdio"]
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.out = open(f"{WORK}/{name}.log", "wb")
        self.wait(PROMPT, 90)

    def wait(self, what, seconds, since=None):
        """Waits until `what` (bytes or pattern) stands in the log after position `since`; the text after it on."""
        at = len(self.log) if since is None else since
        pat = re.compile(re.escape(what)) if isinstance(what, bytes) else what
        end = time.time() + seconds
        while True:
            m = pat.search(self.log, at)
            if m:
                return m.end()
            left = end - time.time()
            if left <= 0:
                return None
            if select.select([self.p.stdout], [], [], min(left, 0.2))[0]:
                d = os.read(self.p.stdout.fileno(), 65536)
                if not d:
                    return None
                self.log += d
                self.out.write(d)
                self.out.flush()

    def run(self, cmd, seconds=20):
        """Types `cmd`; what the console printed until its next prompt."""
        at = len(self.log)
        self.p.stdin.write(cmd.encode() + b"\r")
        self.p.stdin.flush()
        self.wait(PROMPT, seconds, at)
        return self.log[at:].decode("utf-8", "replace")

    def close(self):
        self.p.kill()
        self.p.wait(timeout=30)
        self.out.close()


class Klasse:
    def __init__(self, name):
        self.name, self.k, self.bad, self.cells = name, KLASSEN[name], [], {}
        self.vm = Vm(name, self.k)

    def fail(self, what):
        self.bad.append(what)
        # for the log: what the kernel holds at this moment
        for cmd in ("netz", "zeige /proc/ultar/pci-griffe", "zeige /proc/ultar/iommu"):
            self.vm.run(cmd, 5)
        print(f"FAIL  {self.name}: {what}", flush=True)

    def start(self):
        self.vm.run(f"treiberprozess {self.k['start']}")
        ready = self.k["ready"] % self.k["arg"] if "%s" in self.k["ready"] else self.k["ready"]
        # (twice: a line of the other process may stand in the middle of the verdict)
        return any(self.k["readyok"] in self.vm.run(ready, 40) for _ in range(2))

    def use(self, tries=1):
        for _ in range(tries):
            if all(ok in self.vm.run(cmd, s) for cmd, ok, s in self.k["use"]):
                return True
        return False

    def beats(self):
        """Rounds of the second driver process seen so far."""
        return self.vm.log.count(BEAT)

    def fault(self, art):
        vm, at, beats, bad = self.vm, len(self.vm.log), self.beats(), len(self.bad)
        if "[testfehler]" not in vm.run(f"testfehler geraet {self.k['id']} {art}"):
            return self.fail(f"{art}: der kern nimmt die bestellung nicht an")
        meanwhile = self.use() if art != "toetet" else None
        # a driver sees that its device is broken only in use: used again and again until one of the two is clear
        end = time.time() + 30
        while not (gone := vm.wait(FREI, 1, at)) and time.time() < end:
            if art not in ("toetet", "mitten") and self.use():
                gone = vm.wait(FREI, 1, at)
                break
        seen = vm.log[at:].decode("utf-8", "replace")
        if art == "haengt" and "haengt (" not in seen:
            self.fail(f"{art}: der kern hat den haengenden treiber nicht beendet")
        if art == "domaene" and not (vm.wait(b"falsche domaene (fremde tabelle) - eintrag wiederhergestellt", 5, at) and gone):
            self.fail(f"{art}: der kern hat die falsche domaene nicht gefunden")
        if gone:
            how = "Kern beendet" if " haengt (" in seen or "wird beendet" in seen else "Treiber bricht ab" if art in ("unsinn", "dma-weg") else "beendet"
        elif self.use():
            how = "arbeitet weiter"
        else:
            how = "steht"
            self.fail(f"{art}: der treiber laeuft, das geraet arbeitet nicht (waehrenddessen {'ok' if meanwhile else 'fehler'})")
        if not gone:
            vm.run(f"testfehler geraet {self.k['id']} toetet")
            if not vm.wait(FREI, 15, at):
                self.fail(f"{art}: das geraet wird nicht frei")
        if not self.start():
            return self.fail(f"{art}: der neu gestartete treiber wird nicht bereit")
        if not self.use(tries=2):
            return self.fail(f"{art}: das geraet arbeitet nach dem neustart nicht")
        vm.wait(BEAT, 5)
        if self.beats() <= beats:
            self.fail(f"{art}: der zweite treiberprozess steht")
        if art == "dma-weg":
            text = vm.log[at:].decode("utf-8", "replace")
            faults = len(re.findall(r"\[iommu\] fault \d+: device", text))
            how += f", {faults} DMA-Fehler im Protokoll" + (" (Sturm)" if "fault storm" in text else "")
            if not faults:
                self.fail(f"{art}: die iommu hat keinen fehler gemeldet")
        if len(self.bad) > bad:
            return None
        self.cells[art] = how
        print(f"ok    {self.name}: {art} -> {how}, danach neu gebunden und benutzt", flush=True)

    def stand(self):
        """The kernel's line, once two in a row agree in what is counted (an ended program may still be cleared away)."""
        last = None
        for _ in range(8):
            text = self.vm.run("testfehler stand")
            m = re.search(r"stand: frei (\d+) KiB, vektoren (\d+), griffe (\d+), prozesse (\d+), fehlfreigaben (\d+)", text)
            now = tuple(map(int, m.groups())) if m else (0, -1, -1, -1, -1)
            if last and now[1:] == last[1:]:
                break
            last = now
            time.sleep(0.3)
        print(f"      {self.name}: frei {now[0]} KiB, vektoren {now[1]}, griffe {now[2]}, prozesse {now[3]}, fehlfreigaben {now[4]}", flush=True)
        return now

    def cycle(self):
        at = len(self.vm.log)
        self.vm.run(f"testfehler geraet {self.k['id']} toetet")
        return bool(self.vm.wait(FREI, 15, at)) and self.start()

    def leaks(self, runs=6):
        if not self.cycle():
            return self.fail("absturzschleife: neustart scheitert")
        a = self.stand()
        for i in range(runs):
            if not self.cycle():
                return self.fail(f"absturzschleife: neustart {i + 1} scheitert")
        b = self.stand()
        if not self.use(tries=2):
            self.fail("absturzschleife: das geraet arbeitet danach nicht")
        lost = a[0] - b[0]
        # fixed objects must be the same; memory may move by what caches hold, not by a driver's buffers per run
        if a[1:] != b[1:] or lost > LEAK_KIB * runs:
            return self.fail(f"absturzschleife: {runs} neustarts, vorher {a}, nachher {b}")
        self.cells["schleife"] = f"{runs} Neustarts, {lost:+d} KiB"
        print(f"ok    {self.name}: {runs} abstuerze und neustarts ohne leck ({lost:+d} KiB)", flush=True)

    def lauf(self):
        self.vm.run("treiberprozess /bin/ultar-zufallsquelle 1af4:1044 -- --runden 0 --pause-ms 300")
        if not self.start():
            self.fail("der treiber wird nicht bereit")
        else:
            if self.k.get("once"):
                self.vm.run(self.k["once"])
            if not self.use(tries=2):
                self.fail("das geraet arbeitet vor den fehlern nicht")
            else:
                for art in FAULTS:
                    # a controller driven without DMA has no buffer to break
                    if self.k.get("ohne_dma") and art in ("unsinn", "dma-weg"):
                        self.cells[art] = "– (kein DMA)"
                        continue
                    self.fault(art)
                self.leaks()
        text = self.vm.log.decode("utf-8", "replace")
        if re.search(r"kernel panic|PANIK|\[panik\]", text, re.I):
            self.fail("kernstopp")
        if text.count("zufallsquelle: runde 1:") != 1:
            self.fail(f"der zweite treiberprozess hat neu angefangen (x{text.count('zufallsquelle: runde 1:')})")
        self.vm.close()
        for end in ("img", "fd", "platte", "schalter"):
            if os.path.exists(f"{WORK}/{self.name}.{end}"):
                os.remove(f"{WORK}/{self.name}.{end}")
        return not self.bad


# pages the page tables and caches may take per restart (KiB); a driver holds from 200 KiB (disk) to 2 MiB
LEAK_KIB = 32

if __name__ == "__main__":
    names = sys.argv[3:] or [k for k in KLASSEN if k not in MEHR]
    if names == ["alle"]:
        names = list(KLASSEN)
    rows, good = [], True
    for name in names:
        t = time.time()
        k = Klasse(name)
        good &= k.lauf()
        rows.append(f"| {name} | " + " | ".join(k.cells.get(a, "FEHLER") for a in FAULTS + ["schleife"]) + " |")
        print(f"      {name}: {time.time() - t:.0f} s", flush=True)
    with open(f"{WORK}/tabelle.md", "w") as f:
        f.write("| Treiber | " + " | ".join(FAULTS + ["schleife"]) + " |\n|" + "---|" * (len(FAULTS) + 2) + "\n" + "\n".join(rows) + "\n")
    sys.exit(0 if good else 1)
