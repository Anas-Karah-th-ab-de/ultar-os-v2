#!/usr/bin/env python3
"""Start-image signature in QEMU/OVMF (called by startbild-signatur.sh; docs/archiv/integration/boot-ab.md).

   startbild.py <work dir> <uverity-mk>     (work dir holds kernel.efi, loader-labor.efi, loader-release.efi)

Every start gets its own disk: ULTAR-EFI (loader, RESCUE.EFI), ULTAR-BOOTCTL (slot table), ultar-kernel-a/-b.
No system partition: each start is followed up to the kernel's first line about its slot (or the loader's
messages), then QEMU is stopped."""
import os, re, shutil, struct, subprocess, sys, time, zlib

W, MK = sys.argv[1], sys.argv[2]
DEV_KEY = "system/core/ultar-secure/keys/verity-dev.secret"
CODE, VARS0 = "/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"
KERNEL = os.path.join(W, "kernel.efi")
RESULTS = []


def check(name, ok, detail=""):
    RESULTS.append(ok)
    print(("ok    " if ok else "FAIL  ") + name + ("" if ok or not detail else f"  [{detail}]"), flush=True)


def sign(dst, role, key=DEV_KEY, version=7, cert=None):
    shutil.copy(KERNEL, dst)
    subprocess.run([MK, "kern-sign", "--image", dst, "--role", role, "--version", str(version), "--key", key]
                   + (["--cert", cert] if cert else []), check=True, stdout=subprocess.DEVNULL)
    return dst


def cert(name, root, sub, roles, first, last):
    """A certificate (UKC1) of `root` for the subkey `sub`: roles, versions first..=last."""
    out = os.path.join(W, name)
    subprocess.run([MK, "kern-cert", "--root", root, "--sub", sub, "--roles", roles, "--from", str(first),
                    "--until", str(last), "--out", out], check=True, stdout=subprocess.DEVNULL)
    return out


def chained(dst, role, sub, crt, version=7):
    """Signed by the subkey `sub` under the certificate `crt` (kern-sign --cert)."""
    return sign(dst, role, key=sub, version=version, cert=crt)


def changed(src, dst, at):
    b = bytearray(open(src, "rb").read())
    b[at] ^= 0x01
    open(dst, "wb").write(b)
    return dst


FLAGS = {"-": 0, "b": 1, "bs": 3}


def table(default="a", a="bs", b="-", trial=None, seq=1):
    t = bytearray(64)
    t[0:5] = b"USLT\x01"
    t[5] = "ab".index(default)
    t[6], t[7] = (("ab".index(trial[0]), trial[1]) if trial else (0xFF, 0))
    t[8], t[9] = FLAGS[a], FLAGS[b]
    t[10] = "ab".index(default)  # last started = the default: a regular start then writes nothing
    t[12:16] = struct.pack("<I", seq)
    t[60:64] = struct.pack("<I", zlib.crc32(bytes(t[:60])) & 0xFFFFFFFF)
    return bytes(t)


def decode(t):
    ok = t[:5] == b"USLT\x01" and zlib.crc32(t[:60]) & 0xFFFFFFFF == struct.unpack_from("<I", t, 60)[0]
    if not ok:
        return None
    return {"seq": struct.unpack_from("<I", t, 12)[0], "a": t[8], "b": t[9],
            "trial": None if t[6] == 0xFF else ("ab"[t[6]], t[7])}


def build(name, loader, ka, kb, tbl, rescue=None, extra=()):
    """A disk with the start chain; `extra`: further partitions as gptimg.py takes them (NAME:TYPE:FILE)."""
    d = os.path.join(W, name)
    os.makedirs(d, exist_ok=True)
    esp = os.path.join(d, "esp.fat")
    with open(esp, "wb") as f:
        f.truncate(16 << 20)
    subprocess.run(["mkfs.vfat", "-n", "ULTAR-EFI", esp], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["mmd", "-i", esp, "::/EFI", "::/EFI/BOOT", "::/EFI/ULTAR"], check=True)
    subprocess.run(["mcopy", "-i", esp, loader, "::/EFI/BOOT/BOOTX64.EFI"], check=True)
    if rescue:
        subprocess.run(["mcopy", "-i", esp, rescue, "::/EFI/ULTAR/RESCUE.EFI"], check=True)
    ctl = os.path.join(d, "bootctl.raw")
    b = bytearray(1 << 20)
    b[0:64] = tbl
    b[32768:32768 + 64] = tbl
    open(ctl, "wb").write(b)
    img = os.path.join(d, "disk.img")
    subprocess.run(["python3", "tools/kern-test/gptimg.py", img, f"ULTAR-EFI:esp:{esp}", f"ULTAR-BOOTCTL:raw:{ctl}",
                    f"ultar-kernel-a:raw:{ka}", f"ultar-kernel-b:raw:{kb}", *extra], check=True,
                   stdout=subprocess.DEVNULL)
    return img


def part(img, name):
    with open(img, "rb") as f:
        f.seek(512)
        h = f.read(512)
        f.seek(struct.unpack_from("<Q", h, 72)[0] * 512)
        ents = f.read(128 * 128)
    for i in range(128):
        e = ents[i * 128:(i + 1) * 128]
        if e[56:128].decode("utf-16-le").rstrip("\0") == name:
            first, last = struct.unpack_from("<QQ", e, 32)
            return first * 512, (last + 1 - first) * 512
    raise SystemExit(f"no partition {name}")


def tables(img):
    off, _ = part(img, "ULTAR-BOOTCTL")
    with open(img, "rb") as f:
        out = []
        for copy in (0, 32768):
            f.seek(off + copy)
            out.append(decode(f.read(64)))
    return out


def newest(img):
    valid = [t for t in tables(img) if t]
    return max(valid, key=lambda t: t["seq"]) if valid else None


def boot(img, until, timeout=300):
    """Starts the disk; returns the serial log once `until` (regex) matched, or at the timeout."""
    vars_ = os.path.join(os.path.dirname(img), "vars.fd")
    shutil.copy(VARS0, vars_)
    args = ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", os.environ.get("SMP", "2"), "-cpu", "max",
            "-display", "none", "-no-reboot", "-serial", "stdio", "-nic", "none",
            "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive", f"if=pflash,format=raw,file={vars_}",
            "-drive", f"file={img},if=none,id=d0,format=raw", "-device", "virtio-blk-pci,drive=d0"]
    p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    os.set_blocking(p.stdout.fileno(), False)
    log, end, pat = b"", time.time() + timeout, re.compile(until.encode())
    while time.time() < end:
        chunk = p.stdout.read(65536)
        if chunk:
            log += chunk
            if pat.search(log):
                break
        elif p.poll() is not None:
            break
        else:
            time.sleep(0.1)
    p.kill()
    p.wait()
    text = log.decode("utf-8", "replace")
    with open(os.path.join(os.path.dirname(img), "serial.log"), "w") as f:
        f.write(text)
    return text


def refused(log, what, reason):
    return f"{what} not started - signature not valid ({reason})" in log


def loader_us(log):
    m = re.search(r"\[boot\] slot [ab](?: \(trial\))?, loader (\d+) us", log)
    return int(m.group(1)) if m else None


def chain(lab, foreign):
    """7) + 8): the start chain (P3.4): root (development key) -> certificate -> subkey -> image."""
    sub = os.path.join(W, "sub.secret")
    open(sub, "w").write("5a" * 32 + "\n")
    good = chained(os.path.join(W, "k-chain.efi"), "kernel", sub, cert("c-good", DEV_KEY, sub, "kernel", 5, 9))
    rescue = chained(os.path.join(W, "r-chain.efi"), "rescue", sub, cert("c-resc", DEV_KEY, sub, "rescue", 7, 7))
    img = build("7-chain", lab, good, KERNEL, table())
    log = boot(img, r"\[boot\] slot a|no system slot can be started")
    check("kernel of a certified subkey (versions 5..9) starts", "[boot] slot a" in log, log[-400:])
    # A: the subkey's certificate ends at version 6, the image is version 7 (kern-sign refuses that, so the image is
    # signed under a certificate for 7..7 and given the one for 1..6); B: a certificate of a foreign root
    old = chained(os.path.join(W, "k-range.efi"), "kernel", sub, cert("c-7", DEV_KEY, sub, "kernel", 7, 7))
    b = bytearray(open(old, "rb").read())
    b[-256 + 56:-256 + 184] = open(cert("c-old", DEV_KEY, sub, "kernel", 1, 6), "rb").read()
    open(old, "wb").write(b)
    stranger = chained(os.path.join(W, "k-stranger.efi"), "kernel", sub, cert("c-foreign", foreign, sub, "kernel", 0, 99))
    img = build("8-chain-refused", lab, old, stranger, table(a="bs", b="bs"), rescue)
    log = boot(img, r"\[boot\] RETTUNGSMODUS|no system slot can be started")
    check("subkey outside its version range refused", refused(log, "kernel-a", "cert-range"), log[-400:])
    check("certificate of a foreign root refused", refused(log, "kernel-b", "unknown-root"), log[-400:])
    check("rescue image of a certified subkey starts", "[boot] RETTUNGSMODUS" in log, log[-400:])


def run():
    lab, rel = os.path.join(W, "loader-labor.efi"), os.path.join(W, "loader-release.efi")
    good = sign(os.path.join(W, "k-good.efi"), "kernel")
    rescue = sign(os.path.join(W, "rescue.efi"), "rescue")
    size = os.path.getsize(KERNEL)
    bad = changed(good, os.path.join(W, "k-changed.efi"), size // 2)
    foreign = os.path.join(W, "foreign.secret")
    open(foreign, "w").write("42" * 32 + "\n")
    alien = sign(os.path.join(W, "k-foreign.efi"), "kernel", key=foreign)
    times = []

    # 1) a signed kernel starts
    img = build("1-good", lab, good, KERNEL, table())
    log = boot(img, r"\[boot\] slot a")
    check("good kernel of slot A starts (laboratory loader)", "[boot] slot a" in log, log[-300:])
    check("laboratory loader says so at the start", "LABORATORY LOADER" in log)
    times.append(loader_us(log))

    # 2) changed kernel of the default slot: refused, the confirmed slot B starts, nothing written
    img = build("2-changed", lab, bad, good, table(a="bs", b="bs"))
    before = tables(img)
    log = boot(img, r"\[boot\] slot [ab]")
    check("changed kernel A refused with its reason", refused(log, "kernel-a", "image-changed"), log[-400:])
    check("the confirmed slot B starts instead", "[boot] slot b" in log and "[boot] slot a" not in log, log[-300:])
    check("the fallback wrote nothing to the slot table", tables(img) == before)
    times.append(loader_us(log))

    # 3) both slots refused (changed / foreign key): RESCUE.EFI starts, the kernel in rescue mode
    img = build("3-rescue", lab, bad, alien, table(a="bs", b="bs"), rescue)
    log = boot(img, r"\[boot\] RETTUNGSMODUS|no system slot can be started")
    check("kernel B with a foreign key refused", refused(log, "kernel-b", "unknown-root"), log[-400:])
    check("the loader starts the rescue image", "starting rescue mode" in log, log[-400:])
    check("the kernel runs in rescue mode", "[boot] RETTUNGSMODUS" in log and "[boot] slot" not in log, log[-400:])

    # 4) unsigned kernel, rescue image changed: nothing starts, the loader says why and returns to the firmware
    rbad = changed(rescue, os.path.join(W, "rescue-changed.efi"), size // 3)
    img = build("4-nothing", lab, KERNEL, KERNEL, table(a="bs", b="bs"), rbad)
    log = boot(img, r"no system slot can be started", timeout=240)
    check("unsigned kernel refused", refused(log, "kernel-a", "unsigned") and refused(log, "kernel-b", "unsigned"),
          log[-400:])
    check("changed rescue image refused", refused(log, "RESCUE.EFI", "image-changed"), log[-400:])
    check("no image started, the loader's message", "no system slot can be started" in log
          and "[boot]" not in log and "starting rescue mode" not in log, log[-400:])

    # 5) trial of B with a changed kernel: 3 attempts spent, A starts, B given up in the table
    img = build("5-trial", lab, good, bad, table(a="bs", b="b", trial=("b", 3)))
    log = boot(img, r"\[boot\] slot [ab]")
    check("changed trial kernel refused at each of its 3 attempts", log.count("kernel-b not started") == 3,
          f"{log.count('kernel-b not started')} refusals")
    check("then the old slot A starts", "[boot] slot a" in log, log[-300:])
    t = newest(img)
    check("trial given up in the slot table (B not bootable, no trial)", t is not None and t["b"] == 0
          and t["trial"] is None, str(t))

    # 6) the release loader trusts only the release key: images signed with the development key are refused
    img = build("6-release", rel, good, KERNEL, table(), rescue)
    log = boot(img, r"no system slot can be started|\[boot\]", timeout=240)
    check("release loader refuses a kernel signed with the development key",
          refused(log, "kernel-a", "unknown-root") and "[boot]" not in log, log[-400:])
    check("release loader refuses a rescue image signed with the development key",
          refused(log, "RESCUE.EFI", "unknown-root"), log[-400:])
    check("release loader prints no laboratory line", "LABORATORY LOADER" not in log)
    chain(lab, foreign)

    ms = [t / 1000 for t in times if t is not None]
    if ms:
        print(f"STARTBILD-MESSUNG: loader entry -> StartImage incl. reading and checking {size} bytes: "
              + ", ".join(f"{m:.0f} ms" for m in ms) + " (QEMU TCG)")
    n, bad_n = len(RESULTS), RESULTS.count(False)
    print(f"STARTBILD: ALLES OK ({n} checks)" if bad_n == 0 else f"STARTBILD: FEHLER ({bad_n} of {n} checks)")
    return 0 if bad_n == 0 else 1


if __name__ == "__main__":
    sys.exit(run())
