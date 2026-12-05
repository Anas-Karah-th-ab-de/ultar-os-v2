#!/usr/bin/env python3
"""Ultar OS (Ultar-Kern, ohne Linux) unter WSL installieren und starten – Bildschirm über X11 (VcXsrv/Xming/WSLg).

   scripts/wsl-x11.py bauen                  Installationsabbild mit dem grafischen Installer bauen
                                             (tools/vm/make-vmware.sh, INSTALLER_IMG=1)
   scripts/wsl-x11.py installieren [--neu]   Medium starten und im X11-Fenster mit der Oberfläche auf die Platte
                                             der VM installieren (der Kern selbst hat keinen Installer mehr)
   scripts/wsl-x11.py start                  installiertes System starten
   scripts/wsl-x11.py geraete                Kern ohne Fenster starten, Geräte/Treiber/Werkstatt ausgeben
   scripts/wsl-x11.py foto [datei.png]       Bildschirmfoto der laufenden VM (über den QEMU-Monitor)

Die Maschine („WSL-Rechner“) – jedes Gerät hat einen Treiber im Ultar-Kern:
   q35 (Brücken: bruecke) · NVMe-Platte (nvme) · Installationsmedium virtio-blk · Bochs-Grafik (gen-bochs-vga)
   Intel e1000e (gen-intel-eth) · xHCI (gen-xhci) · HD-Audio (gen-hda) · SMBus (gen-smbus) · AHCI (gen-ahci)
   virtio-rng · PS/2-Tastatur · vmmouse (absolute Maus)

Umgebung: ULTAR_VM=~/ultar-wsl-vm  X11=127.0.0.1:0  RES=1280x800  MEM=4096  SMP=4  PLATTE_GB=16  SPRACHE=ar|de|en
KVM wird benutzt, wenn /dev/kvm beschreibbar ist (sudo usermod -aG kvm $USER; danach WSL neu starten), sonst TCG."""
import os, select, shutil, signal, subprocess, sys, time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VM = os.path.expanduser(os.environ.get("ULTAR_VM", "~/ultar-wsl-vm"))
MEDIUM = f"{VM}/ultar-install.img"
PLATTE = f"{VM}/ultar.img"
CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"


def x11():
    """X-Server suchen: X11=… (ausdrücklich), dann VcXsrv/Xming auf der Windows-Seite (gespiegeltes Netz: 127.0.0.1,
    sonst Wirt), dann DISPLAY, zuletzt WSLg (:0)."""
    kandidaten = [os.environ.get("X11"), "127.0.0.1:0"]
    try:
        for z in subprocess.run(["ip", "route", "show", "default"], capture_output=True, text=True).stdout.splitlines():
            kandidaten.append(z.split()[2] + ":0")
        for z in open("/etc/resolv.conf"):
            if z.startswith("nameserver"):
                kandidaten.append(z.split()[1] + ":0")
    except OSError:
        pass
    kandidaten += [os.environ.get("DISPLAY"), ":0"]
    for d in dict.fromkeys(k for k in kandidaten if k):
        try:
            if subprocess.run(["xdpyinfo", "-display", d], capture_output=True, timeout=4).returncode == 0:
                return d
        except (OSError, subprocess.TimeoutExpired):
            continue
    sys.exit("Kein X-Server erreichbar. VcXsrv starten (Zugriffskontrolle aus / „Disable access control“) oder DISPLAY setzen.")


def qemu(platten, fenster=True, titel="Ultar OS", extra=()):
    os.makedirs(VM, exist_ok=True)
    vars_ = f"{VM}/ovmf-vars-{'-'.join(os.path.basename(p) for p, _ in platten)}.fd"
    if not os.path.exists(vars_):
        shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", vars_)
    kvm = os.access("/dev/kvm", os.W_OK)
    w, h = os.environ.get("RES", "1280x800").split("x")
    a = ["qemu-system-x86_64", "-name", titel, "-machine", "q35,vmport=on", "-accel", "kvm" if kvm else "tcg,thread=multi",
         "-cpu", "host" if kvm else "max", "-m", os.environ.get("MEM", "4096"), "-smp", os.environ.get("SMP", "4"),
         "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive", f"if=pflash,format=raw,file={vars_}",
         "-device", f"VGA,xres={w},yres={h},vgamem_mb=32", "-netdev", "user,id=n", "-device", "e1000e,netdev=n",
         "-device", "qemu-xhci,id=usb", "-device", "virtio-rng-pci", "-serial", "stdio"]
    for i, (datei, geraet) in enumerate(platten):
        a += ["-drive", f"file={datei},if=none,id=d{i},format=raw", "-device", f"{geraet},drive=d{i}" + (",serial=ultar" if geraet == "nvme" else "")]
    env = dict(os.environ)
    if fenster:
        env["DISPLAY"] = x11()
        # GTK nähme sonst WSLg (Wayland), sobald WAYLAND_DISPLAY gesetzt ist – das Fenster soll auf den X-Server
        env["GDK_BACKEND"] = "x11"
        env.pop("WAYLAND_DISPLAY", None)
        print(f"[wsl-x11] Bildschirm: X11 {env['DISPLAY']} · {'KVM' if kvm else 'TCG (ohne KVM)'}", flush=True)
        a += ["-display", "gtk,zoom-to-fit=off", "-monitor", f"unix:{VM}/monitor.sock,server,nowait"]
        puls = "/mnt/wslg/PulseServer"
        ton = f"pa,id=a,server=unix:{puls}" if os.path.exists(puls) else "none,id=a"
    else:
        a += ["-display", "none"]
        ton = "none,id=a"
    a += ["-audiodev", ton, "-device", "ich9-intel-hda", "-device", "hda-duplex,audiodev=a"]
    return a + list(extra), env


class Seriell:
    """QEMU mit serieller Konsole als Rohr: mitlesen, auf Text warten, Tasten senden."""

    def __init__(self, args, env):
        self.p = subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.buf = b""

    def lies(self, muster, t):
        ende = time.time() + t
        while time.time() < ende:
            if muster and muster.encode() in self.buf:
                return True
            if select.select([self.p.stdout], [], [], 0.2)[0]:
                d = os.read(self.p.stdout.fileno(), 65536)
                if not d:
                    return False
                self.buf += d
                sys.stdout.write(d.decode("utf-8", "replace"))
                sys.stdout.flush()
        return bool(muster) and muster.encode() in self.buf

    def sende(self, s, pause=1.5):
        self.p.stdin.write(s.encode())
        self.p.stdin.flush()
        self.lies(None, pause)

    def ende(self):
        self.p.send_signal(signal.SIGTERM)
        try:
            self.p.wait(10)
        except subprocess.TimeoutExpired:
            self.p.kill()


def bauen():
    """Installationsabbild mit dem grafischen Installer (ultar-installer-ui) bauen: tools/vm/make-vmware.sh, INSTALLER_IMG=1."""
    sprache = os.environ.get("SPRACHE", "ar")
    env = dict(os.environ, INSTALLER_IMG="1", CHECK="0", LANG_CODE=sprache if sprache in ("ar", "de", "en") else "ar")
    os.makedirs(VM, exist_ok=True)
    subprocess.run(["bash", "tools/vm/make-vmware.sh"], cwd=REPO, env=env, check=True)
    shutil.copy(f"{REPO}/out/vmware/UltarOS-v2-installer.img", MEDIUM)


def installieren():
    """Das Medium starten: die Installation läuft mit der Oberfläche im X11-Fenster (der Kern hat keinen Installer mehr)."""
    if "--auto" in sys.argv:
        sys.exit("--auto gibt es nicht mehr: installiert wird mit der Oberfläche (ultar-installer-ui). "
                 "Ohne Bedienung prüft tools/kern-test/installer-e2e.sh die Installation von A bis Z.")
    if not os.path.exists(MEDIUM):
        bauen()
    if os.path.exists(PLATTE) and "--neu" not in sys.argv and os.path.getsize(PLATTE) > 0 and platte_belegt():
        sys.exit(f"{PLATTE} enthält schon ein System. Neu installieren: scripts/wsl-x11.py installieren --neu")
    with open(PLATTE, "wb") as f:
        f.truncate(int(os.environ.get("PLATTE_GB", "16")) << 30)
    args, env = qemu([(MEDIUM, "virtio-blk-pci"), (PLATTE, "nvme")], titel="Ultar OS – Installation", extra=["-no-reboot"])
    print("[wsl-x11] Installation im X11-Fenster bedienen (Maus/Tastatur). Nach „Neustart“ endet die VM, dann: scripts/wsl-x11.py start")
    return subprocess.run(args, env=env).returncode


def platte_belegt():
    with open(PLATTE, "rb") as f:
        f.seek(512)
        return f.read(8) == b"EFI PART"


def start():
    if not os.path.exists(PLATTE) or not platte_belegt():
        sys.exit("Noch nicht installiert: scripts/wsl-x11.py installieren")
    args, env = qemu([(PLATTE, "nvme")])
    if not sys.stdin.isatty():
        # ohne Terminal (Start per Verknüpfung): serielle Konsole in eine Datei
        i = args.index("-serial")
        args[i + 1] = f"file:{VM}/seriell.log"
    return subprocess.run(args, env=env).returncode


def geraete():
    ziel = f"{REPO}/out/ultar-kern-esp.img"   # nur der Kern (Konsole), nicht das installierte System mit Oberfläche
    if not os.path.exists(ziel):
        subprocess.run(["scripts/build-kern.sh"], cwd=REPO, env=dict(os.environ, IMG="1"), check=True)
    args, env = qemu([(ziel, "nvme")], fenster=False, extra=["-snapshot", "-no-reboot"])
    q = Seriell(args, env)
    q.lies("bereit nach", 120) or q.lies("ready after", 1)
    q.lies(None, float(os.environ.get("WARTE", "3")))
    q.buf = b""
    for befehl in ("geraete", "treiber", "werkstatt"):
        q.sende(befehl + "\r", 2)
    q.ende()
    return 0 if b"alle Ger" in q.buf or b"all devices" in q.buf else 1


if __name__ == "__main__":
    befehl = sys.argv[1] if len(sys.argv) > 1 else ""
    if befehl == "bauen":
        bauen()
    elif befehl == "installieren":
        sys.exit(installieren())
    elif befehl == "start":
        sys.exit(start())
    elif befehl == "geraete":
        sys.exit(geraete())
    elif befehl == "foto":
        ziel = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else f"{VM}/foto.png")
        import socket
        s = socket.socket(socket.AF_UNIX)
        s.connect(f"{VM}/monitor.sock")
        time.sleep(0.3)
        s.recv(4096)
        s.send(f"screendump {VM}/foto.ppm\n".encode())
        time.sleep(1.5)
        s.close()
        from PIL import Image
        Image.open(f"{VM}/foto.ppm").save(ziel)
        print(ziel)
    else:
        print(__doc__)
