#!/usr/bin/env python3
"""A stand-in for the sound server `ultar-audiod`, for the check of the sound output of pages
in the runtime of the TV box (.github/workflows/tvbox-web-host.yml).

Takes one stream on a Unix socket, checks its hello (system/core/ultar-audio-stream: 16 bytes),
answers "open" (8 bytes) and counts the PCM that follows until the player closes the stream.

usage: sound-server.py SOCKET LEAST_BYTES [WAIT_SECONDS]

Ends with 0 when a stream with the hello of the sink (media, play, 48 kHz, stereo, volume
unchanged) brought at least LEAST_BYTES of PCM in whole frames; with 1 otherwise.
"""
import os
import socket
import struct
import sys

HELLO_LEN = 16
FRAME = 4  # two channels of 16 bits


def read_exactly(stream, count):
    data = b""
    while len(data) < count:
        part = stream.recv(count - len(data))
        if not part:
            break
        data += part
    return data


def wrong_hello(hello):
    """What is wrong with the hello, or None."""
    if len(hello) != HELLO_LEN:
        return f"{len(hello)} bytes instead of {HELLO_LEN}"
    magic, kind, direction, channels, echo, rate, volume, reserved = struct.unpack(
        "<4sBBBBIHH", hello
    )
    print(
        f"hello: magic {magic!r}, class {kind}, direction {direction}, {channels} channels, "
        f"echo cancel {echo}, {rate} Hz, volume {volume}, reserved {reserved}"
    )
    want = (b"UAS1", 0, 1, 2, 0, 48000, 1000, 0)
    have = (magic, kind, direction, channels, echo, rate, volume, reserved)
    return None if have == want else f"expected {want}"


def main():
    if len(sys.argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    path, least = sys.argv[1], int(sys.argv[2])
    wait = float(sys.argv[3]) if len(sys.argv) > 3 else 300.0
    if os.path.lexists(path):
        os.unlink(path)
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(path)
    os.chmod(path, 0o666)  # the player runs under another user id
    server.listen(1)
    server.settimeout(wait)
    try:
        stream, _ = server.accept()
    except socket.timeout:
        print(f"nobody asked for a stream within {wait:.0f} s")
        return 1
    stream.settimeout(wait)
    try:
        wrong = wrong_hello(read_exactly(stream, HELLO_LEN))
        if wrong:
            stream.sendall(b"UASR" + bytes([3, 0, 0, 0]))  # BadHello
            print(f"wrong hello: {wrong}")
            return 1
        stream.sendall(b"UASR" + bytes(4))  # Ok
        total = 0
        while True:
            part = stream.recv(65536)
            if not part:
                break
            total += len(part)
    except socket.timeout:
        print(f"the stream stood still for {wait:.0f} s")
        return 1
    print(f"pcm: {total} bytes, {total // FRAME} frames, {total / FRAME / 48000:.2f} s")
    if total % FRAME:
        print("the stream ended inside a frame")
        return 1
    if total < least:
        print(f"less than the {least} bytes expected")
        return 1
    print("sound-server: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
