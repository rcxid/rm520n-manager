#!/usr/bin/env python3
"""Minimal pure-Python OpenWrt LuCI po2lmo compiler (SFH hash + big-endian index)."""

import struct
import sys


def sfh_hash(data: bytes) -> int:
    """Paul Hsieh's SuperFastHash matching OpenWrt luci/modules/luci-base/src/po2lmo.c."""
    length = len(data)
    if length == 0:
        return 0
    h = length & 0xFFFFFFFF
    rem = length & 3
    n = length >> 2
    idx = 0

    for _ in range(n):
        h = (h + (data[idx] | (data[idx + 1] << 8))) & 0xFFFFFFFF
        tmp = (((data[idx + 2] | (data[idx + 3] << 8)) << 11) ^ h) & 0xFFFFFFFF
        h = ((h << 16) ^ tmp) & 0xFFFFFFFF
        h = (h + (h >> 11)) & 0xFFFFFFFF
        idx += 4

    if rem == 3:
        h = (h + (data[idx] | (data[idx + 1] << 8))) & 0xFFFFFFFF
        h = (h ^ ((h << 16) & 0xFFFFFFFF)) & 0xFFFFFFFF
        h = (h ^ (((data[idx + 2] if data[idx + 2] < 128 else data[idx + 2] - 256) << 18) & 0xFFFFFFFF)) & 0xFFFFFFFF
        h = (h + (h >> 11)) & 0xFFFFFFFF
    elif rem == 2:
        h = (h + (data[idx] | (data[idx + 1] << 8))) & 0xFFFFFFFF
        h = (h ^ ((h << 11) & 0xFFFFFFFF)) & 0xFFFFFFFF
        h = (h + (h >> 17)) & 0xFFFFFFFF
    elif rem == 1:
        b = data[idx] if data[idx] < 128 else data[idx] - 256
        h = (h + b) & 0xFFFFFFFF
        h = (h ^ ((h << 10) & 0xFFFFFFFF)) & 0xFFFFFFFF
        h = (h + (h >> 1)) & 0xFFFFFFFF

    h = (h ^ ((h << 3) & 0xFFFFFFFF)) & 0xFFFFFFFF
    h = (h + (h >> 5)) & 0xFFFFFFFF
    h = (h ^ ((h << 4) & 0xFFFFFFFF)) & 0xFFFFFFFF
    h = (h + (h >> 17)) & 0xFFFFFFFF
    h = (h ^ ((h << 25) & 0xFFFFFFFF)) & 0xFFFFFFFF
    h = (h + (h >> 6)) & 0xFFFFFFFF
    return h


def unescape_po(s: str) -> str:
    return (
        s.replace(r"\\", "\x00")
        .replace(r'\"', '"')
        .replace(r"\n", "\n")
        .replace(r"\t", "\t")
        .replace("\x00", "\\")
    )


def parse_po(path: str) -> list[tuple[str, str]]:
    entries: list[tuple[str, str]] = []
    mode = None
    msgid = ""
    msgstr = ""

    def flush():
        nonlocal msgid, msgstr
        if msgid and msgstr:
            entries.append((msgid, msgstr))
        msgid = ""
        msgstr = ""

    with open(path, encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            if line.startswith("msgid "):
                if mode == "msgstr":
                    flush()
                mode = "msgid"
                msgid = unescape_po(line[6:].strip()[1:-1])
            elif line.startswith("msgstr "):
                mode = "msgstr"
                msgstr = unescape_po(line[7:].strip()[1:-1])
            elif line.startswith('"') and line.endswith('"'):
                part = unescape_po(line[1:-1])
                if mode == "msgid":
                    msgid += part
                elif mode == "msgstr":
                    msgstr += part
    if mode == "msgstr":
        flush()
    return entries


def compile_lmo(po_path: str, lmo_path: str) -> int:
    entries = parse_po(po_path)
    payload = bytearray()
    index = []

    for msgid, msgstr in entries:
        key_bytes = msgid.encode("utf-8")
        val_bytes = msgstr.encode("utf-8")
        offset = len(payload)
        payload.extend(val_bytes)
        pad = (4 - (len(payload) % 4)) % 4
        if pad:
            payload.extend(b"\x00" * pad)
        index.append((sfh_hash(key_bytes), 0xFFFFFFFF, offset, len(val_bytes)))

    index.sort(key=lambda item: item[0])
    index_offset = len(payload)

    out = bytearray(payload)
    for entry in index:
        out.extend(struct.pack(">IIII", *entry))
    out.extend(struct.pack(">I", index_offset))

    with open(lmo_path, "wb") as f:
        f.write(out)
    return len(index)


def main():
    if len(sys.argv) != 3:
        print(f"usage: {sys.argv[0]} <input.po> <output.lmo>", file=sys.stderr)
        sys.exit(2)
    count = compile_lmo(sys.argv[1], sys.argv[2])
    print(f"compiled {count} entries -> {sys.argv[2]}")


if __name__ == "__main__":
    main()
