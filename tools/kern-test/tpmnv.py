#!/usr/bin/env python3
"""The loader's TPM NV indices of the rollback floor, read and removed from the host between two starts
(tools/kern-test/secureboot.py; docs/archiv/integration/boot-ab.md, kernel/ultar-loader/src/tpm.rs).

A swtpm is started on the test's TPM state directory with a server socket; raw TPM 2.0 commands go over it
(the same bytes the loader marshals). No tpm2-tools needed.

    tpmnv.py --geraet [least floor]   what the loader left in the TPM of this computer, read under its Linux (root,
                                      /dev/tpmrm0): only reads. OFFEN-PLAN 7.26, last line "TPM-ANKER: ALLES OK (…)"
    tpmnv.py --selbsttest             the same reading on a swtpm: made as the loader does it, foreign, taken away"""
import os, socket, struct, subprocess, sys, tempfile, time

COUNTER, BASE = 0x0180554C, 0x0180554D
RH_OWNER, RS_PW = 0x40000001, 0x40000009
AUTH = struct.pack(">IIHBH", 9, RS_PW, 0, 0, 0)  # empty password session


# seconds a swtpm may take for one answer
TIMEOUT = 30


class TpmError(Exception):
    """The swtpm could not be reached or did not answer."""


def _cmd(tag, code, body):
    return struct.pack(">HII", tag, 10 + len(body), code) + body


class Tpm:
    """A swtpm on `state` (a directory used by the QEMU starts) for the length of a `with` block."""

    def __init__(self, state):
        self.state = state

    def __enter__(self):
        self.dir = tempfile.mkdtemp(prefix="tpmnv.")
        srv, ctl = os.path.join(self.dir, "srv"), os.path.join(self.dir, "ctl")
        self.err = open(os.path.join(self.dir, "swtpm.err"), "w+")
        self.p = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={self.state}",
                                   "--server", f"type=unixio,path={srv}", "--ctrl", f"type=unixio,path={ctl}",
                                   "--flags", "not-need-init,startup-clear"],
                                  stdout=subprocess.DEVNULL, stderr=self.err)
        for _ in range(100):
            if os.path.exists(srv) or self.p.poll() is not None:
                break
            time.sleep(0.05)
        self.s = socket.socket(socket.AF_UNIX)
        # a swtpm that does not answer ends the test with a reason instead of holding it for hours
        # (HW-7 C15 on Ubuntu 26.10 with swtpm 0.10.1: SMP=8 waited 3 h 38 min here)
        self.s.settimeout(TIMEOUT)
        try:
            self.s.connect(srv)
        except OSError as e:
            why = f"swtpm socket not reachable: {e}; {self.stderr()}"
            self._exit()
            raise TpmError(why) from e
        return self

    def stderr(self):
        self.err.flush()
        self.err.seek(0)
        text = self.err.read().strip().replace("\n", " | ")
        return f"swtpm: {text[-300:]}" if text else "swtpm said nothing"

    def __exit__(self, *exc):
        self._exit()

    def _exit(self):
        self.s.close()
        self.p.terminate()
        try:
            self.p.wait(timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            self.p.kill()
            self.p.wait()
        self.err.close()
        subprocess.run(["rm", "-rf", self.dir])

    def send(self, cmd):
        """(response code, response) of one command; `TpmError` when the swtpm closes or stays silent."""
        resp = b""
        try:
            self.s.sendall(cmd)
            while len(resp) < 6 or len(resp) < struct.unpack_from(">I", resp, 2)[0]:
                chunk = self.s.recv(4096)
                if not chunk:  # closed: recv returns b"" for ever (the loop spun before)
                    raise TpmError(f"swtpm closed the connection after {len(resp)} bytes; {self.stderr()}")
                resp += chunk
        except OSError as e:
            raise TpmError(f"swtpm did not answer within {TIMEOUT} s ({e}); {self.stderr()}") from e
        return struct.unpack_from(">I", resp, 6)[0], resp

    def public(self, index):
        """(attributes, data size) of `index`, or None when it is not defined."""
        rc, r = self.send(_cmd(0x8001, 0x169, struct.pack(">I", index)))
        if rc != 0:
            return None
        policy = struct.unpack_from(">H", r, 22)[0]
        return struct.unpack_from(">I", r, 18)[0], struct.unpack_from(">H", r, 24 + policy)[0]

    def read(self, index):
        rc, r = self.send(_cmd(0x8002, 0x14E, struct.pack(">II", index, index) + AUTH + struct.pack(">HH", 8, 0)))
        return struct.unpack_from(">Q", r, 16)[0] if rc == 0 else None

    def floor(self):
        """counter − base (mod 2^64) and the attributes, or None when an index is missing or unreadable."""
        pc, pb = self.public(COUNTER), self.public(BASE)
        c, b = self.read(COUNTER), self.read(BASE)
        if None in (pc, pb, c, b):
            return None
        return {"floor": (c - b) % 2**64, "counter": c, "base": b, "counter_attrs": pc[0], "base_attrs": pb[0]}

    def provision(self, floor):
        """Both indices as the loader makes them, so that the TPM's floor is `floor` (a used machine)."""
        common = 1 << 2 | 1 << 17 | 1 << 18 | 1 << 25  # AUTHWRITE, OWNERREAD, AUTHREAD, NO_DA
        def ok(what, code, body):
            rc, _ = self.send(_cmd(0x8002, code, body))
            if rc:
                raise TpmError(f"{what}: {rc:#x}")
        def define(index, attrs):
            public = struct.pack(">IHIHH", index, 0x000B, attrs, 0, 8)
            ok("define", 0x12A, struct.pack(">I", RH_OWNER) + AUTH + struct.pack(">HH", 0, len(public)) + public)
        both = lambda index: struct.pack(">II", index, index) + AUTH
        define(COUNTER, common | 1 << 4)
        ok("increment", 0x134, both(COUNTER))
        define(BASE, common | 1 << 13)
        base = (self.read(COUNTER) - floor) % 2**64
        ok("write", 0x137, both(BASE) + struct.pack(">HQH", 8, base, 0))
        ok("lock", 0x138, both(BASE))

    def remove(self):
        """Undefines both indices (owner authorization, empty): what root can do in a running system."""
        return [self.remove_one(index) for index in (COUNTER, BASE)]

    def remove_one(self, index):
        """Undefines `index`: the response code."""
        return self.send(_cmd(0x8002, 0x122, struct.pack(">II", RH_OWNER, index) + AUTH))[0]

    def maker(self):
        """Who made the TPM, four letters (TPM_PT_MANUFACTURER): INTC is Intel PTT, IBM a swtpm."""
        rc, r = self.send(_cmd(0x8001, 0x17A, struct.pack(">III", 6, 0x105, 1)))
        return r[23:27].decode("latin-1").strip("\0 ") if rc == 0 else "?"


class Device(Tpm):
    """The TPM of this computer through the kernel's resource manager."""

    def __init__(self, path="/dev/tpmrm0"):
        self.path = path

    def __enter__(self):
        try:
            self.fd = os.open(self.path, os.O_RDWR)
        except OSError as e:
            raise TpmError(f"{self.path}: {e.strerror}") from e
        return self

    def _exit(self):
        os.close(self.fd)

    def send(self, cmd):
        os.write(self.fd, cmd)
        resp = os.read(self.fd, 4096)
        return struct.unpack_from(">I", resp, 6)[0], resp


# the attributes as the loader makes them (tpm.rs): AUTHWRITE, OWNERREAD, AUTHREAD, NO_DA; the counter grows only, the base
# is locked for good; both written
COMMON, WRITTEN = 1 << 2 | 1 << 17 | 1 << 18 | 1 << 25, 1 << 29
COUNTER_ATTRS, BASE_ATTRS = COMMON | 1 << 4 | WRITTEN, COMMON | 1 << 13 | 1 << 11 | WRITTEN


def bericht(tpm, least=1):
    """Reads and judges the anchor; whether it is the loader's and holds at least `least`."""
    maker, f = tpm.maker(), tpm.floor()
    print(f"      TPM of {maker}")
    if f is None:
        print(f"FAIL  the loader's indices {COUNTER:#x} and {BASE:#x} are not both there (did the A/B loader ever start here?)")
        return False
    print(f"      counter {f['counter']} ({f['counter_attrs']:#x}), base {f['base']} ({f['base_attrs']:#x}), floor {f['floor']}")
    gut = True
    for was, stimmt in (("the counter is the loader's and can only grow", f["counter_attrs"] == COUNTER_ATTRS),
                        ("the base is written and locked for good", f["base_attrs"] == BASE_ATTRS),
                        (f"the floor is at least {least}", f["floor"] >= least)):
        print(("ok    " if stimmt else "FAIL  ") + was)
        gut = gut and stimmt
    print(f"TPM-ANKER: ALLES OK ({maker}, floor {f['floor']})" if gut else "TPM-ANKER: FEHLER")
    return gut


def selbsttest():
    with tempfile.TemporaryDirectory() as state:
        with Tpm(state) as t:
            assert not bericht(t), "an empty TPM"
            t.provision(9018)
            assert bericht(t, 9018) and not bericht(t, 9019), "the loader's anchor"
            t.remove_one(BASE)
            assert not bericht(t), "half of it"
            t.remove_one(COUNTER)
            for index, value in ((COUNTER, 99999), (BASE, 1)):  # somebody else's: ordinary indices anybody can write again
                public = struct.pack(">IHIHH", index, 0x000B, COMMON, 0, 8)
                made = t.send(_cmd(0x8002, 0x12A, struct.pack(">I", RH_OWNER) + AUTH + struct.pack(">HH", 0, len(public)) + public))[0]
                put = t.send(_cmd(0x8002, 0x137, struct.pack(">II", index, index) + AUTH + struct.pack(">HQH", 8, value, 0)))[0]
                assert (made, put) == (0, 0)
            assert t.floor()["floor"] == 99998 and not bericht(t), "foreign indices with a high floor"
    print("TPM-ANKER-SELBSTTEST: ALLES OK")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--selbsttest"]:
        selbsttest()
    elif sys.argv[1:2] == ["--geraet"]:
        try:
            with Device() as tpm:
                sys.exit(0 if bericht(tpm, int((sys.argv + ["1"])[2])) else 1)
        except TpmError as e:
            sys.exit(f"FAIL  {e}")
    else:
        sys.exit(__doc__)
