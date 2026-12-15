#!/usr/bin/env python3
"""The data key sealed in the TPM (VS-1) through the real start chain: OVMF + swtpm + laboratory loader + kernel
(called by seal-e2e.sh; docs/integration/installer-boot.md, "Sealed data key").

   seal-e2e.py <work dir> <uverity-mk>     (work dir holds kernel.efi, loader-labor.efi, loader-release.efi)

One disk, one swtpm state and one variable store across all starts, as on a device:
 1. the installer's enrolment record on ULTAR-BOOTCTL: the loader seals the key, clears the record, the kernel
    opens the LUKS2 data partition with the key (no passphrase);
 2. next start: the loader asks for the PIN on the console - a wrong PIN is refused, the right one opens /data;
 3. another EFI program as BOOTX64.EFI (here the release loader: same disk, other binary = other PCR 4, as a live
    stick's boot loader): the TPM gives nothing out, no PIN is even asked, /data stays locked;
 4. the TPM read by tpm2-tools as another operating system would (right PIN, PCRs of that start): refused;
 5. the genuine loader again, PIN prompt left with Escape: /data stays locked (waits for the recovery key);
 6. a weakening switch on the start partition (SA-3 N-02): no PIN asked, /data waits for the recovery key; the
    same for the switch in a padded, longer file; the
    switch removed (and the TPM's lockout from the killed starts cleared), the PIN opens /data again.
The disk never holds the probe text in plain form."""
import os, re, shutil, struct, subprocess, sys, time, zlib

import startbild as sb  # same argv: work dir and uverity-mk

W, MK = sys.argv[1], sys.argv[2]
check = sb.check
CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"
PIN = b"482915"
# QEMU without KVM unless SEAL_KVM=1, as in secureboot.py (SB_ENV): ci.sh puts a wrapper in front of QEMU that
# adds KVM; on .68 the firmware then often found no TPM (TCG2 submit failed, "0x00000000", no PIN asked) - in
# 1 of 2 standalone runs with the wrapper and in two ci.sh runs, never under pure emulation (as in GitHub's CI)
SEAL_ENV = dict(os.environ, ULTAR_KVM=os.environ.get("SEAL_KVM", "0"))
PROBE = b"ultar seal probe - nur mit dem TPM lesbar"
OPENED = r"\[crypt\] ultar-data opened with the key sealed in the TPM"
WAITS = r"\[crypt\] ultar-data is encrypted \(LUKS2\): /data waits"


def data_partition():
    """LUKS2 (cryptsetup, known master key, data at 16 MiB) with an ext4 holding PROBE."""
    key = os.urandom(64)
    open(os.path.join(W, "vk"), "wb").write(key)
    tree = os.path.join(W, "tree")
    os.makedirs(tree, exist_ok=True)
    open(os.path.join(tree, "probe.txt"), "wb").write(PROBE + b"\n")
    plain = os.path.join(W, "plain.ext4")
    subprocess.run(["mke2fs", "-q", "-t", "ext4", "-d", tree, plain, "32M"], check=True)
    luks = os.path.join(W, "luks.img")
    with open(luks, "wb") as f:
        f.truncate(64 << 20)
    subprocess.run(["cryptsetup", "luksFormat", "--batch-mode", "--type", "luks2", "--cipher", "aes-xts-plain64",
                    "--key-size", "512", "--sector-size", "512", "--pbkdf", "argon2id", "--pbkdf-memory", "1024",
                    "--pbkdf-force-iterations", "4", "--volume-key-file", os.path.join(W, "vk"), "--key-file=-",
                    luks], input=b"wiederherstellung-test", check=True)
    # write the ext4 through the cipher with the known key (no dm-crypt needed: Python's cryptography or openssl)
    data = open(plain, "rb").read()
    enc = subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "xts-enc.py"),
                          os.path.join(W, "vk")], input=data, capture_output=True, check=True).stdout
    with open(luks, "r+b") as f:
        f.seek(16 << 20)
        f.write(enc)
    return luks, key


def enrol_record(pin, offset, key):
    b = bytearray(512)
    b[0:8] = b"USEAL\x00\x00\x01"
    b[8] = len(pin)
    b[9:9 + len(pin)] = pin
    b[25:33] = struct.pack("<Q", offset)
    b[33:97] = key
    b[97:101] = struct.pack("<I", zlib.crc32(bytes(b[:97])) & 0xFFFFFFFF)
    return bytes(b)


def swtpm(st):
    sock = os.path.join(st, "sock")
    if os.path.exists(sock):
        os.unlink(sock)
    sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--ctrl",
                           f"type=unixio,path={sock}", "--flags", "startup-clear", "--terminate"],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(300):
        if os.path.exists(sock):
            break
        time.sleep(0.1)
    return sw, sock


def da_reset(st):
    """TPM2_DictionaryAttackLockReset with the (empty) lockout authorization on the swtpm state `st`, as the
    machine's owner would after a lockout. Needed because every start here ends with QEMU killed: the TPM sees
    a non-orderly shutdown after the PIN was used and counts it as a dictionary-attack strike at the next
    start (TPM 2.0 Part 1, "Dictionary attack protection"); the Ultar kernel sends no TPM2_Shutdown yet
    (docs/OFFEN-PLAN.md 7.25), so after start 1, 2 and the wrong PIN of step 2 the TPM is locked out.
    Returns the response code (0: reset)."""
    import socket
    port = 2521 + os.getpid() % 1000 * 2
    sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--flags",
                           "not-need-init,startup-clear", "--server", f"type=tcp,port={port}",
                           "--ctrl", f"type=tcp,port={port + 1}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(50):
            try:
                c = socket.create_connection(("127.0.0.1", port), timeout=5)
                break
            except OSError:
                time.sleep(0.1)
        else:
            return -1
        # TPM_ST_SESSIONS, size, TPM_CC_DictionaryAttackLockReset, TPM_RH_LOCKOUT, password session (empty)
        auth = struct.pack(">IHBH", 0x4000_0009, 0, 0, 0)
        body = struct.pack(">II", 0x139, 0x4000_000A) + struct.pack(">I", len(auth)) + auth
        c.sendall(struct.pack(">HI", 0x8002, 6 + len(body)) + body)
        answer = c.recv(64)
        c.close()
        return struct.unpack(">I", answer[6:10])[0] if len(answer) >= 10 else -1
    finally:
        sw.kill()
        sw.wait()


def start(img, vars_, st, until, keys=(), timeout=240):
    """One start with the swtpm on `st`; `keys`: (pattern, bytes) typed on the serial console when the pattern
    appears. Returns the serial log."""
    sw, sock = swtpm(st)
    args = ["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", "2", "-cpu", "max", "-display", "none",
            "-no-reboot", "-serial", "stdio", "-nic", "none",
            "-drive", f"if=pflash,format=raw,readonly=on,file={CODE}", "-drive", f"if=pflash,format=raw,file={vars_}",
            "-drive", f"file={img},if=none,id=d0,format=raw", "-device", "virtio-blk-pci,drive=d0",
            "-chardev", f"socket,id=chrtpm,path={sock}", "-tpmdev", "emulator,id=tpm0,chardev=chrtpm",
            "-device", "tpm-tis,tpmdev=tpm0"]
    p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=SEAL_ENV)
    os.set_blocking(p.stdout.fileno(), False)
    log, end, todo, pos = b"", time.time() + timeout, list(keys), 0
    pat = re.compile(until.encode())
    while time.time() < end:
        chunk = p.stdout.read(65536)
        if chunk:
            log += chunk
            if todo and re.search(todo[0][0].encode(), log[pos:]):
                time.sleep(0.3)
                for ch in todo[0][1]:
                    p.stdin.write(bytes([ch]))
                    p.stdin.flush()
                    time.sleep(0.05)
                todo.pop(0)
                pos = len(log)
            if pat.search(log):
                time.sleep(1)
                log += p.stdout.read(65536) or b""
                break
        elif p.poll() is not None:
            break
        else:
            time.sleep(0.1)
    p.kill()
    p.wait()
    sw.kill()
    sw.wait()
    text = re.sub(r"\x1b\[[0-9;?=]*[A-Za-z]", "", log.decode("utf-8", "replace"))
    return text


def set_loader(img, loader):
    off, _ = sb.part(img, "ULTAR-EFI")
    subprocess.run(["mcopy", "-o", "-i", f"{img}@@{off}", loader, "::/EFI/BOOT/BOOTX64.EFI"], check=True)


def tpm2_read_as_other_os(st):
    """tpm2-tools on the swtpm state, as a live system would ask: right PIN, its own PCRs."""
    if not shutil.which("tpm2_nvread"):
        print("skip  tpm2-tools missing (tpm2_nvread)")
        return None
    port = 2321 + os.getpid() % 1000 * 2
    sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--flags",
                           "not-need-init,startup-clear", "--server", f"type=tcp,port={port}",
                           "--ctrl", f"type=tcp,port={port + 1}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    env = dict(os.environ, TPM2TOOLS_TCTI=f"swtpm:host=127.0.0.1,port={port}")
    try:
        a = subprocess.run(["tpm2_nvread", "0x0180554E", "-C", "0x0180554E", "-P", PIN.decode(), "-s", "72"],
                           env=env, capture_output=True)
        b = subprocess.run(["tpm2_nvread", "0x0180554E", "-C", "o", "-s", "72"], env=env, capture_output=True)
        pub = subprocess.run(["tpm2_nvreadpublic", "0x0180554E"], env=env, capture_output=True, text=True)
    finally:
        sw.kill()
        sw.wait()
    return a, b, pub


def run():
    if not shutil.which("swtpm"):
        print("SEAL-E2E: FEHLER (swtpm missing)")
        sys.exit(1)
    lab = os.path.join(W, "loader-labor.efi")
    rel = os.path.join(W, "loader-release.efi")
    ka = sb.sign(os.path.join(W, "ka.efi"), "kernel")
    luks, key = data_partition()
    img = sb.build("seal", lab, ka, ka, sb.table(), extra=(f"ultar-data:linux:{luks}",))
    ctl, _ = sb.part(img, "ULTAR-BOOTCTL")
    with open(img, "r+b") as f:
        f.seek(ctl + (160 << 10))
        f.write(enrol_record(PIN, 16 << 20, key))
    vars_ = shutil.copy(sb.VARS0, os.path.join(W, "vars.fd"))
    st = os.path.join(W, "tpm")
    os.makedirs(st, exist_ok=True)
    disk = open(img, "rb").read()
    check("disk: the probe text is not on the disk in plain form", PROBE not in disk)

    # 1) enrolment
    log = start(img, vars_, st, OPENED + "|" + WAITS)
    check("1 enrolment: the loader sealed the key in the TPM", "data key sealed in the TPM" in log, log[-600:])
    check("1 enrolment: the kernel opened ultar-data with it, no passphrase", re.search(OPENED, log) is not None,
          log[-600:])
    check("1 enrolment: /data mounted from the decrypted partition", "ultar-data-crypt as /data" in log, log[-400:])
    with open(img, "rb") as f:
        f.seek(ctl + (160 << 10))
        rec = f.read(512)
    check("1 enrolment: the record on ULTAR-BOOTCTL is zeros afterwards", rec == bytes(512), rec[:16].hex())
    disk = open(img, "rb").read()
    check("1 enrolment: the master key is nowhere on the disk", key not in disk and key[:32] not in disk)

    # 2) PIN: wrong, then right
    log = start(img, vars_, st, OPENED + "|" + WAITS, keys=[("PIN: ", b"000000\r"), ("wrong PIN", b"" + PIN + b"\r")])
    check("2 PIN: the loader asked for the PIN", "Ultar – PIN:" in log or "Ultar - PIN:" in log, log[-600:])
    check("2 PIN: a wrong PIN is refused (2 tries left)", "wrong PIN (2 left)" in log, log[-600:])
    check("2 PIN: the right PIN opens /data", re.search(OPENED, log) is not None, log[-600:])

    # 3) another EFI program first in the chain (other PCR 4): nothing comes out of the TPM
    set_loader(img, rel)
    log = start(img, vars_, st, r"start chain changed|PIN: |" + WAITS + "|" + OPENED + "|not started", timeout=180)
    check("3 other boot program: the TPM refuses (start chain changed), no PIN asked",
          "start chain changed" in log and "PIN:" not in log, log[-600:])
    check("3 other boot program: /data not opened", re.search(OPENED, log) is None)

    # 4) another operating system asks the TPM with the right PIN
    r = tpm2_read_as_other_os(st)
    if r:
        a, b, pub = r
        check("4 other OS: tpm2_nvread with the right PIN is refused", a.returncode != 0,
              (a.stdout + a.stderr)[-300:])
        check("4 other OS: tpm2_nvread with owner authorization is refused", b.returncode != 0,
              (b.stdout + b.stderr)[-300:])
        check("4 other OS: the index is policyread/policywrite/read_stclear, no ownerread/authread",
              all(w in pub.stdout for w in ("policyread", "policywrite", "read_stclear"))
              and "ownerread" not in pub.stdout and "authread" not in pub.stdout, pub.stdout[-400:])

    # 5) the genuine loader, PIN prompt left with Escape: locked, waits for the recovery key
    set_loader(img, lab)
    log = start(img, vars_, st, WAITS + "|" + OPENED, keys=[("PIN: ", b"\x1b")])
    check("5 Escape at the PIN: /data stays locked (recovery key)", re.search(WAITS, log) is not None
          and re.search(OPENED, log) is None, log[-600:])

    # 6) SA-3 N-02: a switch on the start partition that weakens the kernel (no VT-d needed for
    # drivers) – the key stays sealed, no PIN is asked, the recovery key is needed; without the file
    # the PIN opens /data again
    off, _ = sb.part(img, "ULTAR-EFI")
    sw = os.path.join(W, "dma-schutz")
    with open(sw, "w") as f:
        f.write("ohne-vtd-erlauben\n")
    subprocess.run(["mmd", "-D", "s", "-i", f"{img}@@{off}", "::/ultar"], capture_output=True)
    subprocess.run(["mcopy", "-o", "-i", f"{img}@@{off}", sw, "::/ultar/dma-schutz"], check=True)
    log = start(img, vars_, st, r"PIN: |" + WAITS + "|" + OPENED, timeout=180)
    check("6 weakening switch on the start partition: no PIN asked, the key stays sealed",
          "weakens the protection" in log and "PIN:" not in log, log[-600:])
    check("6 weakening switch: /data not opened (recovery key)", re.search(OPENED, log) is None, log[-600:])
    # the same switch in a file longer than the loader's limit: the kernel reads only its beginning
    # and would still take it, so the loader must (it once skipped such a file as unreadable)
    with open(sw, "w") as f:
        f.write("ohne-vtd-erlauben\n" + "\n" * 400)
    subprocess.run(["mcopy", "-o", "-i", f"{img}@@{off}", sw, "::/ultar/dma-schutz"], check=True)
    log = start(img, vars_, st, r"PIN: |" + WAITS + "|" + OPENED, timeout=180)
    check("6 the switch in a padded file (418 bytes): no PIN asked, the key stays sealed",
          "weakens the protection" in log and "PIN:" not in log, log[-600:])
    subprocess.run(["mdel", "-i", f"{img}@@{off}", "::/ultar/dma-schutz"], check=True)
    # the starts above left the TPM locked out (killed QEMU = non-orderly shutdown, see da_reset)
    check("6 lockout of the killed starts cleared (lockout authorization)", da_reset(st) == 0)
    log = start(img, vars_, st, OPENED + "|" + WAITS, keys=[("PIN: ", b"" + PIN + b"\r")])
    check("6 switch removed: the PIN opens /data again", re.search(OPENED, log) is not None, log[-600:])

    n, bad = len(sb.RESULTS), sb.RESULTS.count(False)
    print(f"SEAL-E2E: ALLES OK ({n} checks)" if not bad else f"SEAL-E2E: FEHLER ({bad} of {n})")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    run()
