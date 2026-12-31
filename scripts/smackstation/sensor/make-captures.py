#!/usr/bin/env python3
"""Write the captures test-rules.sh replays. Rerun after adding a rule."""
import importlib.util
import struct
from pathlib import Path

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("dns_query", here / "dns-query.py")
dns = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dns)


def checksum(data):
    if len(data) % 2:
        data += b"\0"
    total = sum(struct.unpack(f">{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xFFFF) + (total >> 16)
    return ~total & 0xFFFF


def udp_frame(payload, source="192.0.2.10", destination="192.0.2.1"):
    src = bytes(map(int, source.split(".")))
    dst = bytes(map(int, destination.split(".")))
    length = 8 + len(payload)
    udp = struct.pack(">HHHH", 40000, 53, length, 0)
    pseudo = src + dst + struct.pack(">BBH", 0, 17, length)
    udp = udp[:6] + struct.pack(">H", checksum(pseudo + udp + payload) or 0xFFFF)
    ip = struct.pack(">BBHHHBBH4s4s", 0x45, 0, 20 + length, 1, 0, 64, 17, 0, src, dst)
    ip = ip[:10] + struct.pack(">H", checksum(ip)) + ip[12:]
    ethernet = bytes.fromhex("020000000001" "020000000002" "0800")
    return ethernet + ip + udp + payload


def write(path, frames):
    data = struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, 1)
    for frame in frames:
        data += struct.pack("<IIII", 1_798_761_600, 0, len(frame), len(frame)) + frame
    path.write_bytes(data)


captures = here / "captures"
write(captures / "sid-1000001.pcap", [udp_frame(dns.query("ids-test.grundyoke.invalid"))])
write(captures / "clean.pcap", [udp_frame(dns.query("data.sec.gov"))])
print("captures written")
