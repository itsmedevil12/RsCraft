#!/usr/bin/env python3
"""Reads chunks straight out of the Anvil files, independently of the dump tool.

Written to check `tools/dump_reference.py` rather than to replace it: it parses the
region header, decompresses the chunk, walks the NBT itself and reports the section
layout. If this and the dump disagree about a block, the dump is wrong.

Usage:
    python3 tools/check_region.py <world-dir> <chunk-x> <chunk-z> [...]
"""

import gzip
import io
import struct
import sys
import zlib

TAG_END, TAG_BYTE, TAG_SHORT, TAG_INT, TAG_LONG, TAG_FLOAT, TAG_DOUBLE = 0, 1, 2, 3, 4, 5, 6
TAG_BYTE_ARRAY, TAG_STRING, TAG_LIST, TAG_COMPOUND = 7, 8, 9, 10


class Nbt:
    def __init__(self, data):
        self.data = data
        self.pos = 0

    def take(self, count):
        out = self.data[self.pos:self.pos + count]
        self.pos += count
        return out

    def u1(self):
        return struct.unpack(">B", self.take(1))[0]

    def u2(self):
        return struct.unpack(">H", self.take(2))[0]

    def i2(self):
        return struct.unpack(">h", self.take(2))[0]

    def i4(self):
        return struct.unpack(">i", self.take(4))[0]

    def i8(self):
        return struct.unpack(">q", self.take(8))[0]

    def text(self):
        return self.take(self.u2()).decode("utf-8", "replace")

    def payload(self, kind):
        if kind == TAG_BYTE:
            value = self.u1()
            return value - 256 if value > 127 else value
        if kind == TAG_SHORT:
            return self.i2()
        if kind == TAG_INT:
            return self.i4()
        if kind == TAG_LONG:
            return self.i8()
        if kind == TAG_FLOAT:
            return struct.unpack(">f", self.take(4))[0]
        if kind == TAG_DOUBLE:
            return struct.unpack(">d", self.take(8))[0]
        if kind == TAG_BYTE_ARRAY:
            return self.take(self.i4())
        if kind == 11:  # TAG_INT_ARRAY
            length = self.i4()
            return list(struct.unpack(">%di" % length, self.take(4 * length)))
        if kind == 12:  # TAG_LONG_ARRAY
            length = self.i4()
            return list(struct.unpack(">%dq" % length, self.take(8 * length)))
        if kind == TAG_STRING:
            return self.text()
        if kind == TAG_LIST:
            element = self.u1()
            length = self.i4()
            return [self.payload(element) for _ in range(length)]
        if kind == TAG_COMPOUND:
            out = {}
            while True:
                tag = self.u1()
                if tag == TAG_END:
                    return out
                name = self.text()
                out[name] = self.payload(tag)
        raise ValueError(f"tag {kind}")


def read_chunk(world, chunk_x, chunk_z):
    region_x, region_z = chunk_x >> 5, chunk_z >> 5
    path = f"{world}/region/r.{region_x}.{region_z}.mca"
    blob = open(path, "rb").read()
    index = (chunk_x & 31) + (chunk_z & 31) * 32
    entry = struct.unpack(">I", blob[index * 4:index * 4 + 4])[0]
    if entry == 0:
        return None
    sectors, count = entry >> 8, entry & 0xFF
    start = sectors * 4096
    length = struct.unpack(">I", blob[start:start + 4])[0]
    compression = blob[start + 4]
    raw = blob[start + 5:start + 4 + length]
    data = gzip.decompress(raw) if compression == 1 else zlib.decompress(raw)
    # The stream starts with the root tag's type byte and its (empty) name; the
    # payload parser expects to begin at the children, so skip the header first.
    reader = Nbt(data)
    reader.u1()
    reader.text()
    root = reader.payload(TAG_COMPOUND)
    level = root["Level"]
    sections = {}
    for section in level.get("Sections", []):
        y = section["Y"]
        blocks = section.get("Blocks")
        if blocks is None:
            continue
        add = section.get("Add")
        if isinstance(add, bytes):
            add = [struct.unpack(">i", b"\0\0\0" + add[i:i + 1])[0] for i in range(len(add))]
        sections[y] = (blocks, add)
    return {
        "path": path,
        "index": index,
        "sectors": (sectors, count),
        "sections": sections,
        "last_update": level.get("LastUpdate"),
        "inhabited": level.get("InhabitedTime"),
        "x_pos": level.get("xPos"),
        "z_pos": level.get("zPos"),
        "terrain_populated": level.get("TerrainPopulated"),
        "root_keys": sorted(level.keys()),
    }


def block_at(info, x, y, z):
    section = info["sections"].get(y >> 4)
    if section is None:
        return None
    blocks, add = section
    index = (y & 15) * 256 + z * 16 + x
    low = blocks[index]
    high = 0
    if add is not None:
        packed = add[index >> 1]
        high = (packed >> 4) & 15 if index & 1 else packed & 15
    return (high << 8) | low


def main():
    world = sys.argv[1]
    coords = [(int(sys.argv[i]), int(sys.argv[i + 1])) for i in range(2, len(sys.argv), 2)]
    for chunk_x, chunk_z in coords:
        info = read_chunk(world, chunk_x, chunk_z)
        print(f"\nchunk ({chunk_x}, {chunk_z})  {info['path']}  slot {info['index']}"
              if info else f"\nchunk ({chunk_x}, {chunk_z}) missing")
        if info is None:
            continue
        print(f"  header says xPos {info['x_pos']} zPos {info['z_pos']}  "
              f"sectors {info['sectors']}  LastUpdate {info['last_update']}  "
              f"InhabitedTime {info['inhabited']}  populated {info['terrain_populated']}")
        print(f"  section Ys: {sorted(info['sections'])}")
        for x, z in [(0, 0), (1, 1), (8, 8), (15, 15)]:
            column = [block_at(info, x, y, z) for y in range(0, 12)]
            print(f"  column x{x} z{z}: {column}")
        print(f"  level keys: {info['root_keys']}")


main()
