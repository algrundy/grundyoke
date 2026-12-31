#!/usr/bin/env python3
"""Send one DNS A query over UDP and exit 0 if anything answers.

install-sensor.sh uses it to prove that a query is inspected: it bypasses the
system resolver, so the packet goes to the named server from the calling user.
"""
import socket
import struct
import sys


def query(name, ident=0x4747):
    labels = b"".join(bytes([len(p)]) + p.encode() for p in name.split("."))
    header = struct.pack(">HHHHHH", ident, 0x0100, 1, 0, 0, 0)
    return header + labels + b"\0" + struct.pack(">HH", 1, 1)


def main():
    server, name = sys.argv[1], sys.argv[2]
    family = socket.AF_INET6 if ":" in server else socket.AF_INET
    with socket.socket(family, socket.SOCK_DGRAM) as sock:
        sock.settimeout(3)
        try:
            sock.sendto(query(name), (server, 53))
            sock.recvfrom(4096)
        except OSError as error:
            print(f"no answer for {name}: {error}")
            return 1
    print(f"answer for {name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
