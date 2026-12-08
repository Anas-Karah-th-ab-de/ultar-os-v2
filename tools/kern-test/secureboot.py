#!/usr/bin/env python3
"""Secure Boot with own keys, TPM measurement and the loader's rollback floor in QEMU/OVMF
(called by secureboot.sh; docs/integration/secure-boot.md, docs/integration/boot-ab.md).

   secureboot.py <work dir> <uverity-mk> <keys dir>
   (work dir holds kernel.efi, loader-labor.efi, tpm-probe.efi; keys dir from tools/secureboot/sb.sh keys)

Secure Boot runs use OVMF_CODE_4M.secboot.fd (SMM) with a copy of the variable store that has our PK/KEK/db
enrolled; the rollback runs keep ONE writable copy of the variable store across starts, as a device keeps its
NVRAM. The TPM runs need swtpm (skipped with a line when missing); the TPM anchor of the floor keeps ONE swtpm
state across its starts, read and changed between them with tpmnv.py."""
import json, os, re, shutil, subprocess, sys, time, hashlib

import startbild as sb  # same argv[1], argv[2]: work dir and uverity-mk
import tpmnv

W, MK, KEYS = sys.argv[1], sys.argv[2], sys.argv[3]
SB = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "secureboot", "sb.sh")
CODE_SB, CODE = "/usr/share/OVMF/OVMF_CODE_4M.secboot.fd", "/usr/share/OVMF/OVMF_CODE_4M.fd"
VENDOR = "62e253e5-4fb7-4346-9a54-50a1500e19d2"
check = sb.check


def authenticode(src, dst):
    subprocess.run(["bash", SB, "sign", KEYS, src, dst], check=True, stdout=subprocess.DEVNULL)
    return dst


def image(name, version, role="kernel", key=sb.DEV_KEY, src=None, sbsign=True):
    """A start image: Authenticode (db) first when `sbsign`, then the start-image trailer."""
    dst = os.path.join(W, name)
    if sbsign:
        authenticode(src or sb.KERNEL, dst)
    else:
        shutil.copy(src or sb.KERNEL, dst)
    subprocess.run([MK, "kern-sign", "--image", dst, "--role", role, "--version", str(version), "--key", key],
                   check=True, stdout=subprocess.DEVNULL)
    return dst


def boot(img, vars_, until, code=CODE, secure=False, tpm=None, timeout=300):
    """Starts `img` with the variable store `vars_` (written in place); returns the serial log."""
    args = ["qemu-system-x86_64", "-machine", "q35,smm=on" if secure else "q35", "-m", "1024",
            "-smp", os.environ.get("SMP", "2"), "-cpu", "max", "-display", "none", "-no-reboot",
            "-serial", "stdio", "-nic", "none",
            "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
            "-drive", f"file={img},if=none,id=d0,format=raw", "-device", "virtio-blk-pci,drive=d0"]
    if secure:
        args += ["-global", "driver=cfi.pflash01,property=secure,value=on"]
    if tpm:
        args += ["-chardev", f"socket,id=chrtpm,path={tpm}", "-tpmdev", "emulator,id=tpm0,chardev=chrtpm",
                 "-device", "tpm-tis,tpmdev=tpm0"]
    p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    os.set_blocking(p.stdout.fileno(), False)
    log, end, pat = b"", time.time() + timeout, re.compile(until.encode())
    while time.time() < end:
        chunk = p.stdout.read(65536)
        if chunk:
            log += chunk
            if pat.search(log):
                time.sleep(0.5)  # the rest of the line(s)
                log += p.stdout.read(65536) or b""
                break
        elif p.poll() is not None:
            break
        else:
            time.sleep(0.1)
    p.kill()
    p.wait()
    text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", log.decode("utf-8", "replace"))
    with open(os.path.join(os.path.dirname(img), "serial.log"), "w") as f:
        f.write(text)
    return text


def loader_var(vars_, name):
    """(attributes, data) of the loader's variable `name` in the variable store, or None."""
    out = vars_ + ".json"
    subprocess.run(["virt-fw-vars", "-i", vars_, "--output-json", out], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for v in json.load(open(out))["variables"]:
        if v["name"] == name and v["guid"] == VENDOR:
            return v["attr"], bytes.fromhex(v["data"])
    return None


def floor_var(vars_):
    """(attributes, value) of UltarKernelFloor in the variable store, or None."""
    found = loader_var(vars_, "UltarKernelFloor")
    if found is None:
        return None
    attr, data = found
    return attr, int.from_bytes(data, "little") if len(data) == 8 else data.hex()


def rescue_var(vars_):
    """(attributes, version) of UltarRescueFloor (48 bytes: version, size, fingerprint), or None."""
    found = loader_var(vars_, "UltarRescueFloor")
    if found is None or len(found[1]) != 48:
        return found
    return found[0], int.from_bytes(found[1][:8], "little")


def with_floor(src, dst, attr, value):
    """A copy of the variable store `src` with UltarKernelFloor set as given (a forged one)."""
    j = dst + ".set.json"
    json.dump({"version": 2, "variables": [{"name": "UltarKernelFloor", "guid": VENDOR, "attr": attr,
                                            "data": value.to_bytes(8, "little").hex()}]}, open(j, "w"))
    subprocess.run(["virt-fw-vars", "-i", src, "-o", dst, "--set-json", j], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return dst


def firmware_refused(log):
    return re.search(r"Access Denied|Security Violation|failed to load", log) is not None


def secure_boot(vars_sb, loader_sb):
    good = image("sb-k7.efi", 7)
    # 1) our signed loader starts, the kernel (Authenticode + trailer) starts
    img = sb.build("sb1-good", loader_sb, good, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "sb1-vars.fd"))
    log = boot(img, v, r"\[boot\] slot a", code=CODE_SB, secure=True)
    check("Secure Boot: the signed loader starts", "LABORATORY LOADER" in log, log[-400:])
    check("Secure Boot: kernel with Authenticode + start-image signature starts", "[boot] slot a" in log, log[-300:])
    # 2) unsigned loader: the firmware refuses it, nothing of it runs
    lab = os.path.join(W, "loader-labor.efi")
    img = sb.build("sb2-unsigned", lab, good, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "sb2-vars.fd"))
    log = boot(img, v, r"Access Denied|Security Violation|\[boot\]|LABORATORY", code=CODE_SB, secure=True, timeout=180)
    check("Secure Boot: unsigned loader refused by the firmware",
          firmware_refused(log) and "LABORATORY LOADER" not in log and "[boot]" not in log, log[-400:])
    # 3) signed loader with one changed byte: refused
    size = os.path.getsize(loader_sb)
    bad = sb.changed(loader_sb, os.path.join(W, "loader-changed.efi"), size // 3)
    img = sb.build("sb3-changed", bad, good, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "sb3-vars.fd"))
    log = boot(img, v, r"Access Denied|Security Violation|\[boot\]|LABORATORY", code=CODE_SB, secure=True, timeout=180)
    check("Secure Boot: changed signed loader refused by the firmware",
          firmware_refused(log) and "LABORATORY LOADER" not in log and "[boot]" not in log, log[-400:])
    # 4) kernel with a valid trailer but no Authenticode: the firmware refuses LoadImage, the loader says so
    plain = image("sb-k7-plain.efi", 7, sbsign=False)
    img = sb.build("sb4-noauth", loader_sb, plain, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "sb4-vars.fd"))
    log = boot(img, v, r"no system slot can be started|\[boot\]", code=CODE_SB, secure=True, timeout=240)
    check("Secure Boot: kernel without Authenticode refused by the firmware (loader line)",
          "kernel-a not started - refused by the firmware (security-violation)" in log
          or "kernel-a not started - refused by the firmware (access-denied)" in log, log[-400:])
    check("Secure Boot: ... not started and the floor not raised by it", "[boot]" not in log
          and "rollback floor raised" not in log and floor_var(v) is None, log[-300:])
    # 5) kernel with Authenticode but a trailer of a foreign key: the loader's own check still refuses it
    foreign = os.path.join(W, "foreign.secret")
    open(foreign, "w").write("42" * 32 + "\n")
    alien = image("sb-k7-alien.efi", 7, key=foreign)
    img = sb.build("sb5-alien", loader_sb, alien, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "sb5-vars.fd"))
    log = boot(img, v, r"no system slot can be started|\[boot\]", code=CODE_SB, secure=True, timeout=240)
    check("Secure Boot: Authenticode alone is not enough, the loader refuses a foreign trailer",
          sb.refused(log, "kernel-a", "unknown-root") and "[boot]" not in log, log[-400:])


def older(log, what):
    return f"{what} not started - older than the confirmed release (older-than-floor)" in log


def rollback():
    lab = os.path.join(W, "loader-labor.efi")
    k5, k7, k9 = (sb.sign(os.path.join(W, f"r-k{v}.efi"), "kernel", version=v) for v in (5, 7, 9))
    v = shutil.copy(sb.VARS0, os.path.join(W, "r-vars.fd"))  # ONE store for all rollback starts
    # 1) new device: the confirmed slot A (v7) starts and raises the floor to 7 (NV|BS, not runtime)
    log = boot(sb.build("r1", lab, k7, sb.KERNEL, sb.table()), v, r"\[boot\] slot a")
    check("floor: confirmed v7 starts and raises the floor", "[boot] slot a" in log
          and "rollback floor raised to 7" in log, log[-400:])
    check("floor: without a TPM the loader says the floor is only in the UEFI variable",
          "no TPM - the rollback floor is only in the UEFI variable" in log, log[-400:])
    check("floor: variable NV|BS (no runtime access) = 7", floor_var(v) == (3, 7), str(floor_var(v)))
    # 2) an older signed kernel (v5) in the default slot: refused, the confirmed slot B (v7) starts
    log = boot(sb.build("r2", lab, k5, k7, sb.table(a="bs", b="bs")), v, r"\[boot\] slot [ab]")
    check("floor: older signed kernel v5 refused", older(log, "kernel-a"), log[-400:])
    check("floor: ... the confirmed slot B starts instead", "[boot] slot b" in log and "[boot] slot a" not in log)
    # 3) trial of v9: starts, the floor stays 7 (the old slot remains the fallback)
    log = boot(sb.build("r3", lab, k7, k9, sb.table(a="bs", b="b", trial=("b", 3))), v, r"\[boot\] slot [ab]")
    check("floor: a trial of v9 starts without raising the floor", "[boot] slot b (trial)" in log
          and "rollback floor raised" not in log and floor_var(v) == (3, 7), log[-300:])
    # 4) v9 confirmed (the updater marked B successful): raised to 9
    log = boot(sb.build("r4", lab, k7, k9, sb.table(default="b", a="bs", b="bs")), v, r"\[boot\] slot b")
    check("floor: confirmed v9 raises the floor to 9", "rollback floor raised to 9" in log
          and floor_var(v) == (3, 9), log[-300:])
    # 5) back to v7 (slot table set to A, e.g. by an attacker with root): refused, B starts
    log = boot(sb.build("r5", lab, k7, k9, sb.table(a="bs", b="bs")), v, r"\[boot\] slot [ab]")
    check("floor: v7 refused after v9 was confirmed", older(log, "kernel-a") and "[boot] slot b" in log, log[-400:])
    # 6) a variable the running system made (runtime attribute, huge value): not taken, replaced by ours
    f = with_floor(sb.VARS0, os.path.join(W, "r6-vars.fd"), 7, 2**63)
    log = boot(sb.build("r6", lab, k7, sb.KERNEL, sb.table()), f, r"\[boot\] slot a")
    check("floor: a runtime-made floor variable is ignored and replaced", "[boot] slot a" in log
          and floor_var(f) == (3, 7), f"{floor_var(f)} {log[-300:]}")


def tpm_boot(img, vars_, until, st, timeout=300):
    """`boot` under Secure Boot with a swtpm on the state directory `st` (kept across starts)."""
    os.makedirs(st, exist_ok=True)
    sock = os.path.join(st, "sock")
    if os.path.exists(sock):
        os.unlink(sock)
    sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--ctrl", f"type=unixio,path={sock}",
                           "--flags", "startup-clear", "--terminate"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(50):
        if os.path.exists(sock):
            break
        time.sleep(0.1)
    try:
        return boot(img, vars_, until, code=CODE_SB, secure=True, tpm=sock, timeout=timeout)
    finally:
        sw.kill()
        sw.wait()


def tpm(vars_sb, loader_sb):
    if not shutil.which("swtpm"):
        print("skip  TPM measurement (swtpm missing)")
        return
    probe_src = os.path.join(W, "tpm-probe.efi")
    probe = image("probe-k7.efi", 7, src=probe_src)
    img = sb.build("t1-tpm", loader_sb, probe, sb.KERNEL, sb.table())
    v = shutil.copy(vars_sb, os.path.join(W, "t1-vars.fd"))
    log = tpm_boot(img, v, r"TPM-PROBE: END", os.path.join(W, "tpm"), timeout=240)
    pe_len = os.path.getsize(probe) - 256  # the start-image trailer (UKS2)
    digest = hashlib.sha256(open(probe, "rb").read()[:pe_len]).hexdigest()
    ev = re.findall(r"TPM-PROBE event pcr=00000009 type=0000000d sha256=([0-9a-f]{64}) data=(\S*)", log)
    check("TPM: the loader logged one EV_IPL event in PCR 9 for the kernel", len(ev) == 1
          and ev[0][1] == "ultar:kernel-a:v7", f"{ev} {log[-400:]}")
    check("TPM: its digest is SHA-256 of the started image", bool(ev) and ev[0][0] == digest, digest)
    m = re.search(r"TPM-PROBE pcr9-sha256=([0-9a-f]{64})", log)
    want = hashlib.sha256(bytes(32) + bytes.fromhex(digest)).hexdigest()
    check("TPM: PCR 9 = extend(0, digest)", m is not None and m.group(1) == want, f"{m and m.group(1)} != {want}")


def tpm_floor_of(st):
    with tpmnv.Tpm(st) as t:
        return t.floor()


def tpm_anchor(vars_sb, loader_sb):
    """The floor anchored in the TPM (B-02) and the rescue image's own floor (B-03)."""
    if not shutil.which("swtpm"):
        print("skip  TPM anchor of the floor (swtpm missing)")
        return
    st = os.path.join(W, "tpm-floor")
    k5, k7 = image("a-k5.efi", 5), image("a-k7.efi", 7)
    r5, r7 = image("a-r5.efi", 5, role="rescue"), image("a-r7.efi", 7, role="rescue")
    v = shutil.copy(vars_sb, os.path.join(W, "a-vars.fd"))
    # 1) new device with a TPM: indices made with floor 0, the confirmed v7 raises both halves; RESCUE.EFI v7 beside
    img = sb.build("a1", loader_sb, k7, sb.KERNEL, sb.table(), r7)
    log = tpm_boot(img, v, r"\[boot\] slot a", st)
    t = tpm_floor_of(st)
    check("TPM floor: new device, indices made, confirmed v7 raises the floor in the TPM too",
          "[boot] slot a" in log and "rollback floor anchored in the TPM: 0" in log
          and "rollback floor raised to 7" in log and t is not None and t["floor"] == 7
          and floor_var(v) == (3, 7), f"{t} {log[-400:]}")
    check("TPM floor: counter TPM_NT_COUNTER, base written and locked (attributes)", t is not None
          and t["counter_attrs"] == 0x22060014 and t["base_attrs"] == 0x22062804, str(t))
    check("rescue floor: raised to the signed version of RESCUE.EFI (7) at the confirmed start",
          "rescue floor raised to 7" in log and rescue_var(v) == (3, 7), f"{rescue_var(v)} {log[-300:]}")
    first = sb.loader_us(log)
    # the same start again: RESCUE.EFI unchanged, only its ends are read (fingerprint)
    log = tpm_boot(img, v, r"\[boot\] slot a", st)
    again = sb.loader_us(log)
    check("rescue floor: an unchanged RESCUE.EFI is not checked again, nothing raised",
          "[boot] slot a" in log and "rescue floor raised" not in log and "anchored" not in log, log[-300:])
    # 2) variable store cleared (a fresh copy with only the Secure Boot keys): v5 refused, variable restored
    v2 = shutil.copy(vars_sb, os.path.join(W, "a-vars2.fd"))
    img = sb.build("a2", loader_sb, k5, k7, sb.table(a="bs", b="bs"), r7)
    log = tpm_boot(img, v2, r"\[boot\] slot [ab]|no system slot", st)
    check("TPM floor: variable store cleared, older v5 still refused, confirmed B starts", older(log, "kernel-a")
          and "[boot] slot b" in log and "[boot] slot a" not in log, log[-400:])
    check("TPM floor: ... and the variable is restored from the TPM (7)", "rollback floor restored from the TPM: 7"
          in log and floor_var(v2) == (3, 7), f"{floor_var(v2)} {log[-300:]}")
    # 3) TPM indices removed (root with the empty owner authorization): v5 refused, indices made again
    with tpmnv.Tpm(st) as tp:
        removed = tp.remove()
    log = tpm_boot(img, v2, r"\[boot\] slot [ab]|no system slot", st)
    t = tpm_floor_of(st)
    check("TPM floor: indices removed, older v5 still refused (variable), confirmed B starts", removed == [0, 0]
          and older(log, "kernel-a") and "[boot] slot b" in log, f"{removed} {log[-400:]}")
    check("TPM floor: ... and the indices are made again with floor 7", "rollback floor anchored in the TPM: 7" in log
          and t is not None and t["floor"] == 7, f"{t} {log[-300:]}")
    # 4) both slots older than the floor, an older genuinely signed RESCUE.EFI (v5): refused (B-03)
    img = sb.build("a4", loader_sb, k5, k5, sb.table(a="bs", b="bs"), r5)
    log = tpm_boot(img, v2, r"no system slot can be started|\[boot\]", st, timeout=240)
    check("rescue floor: an older signed RESCUE.EFI (v5) is refused",
          "RESCUE.EFI not started - older than the confirmed release (older-than-floor)" in log
          and "starting rescue mode" not in log and "[boot]" not in log, log[-400:])
    img = sb.build("a5", loader_sb, k5, k5, sb.table(a="bs", b="bs"), r7)
    log = tpm_boot(img, v2, r"no system slot can be started|\[boot\] RETTUNGSMODUS", st, timeout=240)
    check("rescue floor: RESCUE.EFI of the floor's version (7) starts", "[boot] RETTUNGSMODUS" in log, log[-400:])
    if first is not None and again is not None:
        print(f"TPM-MESSUNG: loader entry -> StartImage with TPM anchor: first start with RESCUE.EFI checked "
              f"{first / 1000:.0f} ms, again (fingerprint only) {again / 1000:.0f} ms (QEMU TCG)")


def run():
    vars_sb = os.path.join(W, "vars-sb.fd")
    subprocess.run(["bash", SB, "vars", KEYS, vars_sb], check=True, stdout=subprocess.DEVNULL)
    loader_sb = authenticode(os.path.join(W, "loader-labor.efi"), os.path.join(W, "loader-labor-sb.efi"))
    secure_boot(vars_sb, loader_sb)
    rollback()
    tpm(vars_sb, loader_sb)
    tpm_anchor(vars_sb, loader_sb)
    n, bad_n = len(sb.RESULTS), sb.RESULTS.count(False)
    print(f"SECUREBOOT: ALLES OK ({n} checks)" if bad_n == 0 else f"SECUREBOOT: FEHLER ({bad_n} of {n} checks)")
    return 0 if bad_n == 0 else 1


if __name__ == "__main__":
    sys.exit(run())
