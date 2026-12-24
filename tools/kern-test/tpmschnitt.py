#!/usr/bin/env python3
"""A power cut between two TPM commands (tools/kern-test/secureboot.py `floor_cut`, OFFEN-PLAN 7.26).

Stands between QEMU and a swtpm: QEMU's control connection goes through unchanged, the data socket QEMU hands
over on it (CMD_SET_DATAFD, a file descriptor in the message) is kept here, and the swtpm gets one of ours. The
commands that change the NV memory are counted; after the answer to the `cut`-th one (0: before the first is
passed on) `on_cut` is called - it kills QEMU, as a power cut would end the machine. The swtpm writes its NV
file before it answers, so the state on the disk is that of a TPM whose command was carried out."""
import os, select, socket, struct, threading

CHANGES = {0x122: "undefine", 0x12A: "define", 0x134: "increment", 0x137: "write", 0x138: "lock"}


def message(sock):
    """One whole TPM command or answer (its length stands in bytes 2 to 5), or b"" when the other side is gone."""
    data = b""
    while len(data) < 6 or len(data) < struct.unpack_from(">I", data, 2)[0]:
        try:
            chunk = sock.recv(65536)
        except OSError:
            return b""
        if not chunk:
            return b""
        data += chunk
    return data


class Cutter:
    """Listens on `listen` for QEMU and passes on to the swtpm at `swtpm`; `seen` = the changing commands."""

    def __init__(self, listen, swtpm, cut, on_cut):
        self.swtpm, self.cut, self.on_cut, self.seen, self.done = swtpm, cut, on_cut, [], False
        self.server = socket.socket(socket.AF_UNIX)
        self.server.bind(listen)
        self.server.listen(1)
        threading.Thread(target=self._control, daemon=True).start()

    def _control(self):
        try:
            qemu, _ = self.server.accept()
        except OSError:
            return
        tpm = socket.socket(socket.AF_UNIX)
        tpm.connect(self.swtpm)
        while True:
            for s in select.select([qemu, tpm], [], [])[0]:
                if s is qemu:
                    data, fds, _, _ = socket.recv_fds(qemu, 65536, 4)
                    if data and fds:
                        ours, theirs = socket.socketpair()
                        threading.Thread(target=self._data, args=(socket.socket(fileno=fds[0]), ours),
                                         daemon=True).start()
                        socket.send_fds(tpm, [data], [theirs.fileno()])
                        theirs.close()
                    elif data:
                        tpm.sendall(data)
                else:
                    data = tpm.recv(65536)
                    if data:
                        qemu.sendall(data)
                if not data:  # one side is gone: let the other end too
                    qemu.close()
                    tpm.close()
                    return

    def _data(self, qemu, tpm):
        while command := message(qemu):
            change = CHANGES.get(struct.unpack_from(">I", command, 6)[0])
            if change and len(self.seen) == self.cut:
                return self._stop()
            tpm.sendall(command)
            answer = message(tpm)
            if change:
                self.seen.append(change)
                if len(self.seen) == self.cut:
                    return self._stop()
            if not answer:
                return None
            qemu.sendall(answer)
        return None

    def _stop(self):
        self.done = True
        self.on_cut()

    def close(self):
        self.server.close()


def with_cut(sock, cut, on_cut):
    """Moves the swtpm's socket `sock` aside and listens in its place."""
    behind = sock + ".tpm"
    os.replace(sock, behind)
    return Cutter(sock, behind, cut, on_cut)
