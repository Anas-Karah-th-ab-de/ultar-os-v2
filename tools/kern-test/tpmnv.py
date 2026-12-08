#!/usr/bin/env python3
"""The loader's TPM NV indices of the rollback floor, read and removed from the host between two starts
(tools/kern-test/secureboot.py; docs/integration/boot-ab.md, kernel/ultar-loader/src/tpm.rs).

A swtpm is started on the test's TPM state directory with a server socket; raw TPM 2.0 commands go over it
(the same bytes the loader marshals). No tpm2-tools needed."""
import os, socket, struct, subprocess, tempfile, time

COUNTER, BASE = 0x0180554C, 0x0180554D
RH_OWNER, RS_PW = 0x40000001, 0x40000009
AUTH = struct.pack(">IIHBH", 9, RS_PW, 0, 0, 0)  # empty password session


def _cmd(tag, code, body):
    return struct.pack(">HII", tag, 10 + len(body), code) + body


class Tpm:
    """A swtpm on `state` (a directory used by the QEMU starts) for the length of a `with` block."""

    def __init__(self, state):
        self.state = state

    def __enter__(self):
        self.dir = tempfile.mkdtemp(prefix="tpmnv.")
        srv, ctl = os.path.join(self.dir, "srv"), os.path.join(self.dir, "ctl")
        self.p = subprocess.Popen(["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={self.state}",
                                   "--server", f"type=unixio,path={srv}", "--ctrl", f"type=unixio,path={ctl}",
                                   "--flags", "not-need-init,startup-clear"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            if os.path.exists(srv):
                break
            time.sleep(0.05)
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(srv)
        return self

    def __exit__(self, *exc):
        self.s.close()
        self.p.terminate()
        self.p.wait()
        subprocess.run(["rm", "-rf", self.dir])

    def send(self, cmd):
        self.s.sendall(cmd)
        resp = self.s.recv(4096)
        while len(resp) < 6 or len(resp) < struct.unpack_from(">I", resp, 2)[0]:
            resp += self.s.recv(4096)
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

    def remove(self):
        """Undefines both indices (owner authorization, empty): what root can do in a running system."""
        out = []
        for index in (COUNTER, BASE):
            rc, _ = self.send(_cmd(0x8002, 0x122, struct.pack(">II", RH_OWNER, index) + AUTH))
            out.append(rc)
        return out
