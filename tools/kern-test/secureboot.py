#!/usr/bin/env python3
"""Secure Boot with own keys, TPM measurement and the loader's rollback floor in QEMU/OVMF
(called by secureboot.sh; docs/archiv/integration/secure-boot.md, docs/archiv/integration/boot-ab.md).

   secureboot.py <work dir> <uverity-mk> <keys dir>
   (work dir holds kernel.efi, kernel-lab.efi (verity-labor), loader-labor.efi, loader-release.efi, tpm-probe.efi,
   tpm-fault.efi and
   rel/ from tools/release/test-authenticode.sh; keys dir from tools/secureboot/sb.sh lab-keys)

Secure Boot runs use OVMF_CODE_4M.secboot.fd (SMM) with a copy of the variable store that has our PK/KEK/db
enrolled; the rollback runs keep ONE writable copy of the variable store across starts, as a device keeps its
NVRAM. The TPM runs need swtpm (skipped with a line when missing); the TPM anchor of the floor keeps ONE swtpm
state across its starts, read and changed between them with tpmnv.py."""
import json, os, re, shutil, struct, subprocess, sys, time, hashlib, zlib

import startbild as sb  # same argv[1], argv[2]: work dir and uverity-mk
import tpmnv
import tpmschnitt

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


# seconds without one visible character on the serial line after which a start counts as a silent firmware
SILENT_S = 90
# processors of the test machines: 2 unless SB_SMP says otherwise. ci.sh exports SMP=8 for KVM; with 8 the
# OVMF Secure Boot build resets (MemoryTypeInformation) and, under KVM on .68, often stopped after its first
# escape sequences for good (HW-9 C1: 5 silent starts in one run, one check red) - the loader is what is tested
# here, not the firmware with many processors
SB_SMP = os.environ.get("SB_SMP", "2")
# and without KVM unless SB_KVM=1: ci.sh puts a wrapper in front of QEMU that adds KVM; on .68 the Secure Boot
# firmware with SMM and the swtpm then stayed silent in 11 of the TPM starts of one run (with 2 processors too)
# and the part outran ci.sh's 20 minutes; under pure emulation (as in GitHub's CI) it never did
SB_ENV = dict(os.environ, ULTAR_KVM=os.environ.get("SB_KVM", "0"))


def boot_once(img, vars_, until, code, secure, tpm, timeout, started=None):
    """One QEMU start of `img`: (serial log, True when QEMU ended by itself before `until` appeared). `started` is
    called with the process."""
    args = ["qemu-system-x86_64", "-machine", "q35,smm=on" if secure else "q35", "-m", "1024",
            "-smp", SB_SMP, "-cpu", "max", "-display", "none", "-no-reboot",
            "-serial", "stdio", "-nic", "none",
            "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vars_}",
            "-drive", f"file={img},if=none,id=d0,format=raw", "-device", "virtio-blk-pci,drive=d0"]
    if secure:
        args += ["-global", "driver=cfi.pflash01,property=secure,value=on"]
    if tpm:
        args += ["-chardev", f"socket,id=chrtpm,path={tpm}", "-tpmdev", "emulator,id=tpm0,chardev=chrtpm",
                 "-device", "tpm-tis,tpmdev=tpm0"]
    p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=SB_ENV)
    if started:
        started(p)
    os.set_blocking(p.stdout.fileno(), False)
    log, end, pat, ended = b"", time.time() + timeout, re.compile(until.encode()), False
    # OVMF prints its boot option within seconds; under KVM with 8 processors it once stayed silent for the
    # whole time limit after a start on a changed TPM state (HW-9 C1, ci.sh on .68): treated like the
    # firmware's own reset below - stopped, started again (a real machine is reset by its watchdog or user)
    silent = time.time() + min(timeout, SILENT_S)
    while time.time() < end:
        if time.time() > silent and not re.sub(rb"\x1b\[[0-9;?=]*[A-Za-z]", b"", log).strip():
            print(f"note  {os.path.basename(os.path.dirname(img)) or img}: no output from the firmware for "
                  f"{SILENT_S} s - stopped")
            ended = True
            break
        chunk = p.stdout.read(65536)
        if chunk:
            log += chunk
            if pat.search(log):
                time.sleep(0.5)  # the rest of the line(s)
                log += p.stdout.read(65536) or b""
                break
        elif p.poll() is not None:
            ended = True
            break
        else:
            time.sleep(0.1)
    p.kill()
    p.wait()
    text = re.sub(r"\x1b\[[0-9;?=]*[A-Za-z]", "", log.decode("utf-8", "replace"))
    with open(os.path.join(os.path.dirname(img), "serial.log"), "w") as f:
        f.write(text)
    return text, ended


def firmware_reset(img, text, ended):
    """True when the firmware reset the machine before it printed anything (QEMU ends with -no-reboot): OVMF
    resizes its memory type bins (variable MemoryTypeInformation) when a start needed more ACPI NVS pages than
    the last one - with a TPM and several processors on the second start of a fresh variable store - and resets
    once. A real machine passes through that reset; the test starts again (HW-8d7b36cb C1: SMP=8)."""
    if ended and not text.strip():
        print(f"note  {os.path.basename(os.path.dirname(img)) or img}: firmware reset before the boot option "
              "(MemoryTypeInformation), started again")
        return True
    return False


def overloaded(img, starts):
    """Every start of `img` ended before the firmware wrote one character, so nothing of ours had run. On a computer with more
    than twice as many ready processes as processors that is the computer (24.12.2026: load 57 on 16, three starts silent;
    the same start passed 3 of 3 at load 16): said in the words tore.py knows, it runs the gate once more."""
    load, cpus = os.getloadavg()[0], os.cpu_count() or 1
    if load > 2 * cpus:
        print(f"UMGEBUNG: {os.path.basename(os.path.dirname(img)) or img}: no character from the firmware in {starts} starts, "
              f"load {load:.0f} on {cpus} processors")


def boot(img, vars_, until, code=CODE, secure=False, timeout=300):
    """Starts `img` with the variable store `vars_` (written in place); returns the serial log."""
    for _ in range(3):
        text, ended = boot_once(img, vars_, until, code, secure, None, timeout)
        if not firmware_reset(img, text, ended):
            break
    else:
        overloaded(img, 3)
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


# --- EFI signature lists and authenticated updates without efitools (the runners have openssl, not always efitools)
CERT_SHA256 = "c1c41626-504c-4092-aca9-41f936934328"
CERT_X509 = "a5c059a1-94e4-4aa7-87b5-ab155c2bf072"
CERT_PKCS7 = "4aafd29d-68df-49ee-8aa9-347d375665a7"
IMAGE_SECURITY_DB = "d719b2cb-3d3a-4596-a3bc-dad00e67656f"


def guid_bin(g):
    import uuid
    return uuid.UUID(g).bytes_le


def authenticode_sha256(path):
    """The Authenticode digest of a PE image (what a dbx entry names): headers without the checksum and the
    certificate table entry, the sections in file order, the rest before the certificate table."""
    d = open(path, "rb").read()
    pe = struct.unpack_from("<I", d, 0x3c)[0]
    nsec, optsize = struct.unpack_from("<H", d, pe + 6)[0], struct.unpack_from("<H", d, pe + 20)[0]
    opt = pe + 24
    csum = opt + 64
    cert = opt + (112 if struct.unpack_from("<H", d, opt)[0] == 0x20b else 96) + 4 * 8
    hdrs = struct.unpack_from("<I", d, opt + 60)[0]
    csz = struct.unpack_from("<II", d, cert)[1]
    h = hashlib.sha256(d[:csum] + d[csum + 4:cert] + d[cert + 8:hdrs])
    total = hdrs
    for ptr, size in sorted((struct.unpack_from("<II", d, opt + optsize + 40 * i + 16)[::-1]) for i in range(nsec)):
        if size:
            h.update(d[ptr:ptr + size])
            total += size
    if len(d) - csz > total:
        h.update(d[total:len(d) - csz])
    return h.digest()


def esl(kind, owner, data):
    """One EFI_SIGNATURE_LIST with one entry."""
    return guid_bin(kind) + struct.pack("<III", 28 + 16 + len(data), 0, 16 + len(data)) + guid_bin(owner) + data


def auth(name, vendor, attrs, body, key, crt, day=19):
    """EFI_VARIABLE_AUTHENTICATION_2 + body: PKCS#7 (detached, SHA-256, no attributes) of name (UTF-16) ||
    vendor GUID || attributes || time stamp || body, signed with key/crt."""
    stamp = struct.pack("<HBBBBBBIhBB", 2026, 12, day, 0, 0, 0, 0, 0, 0, 0, 0)
    data = name.encode("utf-16-le") + guid_bin(vendor) + struct.pack("<I", attrs) + stamp + body
    sig = subprocess.run(["openssl", "cms", "-sign", "-binary", "-noattr", "-md", "sha256", "-outform", "DER",
                          "-signer", crt, "-inkey", key], input=data, capture_output=True, check=True).stdout
    # the signature verifies over exactly these bytes with the signer's certificate (else the test is void)
    dat, sg = os.path.join(W, f"{name}.signed-data"), os.path.join(W, f"{name}.p7")
    open(dat, "wb").write(data)
    open(sg, "wb").write(sig)
    subprocess.run(["openssl", "cms", "-verify", "-binary", "-inform", "DER", "-CAfile", crt, "-content", dat,
                    "-in", sg, "-out", os.devnull], check=True, capture_output=True)
    return stamp + struct.pack("<IHH", 24 + len(sig), 0x0200, 0x0EF1) + guid_bin(CERT_PKCS7) + sig + body


def sb_lebenszyklus(loader_sb):
    """OFFEN-PLAN 7.26 b: the key life cycle a device goes through after the enrolment. A dbx entry (an update
    signed by KEK, as a revocation is shipped) blocks the db-signed loader; a second db key added beside the first
    (KEK-signed append, as a rotation starts) signs a loader that starts; with the old db key removed its loader
    is refused and the new one still starts."""
    good = image("sbl-k7.efi", 7)
    g = open(os.path.join(KEYS, "owner.guid")).read().strip()
    kek = [os.path.join(KEYS, "KEK.key"), os.path.join(KEYS, "KEK.crt")]
    base = ["virt-fw-vars", "-i", "/usr/share/OVMF/OVMF_VARS_4M.fd", "--no-microsoft",
            "--set-pk", g, os.path.join(KEYS, "PK.crt"), "--add-kek", g, os.path.join(KEYS, "KEK.crt"), "--secure-boot"]

    def vars_with(name, dbs, extra=()):
        out = os.path.join(W, name)
        cmd = base + ["-o", out] + [a for c in dbs for a in ("--add-db", g, c)] + list(extra)
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return out

    def starts(name, loader, v, kern=good):
        img = sb.build(name, loader, kern, sb.KERNEL, sb.table())
        return boot(img, v, r"Access Denied|Security Violation|\[boot\] slot a", code=CODE_SB, secure=True, timeout=240)

    # dbx: the Authenticode digest of the signed loader, as an update signed by KEK (time-based, as a device takes it)
    attrs = 0x27  # NV | BS | RT | TIME_BASED_AUTHENTICATED_WRITE_ACCESS
    dbx = os.path.join(W, "dbx.auth")
    open(dbx, "wb").write(auth("dbx", IMAGE_SECURITY_DB, attrs, esl(CERT_SHA256, g, authenticode_sha256(loader_sb)),
                               *kek))
    v = vars_with("sbl-dbx.fd", [os.path.join(KEYS, "db.crt")], ["--set-dbx", dbx])
    log = starts("sbl1-dbx", loader_sb, v)
    check("SB life cycle: dbx update (signed by KEK) blocks the db-signed loader",
          firmware_refused(log) and "[boot]" not in log, log[-400:])
    # rotation: a new db key beside the old one, then the old one removed
    d2 = os.path.join(W, "db2")
    os.makedirs(d2, exist_ok=True)
    subprocess.run(["openssl", "req", "-new", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-days", "30",
                    "-subj", "/CN=Ultar OS db 2 (laboratory)/", "-keyout", os.path.join(d2, "db.key"),
                    "-out", os.path.join(d2, "db.crt")], check=True, stderr=subprocess.DEVNULL)
    neu = os.path.join(W, "loader-db2.efi")
    subprocess.run(["sbsign", "--key", os.path.join(d2, "db.key"), "--cert", os.path.join(d2, "db.crt"),
                    "--output", neu, os.path.join(W, "loader-labor.efi")], check=True, stderr=subprocess.DEVNULL)
    der = subprocess.run(["openssl", "x509", "-in", os.path.join(d2, "db.crt"), "-outform", "DER"],
                         capture_output=True, check=True).stdout
    add = auth("db", IMAGE_SECURITY_DB, attrs | 0x40, esl(CERT_X509, g, der), *kek)  # 0x40: APPEND_WRITE
    check("SB life cycle: the append of the new db key is an authenticated update signed by KEK",
          len(add) > len(der) + 44 and add.endswith(der))
    both = vars_with("sbl-both.fd", [os.path.join(KEYS, "db.crt"), os.path.join(d2, "db.crt")])
    log = starts("sbl2-new", neu, both)
    check("SB life cycle: with both db keys the loader signed by the new one starts", "[boot] slot a" in log, log[-400:])
    log = starts("sbl3-old", loader_sb, both)
    check("SB life cycle: ... and the old one still starts (no gap during the rotation)", "[boot] slot a" in log, log[-400:])
    only_new = vars_with("sbl-new.fd", [os.path.join(d2, "db.crt")])
    log = starts("sbl4-old-gone", loader_sb, only_new)
    check("SB life cycle: old db key removed - its loader is refused", firmware_refused(log) and "[boot]" not in log,
          log[-400:])
    log = starts("sbl5-new-only", neu, only_new)
    check("SB life cycle: ... the new loader starts, but a kernel still signed by the old db key is refused "
          "(a rotation re-signs every start image before the old key goes)",
          "refused by the firmware" in log or "von der Firmware abgelehnt" in log, log[-400:])
    k2 = os.path.join(W, "sbl-k7-db2.efi")
    subprocess.run(["sbsign", "--key", os.path.join(d2, "db.key"), "--cert", os.path.join(d2, "db.crt"),
                    "--output", k2, sb.KERNEL], check=True, stderr=subprocess.DEVNULL)
    subprocess.run([MK, "kern-sign", "--image", k2, "--role", "kernel", "--version", "7", "--key", sb.DEV_KEY],
                   check=True, stdout=subprocess.DEVNULL)
    log = starts("sbl6-new-chain", neu, only_new, k2)
    check("SB life cycle: loader and kernel signed by the new db key start", "[boot] slot a" in log, log[-400:])


KERNEL_UP = r"Ultar-Kern \d|\[w\^x\]"


GLOBAL_VARIABLE = "8be4df61-93ca-11d2-aa0d-00e098032b8c"
SECURITY_VIOLATION = 1 << 63 | 26


def hand_over(name, vars_, updates, signed):
    """A start of sb-auth.efi with `updates` = [(variable, attributes, auth file content)]: what the firmware's
    SetVariable answered to each (None: no answer)."""
    prog = os.path.join(W, "sb-auth.efi")
    if signed:
        prog = authenticode(prog, os.path.join(W, "sb-auth-sb.efi"))
    img = sb.build(name, prog, sb.KERNEL, sb.KERNEL, sb.table())
    off, _ = sb.part(img, "ULTAR-EFI")
    lines = []
    for i, (var, attrs, data) in enumerate(updates):
        f = os.path.join(W, name, f"u{i}.bin")
        open(f, "wb").write(data)
        subprocess.run(["mcopy", "-i", f"{img}@@{off}", f, f"::/EFI/ULTAR/U{i}.BIN"], check=True)
        lines.append(f"{var} {attrs:x} U{i}.BIN\n")
    txt = os.path.join(W, name, "auth.txt")
    open(txt, "w").write("".join(lines))
    subprocess.run(["mcopy", "-i", f"{img}@@{off}", txt, "::/EFI/ULTAR/AUTH.TXT"], check=True)
    log = boot(img, vars_, r"SB-AUTH: all done", code=CODE_SB, secure=True, timeout=120)
    got = dict(re.findall(r"SB-AUTH: U(\d+)\.BIN ([0-9a-f]{16})", log))
    return [int(got[str(i)], 16) if str(i) in got else None for i in range(len(updates))]


def sb_auth(loader_sb):
    """OFFEN-PLAN 7.26: the same life cycle with signed updates through the firmware's own SetVariable (sb-auth.efi),
    which checks signature, signer and time stamp: enrolment in setup mode, then with Secure Boot on an added db key
    and a revocation signed by KEK; a foreign key, a missing signature and an older time stamp are refused."""
    g = open(os.path.join(KEYS, "owner.guid")).read().strip()
    pair = lambda n: [os.path.join(KEYS, n + ".key"), os.path.join(KEYS, n + ".crt")]
    der = lambda crt: subprocess.run(["openssl", "x509", "-in", crt, "-outform", "DER"], capture_output=True, check=True).stdout
    entry = lambda crt: esl(CERT_X509, g, der(crt))
    attrs, append = 0x27, 0x67
    # keys of someone else: the same names, another owner
    d2 = os.path.join(W, "fremd")
    os.makedirs(d2, exist_ok=True)
    for n in ("KEK", "db"):
        subprocess.run(["openssl", "req", "-new", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-days", "30",
                        "-subj", f"/CN=second {n}/", "-keyout", os.path.join(d2, n + ".key"),
                        "-out", os.path.join(d2, n + ".crt")], check=True, stderr=subprocess.DEVNULL)
    second = [os.path.join(d2, "KEK.key"), os.path.join(d2, "KEK.crt")]
    # another build of the loader (time stamp in the PE header): the revocation names the image without its signature,
    # so the same loader signed by another key would be blocked with it
    neu, d = os.path.join(W, "loader-auth2.efi"), bytearray(open(os.path.join(W, "loader-labor.efi"), "rb").read())
    struct.pack_into("<I", d, struct.unpack_from("<I", d, 0x3c)[0] + 8, 0x5EA50000)
    open(neu + ".in", "wb").write(d)
    subprocess.run(["sbsign", "--key", os.path.join(d2, "db.key"), "--cert", os.path.join(d2, "db.crt"), "--output", neu,
                    neu + ".in"], check=True, stderr=subprocess.DEVNULL)
    kern = image("sba-k7.efi", 7)

    def starts(name, loader, v):
        img = sb.build(name, loader, kern, sb.KERNEL, sb.table())
        return boot(img, v, r"Access Denied|Security Violation|\[boot\] slot a", code=CODE_SB, secure=True, timeout=240)

    v = shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", os.path.join(W, "sba-vars.fd"))
    # db and KEK before PK: setting PK ends the setup mode (the order of `sb.sh auth`)
    got = hand_over("sba1", v, [
        ("db", attrs, auth("db", IMAGE_SECURITY_DB, attrs, entry(pair("db")[1]), *pair("KEK"))),
        ("KEK", attrs, auth("KEK", GLOBAL_VARIABLE, attrs, entry(pair("KEK")[1]), *pair("PK"))),
        ("PK", attrs, auth("PK", GLOBAL_VARIABLE, attrs, entry(pair("PK")[1]), *pair("PK")))], signed=False)
    check("SB .auth: setup mode takes db, KEK and PK as signed updates", got == [0, 0, 0], str(got))
    log = starts("sba2-ohne", os.path.join(W, "loader-labor.efi"), v)
    check("SB .auth: ... from then on an unsigned loader is refused", firmware_refused(log) and "[boot]" not in log, log[-300:])
    log = starts("sba3-mit", loader_sb, v)
    check("SB .auth: ... and the db-signed one starts", "[boot] slot a" in log, log[-300:])
    revoke = esl(CERT_SHA256, g, authenticode_sha256(loader_sb))
    got = hand_over("sba4", v, [
        ("dbx", append, auth("dbx", IMAGE_SECURITY_DB, append, revoke, *second)),
        ("db", append, auth("db", IMAGE_SECURITY_DB, append, entry(os.path.join(d2, "db.crt")), *second)),
        ("db", attrs, auth("db", IMAGE_SECURITY_DB, attrs, entry(os.path.join(d2, "db.crt")), *pair("KEK"), day=1)),
        ("PK", attrs, auth("PK", GLOBAL_VARIABLE, attrs, entry(second[1]), *second)),
        ("db", append, revoke)], signed=True)
    check("SB .auth: foreign KEK (dbx, db), older time stamp, foreign PK and a bare list are refused",
          len(got) == 5 and None not in got and 0 not in got and got[:4] == [SECURITY_VIOLATION] * 4, str([x and hex(x) for x in got]))
    log = starts("sba5-noch", loader_sb, v)
    check("SB .auth: ... nothing changed, the loader still starts", "[boot] slot a" in log, log[-300:])
    got = hand_over("sba6", v, [
        ("db", append, auth("db", IMAGE_SECURITY_DB, append, entry(os.path.join(d2, "db.crt")), *pair("KEK"), day=20)),
        ("dbx", append, auth("dbx", IMAGE_SECURITY_DB, append, revoke, *pair("KEK"), day=20))], signed=True)
    check("SB .auth: a second db key and a revocation signed by KEK are taken", got == [0, 0], str(got))
    log = starts("sba7-alt", loader_sb, v)
    check("SB .auth: ... the revoked loader is refused", firmware_refused(log) and "[boot]" not in log, log[-300:])
    log = starts("sba8-neu", neu, v)
    check("SB .auth: ... the loader signed by the added key starts", "[boot] slot a" in log, log[-300:])


def efi_from(disk, part, path, dst):
    """Copies the file `path` of the FAT partition `part` of the disk image `disk` to `dst`."""
    off, _ = sb.part(disk, part)
    subprocess.run(["mcopy", "-n", "-i", f"{disk}@@{off}", "::" + path, dst], check=True)
    return dst


def release_chain(vars_sb):
    """B-07: the release chain's products under Secure Boot with the test db of test-authenticode.sh enrolled."""
    rel = os.path.join(W, "rel")
    keys = os.path.join(rel, "keys")
    vars_rel = os.path.join(W, "vars-rel.fd")
    subprocess.run(["bash", SB, "vars", keys, vars_rel], check=True, stdout=subprocess.DEVNULL)
    signed = os.path.join(rel, "medium-signed.img")
    loader_rel = efi_from(signed, "ULTAR-EFI", "/EFI/BOOT/BOOTX64.EFI", os.path.join(W, "loader-release-sb.efi"))
    k7 = image("rc-k7.efi", 7)  # development trailer: the release loader trusts only the release roots
    # 1) the release loader as the release chain signed it starts; its own check then refuses the development kernel
    img = sb.build("rc1-release", loader_rel, k7, sb.KERNEL, sb.table(), k7)
    log = boot(img, shutil.copy(vars_rel, os.path.join(W, "rc1-vars.fd")), r"no system slot can be started|\[boot\]",
               code=CODE_SB, secure=True, timeout=240)
    check("release chain: the db-signed RELEASE loader starts under Secure Boot",
          sb.refused(log, "kernel-a", "unknown-root") and not firmware_refused(log), log[-400:])
    check("release chain: ... it is the release loader (no laboratory line) and starts no development-signed kernel",
          "LABORATORY LOADER" not in log and "[boot]" not in log and "no system slot can be started" in log, log[-300:])
    # 2) the release loader without Authenticode, and signed with a db that is not enrolled: refused by the firmware
    for n, ldr, what in ((2, os.path.join(W, "loader-release.efi"), "unsigned"),
                         (3, authenticode(os.path.join(W, "loader-release.efi"), os.path.join(W, "loader-release-lab.efi")),
                          "signed with a foreign db")):
        img = sb.build(f"rc{n}-release", ldr, k7, sb.KERNEL, sb.table())
        log = boot(img, shutil.copy(vars_rel, os.path.join(W, f"rc{n}-vars.fd")),
                   r"Access Denied|Security Violation|not started|\[boot\]", code=CODE_SB, secure=True, timeout=180)
        check(f"release chain: RELEASE loader {what} refused by the firmware",
              firmware_refused(log) and "not started" not in log and "[boot]" not in log, log[-400:])
    # 3) the medium: signed by the release chain it starts its kernel; as built (no Authenticode) it is refused; the
    #    signed medium under another db (the laboratory one) is refused as well
    for n, disk, v, good, what in ((4, signed, vars_rel, True, "signed medium starts its kernel"),
                                   (7, os.path.join(rel, "medium-signed-ext.img"), vars_rel, True,
                                    "medium signed through the key service (ultar-sb-sign, ext:sb-db) starts its kernel"),
                                   (5, os.path.join(rel, "medium-unsigned.img"), vars_rel, False,
                                    "medium without Authenticode refused by the firmware"),
                                   (6, signed, vars_sb, False, "signed medium refused where its db is not enrolled")):
        d = shutil.copy(disk, os.path.join(W, f"rc{n}-medium.img"))
        log = boot(d, shutil.copy(v, os.path.join(W, f"rc{n}-vars.fd")), KERNEL_UP + r"|Access Denied|Security Violation",
                   code=CODE_SB, secure=True, timeout=240)
        up = re.search(KERNEL_UP, log) is not None
        check(f"release chain: {what}", up and not firmware_refused(log) if good else firmware_refused(log) and not up,
              log[-400:])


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


def system_image(name, index):
    """ext4 of a slot's system with its verity area (rollback_index `index`), signed with the development key."""
    img = os.path.join(W, name)
    root = os.path.join(W, name + ".d")
    os.makedirs(os.path.join(root, "etc", "ultar"), exist_ok=True)
    open(os.path.join(root, "etc", "ultar", "release"), "w").write(f"floor-test {index}\n")
    subprocess.run(["mke2fs", "-q", "-t", "ext4", "-L", "system-a", "-d", root, img, "16M"], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run(["bash", "tools/release/mkverity.sh", img, str(index), "--sign-lab"], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=dict(os.environ, UVERITY_MK=MK))
    return img


def data_image(name):
    """ultar-data with the updater's state directory but without its floor copies rollback.a|b."""
    img = os.path.join(W, name)
    root = os.path.join(W, name + ".d")
    os.makedirs(os.path.join(root, "ultar", "update", "state"), exist_ok=True)
    subprocess.run(["mke2fs", "-q", "-t", "ext4", "-L", "ultar-data", "-d", root, img, "16M"], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return img


VERITY = r"\[verity\] (Slot a geprueft|START VERWEIGERT)|no system slot can be started"


def system_floor():
    """B-04: with the floor copies on ultar-data gone, the loader's floor still bounds the system (laboratory
    kernel signed as v5, system of rollback_index 3, verity area signed with the development key)."""
    lab = os.path.join(W, "loader-labor.efi")
    k5 = image("f-k5.efi", 5, src=os.path.join(W, "kernel-lab.efi"), sbsign=False)
    extra = (f"ultar-system-a:linux:{system_image('f-sys3.ext4', 3)}", f"ultar-data:linux:{data_image('f-data.ext4')}")
    # 1) a regular start that does not raise the floor, floor 0: the system of index 3 is verified (no copies = 0)
    img = sb.build("f1", lab, k5, sb.KERNEL, sb.table(a="b"), extra=extra)
    v = shutil.copy(sb.VARS0, os.path.join(W, "f1-vars.fd"))
    log = boot(shutil.copy(img, os.path.join(W, "f1.img")), v, VERITY)
    check("system floor: no floor copies and loader floor 0 - system of index 3 verified",
          "[verity] Slot a geprueft" in log and "Fassung 3" in log, log[-500:])
    # 2) the same disk, the loader's floor 5 in the variable store: the system of index 3 is refused
    v = with_floor(sb.VARS0, os.path.join(W, "f2-vars.fd"), 3, 5)
    log = boot(shutil.copy(img, os.path.join(W, "f2.img")), v, VERITY)
    check("system floor: floor copies deleted, loader floor 5 - system of index 3 refused",
          "[verity] Untergrenze 5 vom Lader (Dateien auf ultar-data: 0)" in log
          and "[verity] START VERWEIGERT: Fassung aelter als die zuletzt bestaetigte" in log
          and "Slot a geprueft" not in log, log[-500:])
    # 3) a confirmed start: the loader raises its floor to 5 itself and hands it over - refused as well
    img = sb.build("f3", lab, k5, sb.KERNEL, sb.table(), extra=extra)
    v = shutil.copy(sb.VARS0, os.path.join(W, "f3-vars.fd"))
    log = boot(img, v, VERITY)
    check("system floor: the floor the loader just raised (5) is handed over, system of index 3 refused",
          "rollback floor raised to 5" in log and "[verity] Untergrenze 5 vom Lader" in log
          and "[verity] START VERWEIGERT" in log and floor_var(v) == (3, 5), log[-500:])


def tpm_boot(img, vars_, until, st, timeout=300):
    """`boot` under Secure Boot with a swtpm on the state directory `st` (kept across starts). After a reset of the
    firmware itself (`firmware_reset`) the swtpm has ended with QEMU (--terminate) and is started again."""
    os.makedirs(st, exist_ok=True)
    sock = os.path.join(st, "sock")
    busy_retries = 2
    for _ in range(5):
        if os.path.exists(sock):
            os.unlink(sock)
        sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--ctrl",
                               f"type=unixio,path={sock}", "--flags", "startup-clear", "--terminate"],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        # 30 s, not 5: in the whole ci.sh on a busy machine (.68, HW-7/HW-8 C1) swtpm needed longer
        # to make its socket, and the TPM part alone always passed
        for _ in range(300):
            if os.path.exists(sock) or sw.poll() is not None:
                break
            time.sleep(0.1)
        try:
            text, ended = boot_once(img, vars_, until, CODE_SB, True, sock, timeout)
        finally:
            sw.kill()
            sw.wait()
        if firmware_reset(img, text, ended):
            continue
        # the TPM did not answer the loader's first reads (the loader then fails closed: with the UEFI
        # variable gone the floor is unreadable and no kernel starts – "floor-unreadable" in ci.sh on
        # .68). That is the host, not the loader: one more start on the same state, said in the log.
        # (also in the fault runs: none of their faults touches the anchor's reads, HW-9 C1)
        if busy_retries and TPM_UNUSABLE in text:
            busy_retries -= 1
            print("note  TPM: the swtpm did not answer the loader (busy machine) - started once more")
            continue
        # the firmware found no TPM at all (OVMF asks the swtpm once while it starts; on a busy host
        # it got no answer and installed no TCG2 protocol): the fault runs then hooked nothing and the
        # loader started unmeasured - HW-9 C1, four fail-closed checks red in the whole ci.sh on .68
        if busy_retries and NO_TCG2 in text:
            busy_retries -= 1
            print("note  TPM: the firmware saw no TPM (swtpm did not answer, busy machine) - started once more")
            continue
        break
    else:
        overloaded(img, 5)
    return text


# the loader's line when its first TPM reads fail (msg/anker.rs, Line::TpmError)
TPM_UNUSABLE = "TPM anchor of the rollback floor not usable"
# the line of the fault program (kernel/ultar-loader/src/fault.rs) when the firmware has no TCG2
NO_TCG2 = "TPM-FAULT: no TCG2 protocol"


def record(slot, root):
    """The slot record (USLM, 64 bytes) of `slot` ("a"/"b") naming the verity root `root` (32 bytes)."""
    r = bytearray(64)
    r[0:5] = b"USLM\x01"
    r[5] = "ab".index(slot)
    r[6] = 1
    r[8:40] = root
    r[60:64] = struct.pack("<I", zlib.crc32(bytes(r[:60])) & 0xFFFFFFFF)
    return bytes(r)


def with_record(img, slot, rec):
    """Writes the slot record `rec` of `slot` into ULTAR-BOOTCTL of the disk `img` (64/96 KiB)."""
    off, _ = sb.part(img, "ULTAR-BOOTCTL")
    with open(img, "r+b") as f:
        f.seek(off + (64 << 10) + (32 << 10) * "ab".index(slot))
        f.write(rec)


def pcr9_events(log):
    """[(digest, data)] of the EV_IPL events in PCR 9 the probe printed, and PCR 9 itself."""
    ev = re.findall(r"TPM-PROBE event pcr=00000009 type=0000000d sha256=([0-9a-f]{64}) data=(\S*)", log)
    m = re.search(r"TPM-PROBE pcr9-sha256=([0-9a-f]{64})", log)
    return ev, m.group(1) if m else None


def replay(digests):
    pcr = bytes(32)
    for d in digests:
        pcr = hashlib.sha256(pcr + bytes.fromhex(d)).digest()
    return pcr.hex()


def text_ok(ev):
    """A text event (slot, verity, options) carries its own data: digest = SHA-256 of the event data."""
    return hashlib.sha256(ev[1].replace("_", " ").encode()).hexdigest() == ev[0]


def tpm(vars_sb, loader_sb):
    if not shutil.which("swtpm"):
        print("skip  TPM measurement (swtpm missing)")
        return
    probe_src = os.path.join(W, "tpm-probe.efi")
    probe = image("probe-k7.efi", 7, src=probe_src)
    root = bytes(range(32))
    img = sb.build("t1-tpm", loader_sb, probe, sb.KERNEL, sb.table())
    with_record(img, "a", record("a", root))
    v = shutil.copy(vars_sb, os.path.join(W, "t1-vars.fd"))
    log = tpm_boot(img, v, r"TPM-PROBE: END", os.path.join(W, "tpm"), timeout=240)
    pe_len = os.path.getsize(probe) - 256  # the start-image trailer (UKS2)
    digest = hashlib.sha256(open(probe, "rb").read()[:pe_len]).hexdigest()
    ev, pcr = pcr9_events(log)
    names = [e[1].split("_")[0] for e in ev]
    check("TPM: the loader logged slot entry, verity root, kernel and load options in PCR 9, in this order (EV_IPL)",
          names == ["ultar:slot:a", "ultar:verity:a", "ultar:kernel-a:v7", "ultar:options"], f"{names} {log[-400:]}")
    check("TPM: the kernel's digest is SHA-256 of the started image", len(ev) == 4 and ev[2][0] == digest, digest)
    check("TPM: slot event names the table entry of the confirmed start",
          len(ev) == 4 and ev[0][1] == "ultar:slot:a_bootable=1_successful=1_trial=0_confirmed=1", str(ev[:1]))
    check("TPM: verity event names the root of the slot record", len(ev) == 4
          and ev[1][1] == "ultar:verity:a_root=" + root.hex(), str(ev[1:2]))
    opts = ev[3][1] if len(ev) == 4 else ""
    check("TPM: options event = the load options with the floor, without the time stamp",
          "_ultar.slot=a_" in opts and opts.endswith("_ultar.floor=7") and "loader_tsc" not in opts, opts)
    check("TPM: every text event's digest is SHA-256 of its event data",
          len(ev) == 4 and all(text_ok(e) for e in (ev[0], ev[1], ev[3])), str(ev))
    check("TPM: PCR 9 = the four events replayed from 0", pcr is not None and pcr == replay([e[0] for e in ev]),
          f"{pcr} != {replay([e[0] for e in ev])}")
    # the same disk, a regular start that does not raise the floor, once with floor 0 and once with floor 5 in the
    # variable store: only the options event differs, and so does PCR 9
    base = sb.build("t2-tpm", loader_sb, probe, sb.KERNEL, sb.table(a="b"))
    runs = []
    for n, fl in ((2, 0), (3, 5)):
        disk = shutil.copy(base, os.path.join(W, f"t{n}-disk.img"))
        vv = with_floor(vars_sb, os.path.join(W, f"t{n}-vars.fd"), 3, fl) if fl else shutil.copy(
            vars_sb, os.path.join(W, f"t{n}-vars.fd"))
        runs.append(pcr9_events(tpm_boot(disk, vv, r"TPM-PROBE: END", os.path.join(W, f"tpm{n}"), timeout=240)))
    (e0, p0), (e5, p5) = runs
    check("TPM: another floor handed to the kernel gives another options event and another PCR 9",
          len(e0) == 4 and len(e5) == 4 and e0[3][1].endswith("ultar.floor=0") and e5[3][1].endswith("ultar.floor=5")
          and e0[:3] == e5[:3] and e0[3][0] != e5[3][0] and p0 is not None and p5 is not None and p0 != p5,
          f"{e0} {e5} {p0} {p5}")
    check("TPM: ... the regular start without confirmation is measured as such", len(e0) == 4
          and e0[0][1] == "ultar:slot:a_bootable=1_successful=0_trial=0_confirmed=0"
          and e0[1][1] == "ultar:verity:a_root=unknown", str(e0[:2]))


def fault_disk(name, fault_sb, loader_sb, mode, ka, kb, tbl, rescue=None):
    """A disk whose BOOTX64.EFI is tpm-fault (db-signed): it makes the firmware's TCG2 protocol fail as `mode` says
    (FAULT.TXT) and starts the unchanged loader from \\EFI\\ULTAR\\LOADER.EFI."""
    img = sb.build(name, fault_sb, ka, kb, tbl, rescue)
    off, _ = sb.part(img, "ULTAR-EFI")
    txt = os.path.join(W, name, "fault.txt")
    open(txt, "w").write(mode + "\n")
    for src, dst in ((loader_sb, "::/EFI/ULTAR/LOADER.EFI"), (txt, "::/EFI/ULTAR/FAULT.TXT")):
        subprocess.run(["mcopy", "-i", f"{img}@@{off}", src, dst], check=True)
    return img


def measure_refused(log, what, event):
    return f"{what} not started - TPM measurement failed ({event}" in log


def tpm_fault(vars_sb, loader_sb):
    """B-09 fail-closed: with a TPM an image whose measurement failed is not started; the other slot and the rescue
    image are tried, each measured on its own; firmware without a TPM present starts unmeasured."""
    if not shutil.which("swtpm"):
        print("skip  TPM fail-closed (swtpm missing)")
        return
    fault_sb = authenticode(os.path.join(W, "tpm-fault.efi"), os.path.join(W, "tpm-fault-sb.efi"))
    k7, r7 = image("fa-k7.efi", 7), image("fa-r7.efi", 7, role="rescue")
    until = r"no system slot can be started|\[boot\] (slot [ab]|RETTUNGSMODUS)"
    dev = "0x8000000000000007"  # EFI_DEVICE_ERROR

    def run(n, mode, ka, kb, tbl, rescue=None):
        img = fault_disk(f"fa{n}", fault_sb, loader_sb, mode, ka, kb, tbl, rescue)
        log = tpm_boot(img, shutil.copy(vars_sb, os.path.join(W, f"fa{n}-vars.fd")), until,
                       os.path.join(W, f"tpm-fa{n}"), timeout=240)
        # hooked only when the fault program changed the firmware's TPM (not "no TCG2 protocol")
        return log, f"TPM-FAULT: {mode}" in log and "TPM-FAULT: not set" not in log

    # 1) the kernel's measurement fails: kernel-a not started, RESCUE.EFI (measured fine) starts
    log, hooked = run(1, "fail ultar:kernel-a", k7, sb.KERNEL, sb.table(), r7)
    check("TPM fail-closed: kernel measurement failed - kernel-a not started, the rescue image starts", hooked
          and measure_refused(log, "kernel-a", f"ultar:kernel-a:v7 {dev}") and "[boot] slot a" not in log
          and "[boot] RETTUNGSMODUS" in log, log[-500:])
    # 2) slot entry of A fails: A not started (an attempt as any refusal), the confirmed B starts
    log, hooked = run(2, "fail ultar:slot:a", k7, k7, sb.table(a="bs", b="bs"))
    check("TPM fail-closed: slot entry of A not measured - A not started, the confirmed slot B starts", hooked
          and measure_refused(log, "kernel-a", f"ultar:slot:a {dev}") and "[boot] slot a" not in log
          and "[boot] slot b" in log, log[-500:])
    # 3) every options measurement fails: both slots (image loaded, then unloaded) and RESCUE.EFI refused
    log, hooked = run(3, "fail ultar:options", k7, k7, sb.table(a="bs", b="bs"), r7)
    check("TPM fail-closed: load options not measured - kernel-a, kernel-b and RESCUE.EFI not started", hooked
          and all(measure_refused(log, w, f"ultar:options {dev}") for w in ("kernel-a", "kernel-b", "RESCUE.EFI"))
          and "[boot]" not in log and "starting rescue mode" not in log
          and "no system slot can be started" in log, log[-600:])
    # 4) every measurement fails (a broken TPM): nothing starts, the loader returns to the firmware
    log, hooked = run(4, "fail ultar:", k7, sb.KERNEL, sb.table(), r7)
    check("TPM fail-closed: no measurement succeeds - neither kernel nor RESCUE.EFI starts, back to the firmware",
          hooked and measure_refused(log, "kernel-a", "ultar:slot:a") and measure_refused(log, "RESCUE.EFI",
                                                                                        "ultar:rescue:v7")
          and "[boot]" not in log and "no system slot can be started" in log, log[-600:])
    # 5) PCR extended but the event log full: the start goes on with a line
    log, hooked = run(5, "full ultar:kernel-a", k7, sb.KERNEL, sb.table())
    check("TPM fail-closed: event log full (PCR extended) - the start goes on with a line", hooked
          and "TPM event log full, PCR 9 extended, the start goes on: ultar:kernel-a:v7" in log
          and "[boot] slot a" in log, log[-500:])
    # 6) firmware with the protocol but no TPM present (switched off in its setup): not measured, starts
    log, hooked = run(6, "absent", k7, sb.KERNEL, sb.table())
    check("TPM fail-closed: no TPM present (protocol installed) - not measured, kernel-a starts", hooked
          and "[boot] slot a" in log and "TPM measurement failed" not in log, log[-500:])


def tpm_floor_of(st):
    """The floor in the TPM state `st`, or None (with a line why) when the swtpm cannot be asked."""
    try:
        with tpmnv.Tpm(st) as t:
            return t.floor()
    except tpmnv.TpmError as e:
        print(f"note  TPM state {os.path.basename(st)}: {e}")
        return None


def tpm_remove(st):
    """Removes the floor's NV indices from the TPM state `st`: the response codes, or None (with a line why)."""
    try:
        with tpmnv.Tpm(st) as tp:
            return tp.remove()
    except tpmnv.TpmError as e:
        print(f"note  TPM state {os.path.basename(st)}: {e}")
        return None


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
    removed = tpm_remove(st)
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


def cut_boot(img, vars_, st, cut, timeout=120):
    """A start whose power goes after the `cut`-th TPM command that changes NV memory (tpmschnitt.py):
    (the commands carried out, True when the cut was reached, serial log)."""
    os.makedirs(st, exist_ok=True)
    sock = os.path.join(st, "sock")
    for _ in range(4):
        for s in (sock, sock + ".tpm"):
            if os.path.exists(s):
                os.unlink(s)
        sw = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={st}", "--ctrl",
                               f"type=unixio,path={sock}", "--flags", "startup-clear", "--terminate"],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        qemu = []
        try:
            for _ in range(300):
                if os.path.exists(sock) or sw.poll() is not None:
                    break
                time.sleep(0.1)
            cutter = tpmschnitt.with_cut(sock, cut, lambda: qemu[0].kill())
            log, ended = boot_once(img, vars_, r"\[boot\] slot [ab]|no system slot", CODE_SB, True, sock, timeout,
                                   qemu.append)
            cutter.close()
        finally:
            sw.kill()
            sw.wait()
        if cutter.done or not firmware_reset(img, log, ended):
            break
    return cutter.seen, cutter.done, log


def floor_cut(vars_sb, loader_sb):
    """The power goes between any two TPM commands of a start (OFFEN-PLAN 7.26, 7.17): the next start repairs what is
    half made, starts the confirmed kernel, and an older one is refused. Three starts that change the TPM: a new device
    whose first release is 9010 (the base is replaced, not counted up), the next release (increments), and an anchor
    whose counter was removed."""
    if not shutil.which("swtpm"):
        print("skip  power cut while the floor rises (swtpm missing)")
        return
    k1, k2, old = image("c-k1.efi", 9010), image("c-k2.efi", 9012), image("c-old.efi", 9009)
    img1 = sb.build("c1", loader_sb, k1, sb.KERNEL, sb.table())
    img2 = sb.build("c2", loader_sb, k2, sb.KERNEL, sb.table())
    imgo = sb.build("c3", loader_sb, old, old, sb.table(a="bs", b="bs"))
    empty_v, empty_st = shutil.copy(vars_sb, os.path.join(W, "c-vars0.fd")), os.path.join(W, "c-tpm0")
    used_v, used_st = shutil.copy(empty_v, os.path.join(W, "c-vars1.fd")), os.path.join(W, "c-tpm1")
    log = tpm_boot(img1, used_v, r"\[boot\] slot a", used_st)
    t = tpm_floor_of(used_st)
    check("floor cut: a new device has 9010 in the TPM after its first confirmed start", t is not None
          and t["floor"] == 9010 and floor_var(used_v) == (3, 9010), f"{t} {floor_var(used_v)} {log[-300:]}")
    lost_v, lost_st = shutil.copy(used_v, os.path.join(W, "c-vars2.fd")), os.path.join(W, "c-tpm2")
    shutil.copytree(used_st, lost_st, ignore=shutil.ignore_patterns("sock*", ".lock"))
    with tpmnv.Tpm(lost_st) as tp:
        tp.remove_one(tpmnv.COUNTER)
    for what, img, v0, st0, version, wanted in (
            # a new device: nine for the floor, three for the machine's own key (kernel, efi/idkey.rs)
            ("new device", img1, empty_v, empty_st, 9010, 12), ("next release", img2, used_v, used_st, 9012, 2),
            ("counter removed", img2, lost_v, lost_st, 9012, 8)):
        floor_cut_at_each(what, img, imgo, v0, st0, version, wanted)


def floor_cut_at_each(what, img, imgo, v0, st0, version, wanted):
    """`floor_cut` for one start: cut at 0, 1, 2 … until it runs to its end; `wanted` = the commands it has."""
    bad, cuts, seen = [], 0, []
    for cut in range(100):
        v, st = os.path.join(W, "c-vars.fd"), os.path.join(W, "c-tpm")
        shutil.rmtree(st, ignore_errors=True)
        shutil.copy(v0, v)
        if os.path.isdir(st0):
            shutil.copytree(st0, st, ignore=shutil.ignore_patterns("sock*", ".lock"))
        seen, done, log = cut_boot(img, v, st, cut)
        if not done:
            break
        cuts += 1
        stored = (floor_var(v) or (0, 0))[1]
        if stored == version:  # confirmed before the cut: an older kernel must not start any more
            log = tpm_boot(imgo, v, r"\[boot\] slot [ab]|no system slot", st)
            if "[boot] slot" in log or not older(log, "kernel-a"):
                bad.append(f"cut {cut} after {seen}: an older kernel started: {log[-300:]}")
        log = tpm_boot(img, v, r"\[boot\] slot a|no system slot", st)
        t = tpm_floor_of(st)
        if "[boot] slot a" not in log or floor_var(v) != (3, version) or not t or t["floor"] != version:
            bad.append(f"cut {cut} after {seen}: {t} {floor_var(v)} {log[-300:]}")
    check(f"floor cut, {what}: {cuts} cuts, each next start has floor {version} in both halves, older refused",
          not bad and cuts == wanted + 1, f"cuts {cuts}, wanted {wanted + 1}, commands {seen}; " + " | ".join(bad))


def run():
    vars_sb = os.path.join(W, "vars-sb.fd")
    subprocess.run(["bash", SB, "vars", KEYS, vars_sb], check=True, stdout=subprocess.DEVNULL)
    loader_sb = authenticode(os.path.join(W, "loader-labor.efi"), os.path.join(W, "loader-labor-sb.efi"))
    # SB_NUR=<part,…> runs only these parts (a local run; the CI runs all)
    only = [p for p in os.environ.get("SB_NUR", "").split(",") if p]
    for name, part in (("secure_boot", lambda: secure_boot(vars_sb, loader_sb)),
                       ("sb_lebenszyklus", lambda: sb_lebenszyklus(loader_sb)),
                       ("sb_auth", lambda: sb_auth(loader_sb)),
                       ("release_chain", lambda: release_chain(vars_sb)), ("rollback", rollback),
                       ("system_floor", system_floor), ("tpm", lambda: tpm(vars_sb, loader_sb)),
                       ("tpm_fault", lambda: tpm_fault(vars_sb, loader_sb)),
                       ("tpm_anchor", lambda: tpm_anchor(vars_sb, loader_sb)),
                       ("floor_cut", lambda: floor_cut(vars_sb, loader_sb))):
        if not only or name in only:
            part()
    n, bad_n = len(sb.RESULTS), sb.RESULTS.count(False)
    print(f"SECUREBOOT: ALLES OK ({n} checks)" if bad_n == 0 else f"SECUREBOOT: FEHLER ({bad_n} of {n} checks)")
    return 0 if bad_n == 0 else 1


if __name__ == "__main__":
    sys.exit(run())
