#!/usr/bin/env python3
"""Dumps block data from a Minecraft 1.8.9 Anvil world into a compact file.

This is a *verification* tool: it reads the world a vanilla 1.8.9 server wrote
and produces ground truth for `tests/vanilla_match.rs` to compare against. It
contains no Minecraft code; it parses the on-disk format, which is public and
documented (region files are described in the Minecraft Wiki's "Region file
format" and "Chunk format" pages).

Output layout (little-endian), so Rust can read it without a NBT library:

    magic      8 bytes   b"RSCWREF1"
    seed       i64
    count      i32
    for each chunk:
        chunk_x  i32
        chunk_z  i32
        blocks   65536 x u16   -- id << 4 | meta, index (y << 8) | (z << 4) | x
        biomes    256 x u8     -- index (z << 4) | x

Usage:
    python3 tools/dump_reference.py <world-dir> <out-file>
"""

import gzip
import io
import os
import struct
import sys
import zlib


class Reader:
    """A minimal NBT reader for the tags a 1.8 chunk uses."""

    def __init__(self, data):
        self.data = data
        self.pos = 0

    def u1(self):
        value = self.data[self.pos]
        self.pos += 1
        return value

    def i1(self):
        value = struct.unpack(">b", self.data[self.pos:self.pos + 1])[0]
        self.pos += 1
        return value

    def u2(self):
        value = struct.unpack(">H", self.data[self.pos:self.pos + 2])[0]
        self.pos += 2
        return value

    def i2(self):
        value = struct.unpack(">h", self.data[self.pos:self.pos + 2])[0]
        self.pos += 2
        return value

    def i4(self):
        value = struct.unpack(">i", self.data[self.pos:self.pos + 4])[0]
        self.pos += 4
        return value

    def i8(self):
        value = struct.unpack(">q", self.data[self.pos:self.pos + 8])[0]
        self.pos += 8
        return value

    def f4(self):
        value = struct.unpack(">f", self.data[self.pos:self.pos + 4])[0]
        self.pos += 4
        return value

    def f8(self):
        value = struct.unpack(">d", self.data[self.pos:self.pos + 8])[0]
        self.pos += 8
        return value

    def string(self):
        length = self.u2()
        value = self.data[self.pos:self.pos + length].decode("utf-8", "replace")
        self.pos += length
        return value

    def payload(self, tag):
        if tag == 1:
            return self.i1()
        if tag == 2:
            return self.i2()
        if tag == 3:
            return self.i4()
        if tag == 4:
            return self.i8()
        if tag == 5:
            return self.f4()
        if tag == 6:
            return self.f8()
        if tag == 7:
            length = self.i4()
            value = self.data[self.pos:self.pos + length]
            self.pos += length
            return value
        if tag == 8:
            return self.string()
        if tag == 9:
            element = self.u1()
            length = self.i4()
            items = [self.payload(element) for _ in range(length)]
            return items
        if tag == 10:
            compound = {}
            while True:
                child = self.u1()
                if child == 0:
                    return compound
                name = self.string()
                compound[name] = self.payload(child)
        if tag == 11:
            length = self.i4()
            values = struct.unpack(">%di" % length, self.data[self.pos:self.pos + 4 * length])
            self.pos += 4 * length
            return list(values)
        if tag == 12:
            length = self.i4()
            values = struct.unpack(">%dq" % length, self.data[self.pos:self.pos + 8 * length])
            self.pos += 8 * length
            return list(values)
        raise ValueError("unknown NBT tag %d" % tag)

    def root(self):
        tag = self.u1()
        if tag != 10:
            raise ValueError("expected a compound root, got %d" % tag)
        self.string()
        return self.payload(tag)


def read_region(path):
    """Yields (chunk_x, chunk_z, level_compound) for every chunk in a region."""
    with open(path, "rb") as handle:
        blob = handle.read()
    if len(blob) < 8192:
        return
    for index in range(1024):
        entry = struct.unpack(">I", blob[index * 4:index * 4 + 4])[0]
        offset = (entry >> 8) * 4096
        sectors = entry & 0xFF
        if offset == 0 or sectors == 0:
            continue
        length = struct.unpack(">I", blob[offset:offset + 4])[0]
        if length == 0:
            continue
        compression = blob[offset + 4]
        payload = blob[offset + 5:offset + 4 + length]
        if compression == 1:
            raw = gzip.decompress(payload)
        elif compression == 2:
            raw = zlib.decompress(payload)
        else:
            continue
        root = Reader(raw).root()
        level = root.get("Level")
        if level is None:
            continue
        yield level["xPos"], level["zPos"], level


def chunk_blocks(level):
    """Returns (65536 blocks as id<<4|meta, 256 biome ids)."""
    blocks = [0] * 65536
    for section in level.get("Sections", []):
        section_y = section["Y"]
        if section_y < 0 or section_y > 15:
            continue
        data = section.get("Blocks")
        if data is None:
            continue
        meta = section.get("Data", b"\x00" * 2048)
        # 1.8 Anvil packs nibble arrays low-nibble-first per byte.
        for i in range(4096):
            block_id = data[i]
            if block_id == 0:
                continue
            nibble = meta[i >> 1]
            value = nibble & 0x0F if (i & 1) == 0 else (nibble >> 4) & 0x0F
            # Section index is (y << 8) | (z << 4) | x within the section; the
            # chunk index is the same shape with the section added to y.
            y = (i >> 8) + section_y * 16
            z = (i >> 4) & 15
            x = i & 15
            blocks[(y << 8) | (z << 4) | x] = (block_id << 4) | value
    biomes = list(level.get("Biomes", b"\x00" * 256))
    if len(biomes) < 256:
        biomes = biomes + [0] * (256 - len(biomes))
    return blocks, biomes


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 1
    world_dir = sys.argv[1]
    out_path = sys.argv[2]
    region_dir = os.path.join(world_dir, "region")
    if not os.path.isdir(region_dir):
        print("no region directory in %s" % world_dir, file=sys.stderr)
        return 1

    # The seed lives in level.dat, gzip-compressed.
    with gzip.open(os.path.join(world_dir, "level.dat"), "rb") as handle:
        level_dat = Reader(handle.read()).root()
    seed = level_dat["Data"]["RandomSeed"]

    chunks = []
    for name in sorted(os.listdir(region_dir)):
        if not name.endswith(".mca"):
            continue
        for chunk_x, chunk_z, level in read_region(os.path.join(region_dir, name)):
            blocks, biomes = chunk_blocks(level)
            chunks.append((chunk_x, chunk_z, blocks, biomes))

    chunks.sort(key=lambda chunk: (chunk[0], chunk[1]))
    with open(out_path, "wb") as out:
        out.write(b"RSCWREF1")
        out.write(struct.pack("<q", seed))
        out.write(struct.pack("<i", len(chunks)))
        for chunk_x, chunk_z, blocks, biomes in chunks:
            out.write(struct.pack("<ii", chunk_x, chunk_z))
            out.write(struct.pack("<65536H", *blocks))
            out.write(bytes(biomes))

    print("seed %d, %d chunks -> %s (%.1f MiB)"
          % (seed, len(chunks), out_path, os.path.getsize(out_path) / 1048576.0))
    return 0


if __name__ == "__main__":
    sys.exit(main())
