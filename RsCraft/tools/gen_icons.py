#!/usr/bin/env python3
"""Generate rscraft-items' icon table from the 1.8.9 client jar.

Inputs (gitignored): the client jar plus tools/data/icons.tsv, produced by
tools/probe/IconProbe.java (which runs RenderItem's own registerItems through a
recording ModelManager).

Output: RsCraft/crates/rscraft-items/src/generated_icons.rs

For every (item, damage) the probe gives us the ModelResourceLocation vanilla
would draw. This script resolves that model's parent chain out of the jar's
assets and turns it into one of:

  BlockCube  full unit cube: top/side/front texture and tint
  BlockModel non-cube 3D block model (stairs, fences, torches...)
  Flat       sprite model: layer0..layer4 with per-layer tint

No jar, asset or decompiled class is written to git: only the names and numbers.
"""

import json
import os
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
DATA = os.path.join(HERE, "data")
OUT = os.path.join(ROOT, "crates", "rscraft-items", "src", "generated_icons.rs")
MC = os.environ.get(
    "MC189_DIR",
    os.path.join(ROOT, "crates", "rscraft-worldgen", ".local", "mc189"),
)
JAR = os.path.join(MC, "client.jar")

CUBE_PARENTS = {
    "block/cube_all",
    "block/cube_bottom_top",
    "block/cube_column",
    "block/cube",
    "block/orientable",
    "block/orientable_with_bottom",
    "block/cube_mirrored_all",
    "block/cube_directional",
}

LEATHER_ARMOUR = set(range(298, 318))
LEAVES_BLOCKS = {18, 161}
GRASS_BLOCKS = {2, 31, 32, 175, 111, 106, 39, 40, 37, 38}


def rust(text):
    return json.dumps(text, ensure_ascii=True)


def load_blocks():
    names = {}
    for line in open(os.path.join(DATA, "mc189.tsv"), encoding="utf-8"):
        if not line.startswith("#blocks\t"):
            continue
        fields = line.rstrip("\n").split("\t")
        if fields[1] == "id":
            continue
        names[int(fields[1])] = fields[2].split(":", 1)[1]
    return names


class Models:
    def __init__(self, jar):
        self.zip = zipfile.ZipFile(jar)
        self.names = set(self.zip.namelist())
        self.cache = {}

    def read(self, name):
        if not name.endswith(".json"):
            name += ".json"
        path = "assets/minecraft/models/" + name
        if path not in self.names:
            return None
        if path not in self.cache:
            self.cache[path] = json.loads(self.zip.read(path))
        return self.cache[path]

    def load(self, name):
        name = name.split("#", 1)[0]
        if name.startswith("minecraft:"):
            name = name.split(":", 1)[1]
        if name.startswith(("block/", "item/")):
            folder, bare = name.split("/", 1)
            model = self.read(name)
            return (folder, bare, model) if model is not None else (None, None, None)
        for folder in ("item", "block"):
            model = self.read(folder + "/" + name)
            if model is not None:
                return folder, name, model
        return None, None, None

    def resolve(self, loc):
        """Parent chain merge: returns (kind, name, textures, elements)."""
        folder, name, model = self.load(loc)
        if model is None:
            return None
        chain = []
        node = (folder, name, model)
        while node is not None:
            folder, name, model = node
            chain.append((folder, name, model))
            parent = model.get("parent")
            if not parent:
                node = None
            else:
                folder2, name2, model2 = self.load(parent)
                node = None if model2 is None else (folder2, name2, model2)
        textures = {}
        elements = None
        for folder, name, model in reversed(chain):  # root first
            textures.update(model.get("textures", {}))
            if model.get("elements"):
                elements = model["elements"]
        # Resolve "#name" texture indirections.
        for key, value in list(textures.items()):
            seen = 0
            while isinstance(value, str) and value.startswith("#") and seen < 8:
                value = textures.get(value[1:], value)
                seen += 1
            textures[key] = value
        cube_parent = any(
            f"block/{n}" in CUBE_PARENTS or f"block/{n}".endswith("cube") for _, n, _ in chain
        )
        return folder, name, textures, elements, cube_parent


def tex(textures, *keys):
    for key in keys:
        value = textures.get(key)
        if isinstance(value, str) and value and not value.startswith("#"):
            return value.split(":", 1)[-1]
    return None


def is_cube(elements):
    if not elements:
        return False
    for element in elements:
        frm = element.get("from", [0, 0, 0])
        to = element.get("to", [16, 16, 16])
        faces = element.get("faces", {})
        if frm == [0, 0, 0] and to == [16, 16, 16] and len(faces) >= 6:
            return True
    return False


def tint_expr(item_id, index, value, block_name):
    if value in (-1, 0xFFFFFF):
        return "Tint::None"
    if item_id == 373:
        return f"Tint::Potion({value})"
    if item_id == 383:
        return f"Tint::SpawnEgg({value})"
    if item_id in LEATHER_ARMOUR:
        return f"Tint::Leather({value})"
    if block_name in ("leaves", "leaves2"):
        return "Tint::Foliage"
    if block_name in ("grass", "tallgrass", "double_plant", "vine", "waterlily", "reeds"):
        return "Tint::Grass"
    return f"Tint::Fixed({value})"


def main():
    if not os.path.exists(JAR):
        raise SystemExit(f"missing {JAR}; run tools/probe/run_icon_probe.sh first")
    blocks = load_blocks()
    models = Models(JAR)
    probe = []
    for line in open(os.path.join(DATA, "icons.tsv"), encoding="utf-8"):
        if not line.startswith("#icons\t"):
            continue
        fields = line.rstrip("\n").split("\t")
        if fields[1] == "id":
            continue
        probe.append(fields)

    entries = []
    missing = {}
    for fields in probe:
        item_id = int(fields[1])
        damage = int(fields[2])
        model = fields[3]
        glint = fields[4] == "1"
        tints = [int(x) for x in fields[5:9]]
        if model == "?":
            missing.setdefault(item_id, True)
            continue
        resolved = models.resolve(model)
        if resolved is None:
            missing.setdefault(item_id, True)
            continue
        folder, name, textures, elements, cube_parent = resolved
        block_name = blocks.get(item_id if item_id < 256 else -1)
        if is_cube(elements) or (elements is None and cube_parent):
            top = tex(textures, "top", "up", "all", "particle")
            side = tex(textures, "side", "all", "particle")
            front = tex(textures, "front", "side", "all", "particle")
            if not (top and side and front):
                missing.setdefault(item_id, True)
                continue
            if block_name in ("leaves", "leaves2"):
                top_tint, side_tint, front_tint = "Tint::Foliage", "Tint::Foliage", "Tint::Foliage"
            elif item_id == 2:
                top_tint, side_tint, front_tint = "Tint::Grass", "Tint::None", "Tint::None"
            else:
                top_tint = tint_expr(item_id, 0, tints[0], block_name)
                side_tint = tint_expr(item_id, 1, tints[1], block_name)
                front_tint = side_tint
            spec = (
                "IconSpec::BlockCube { top: "
                f"{rust(top)}, side: {rust(side)}, front: {rust(front)}, "
                f"tints: FaceTint {{ top: {top_tint}, side: {side_tint}, "
                f"front: {front_tint} }} }}"
            )
        elif elements:
            # A 3D block model: point the UI at the block model, which also
            # carries vanilla's display.gui transform through its item parent.
            model_name = f"minecraft:{folder}/{name}" if folder == "item" else f"minecraft:block/{name}"
            spec = f"IconSpec::BlockModel {{ model: {rust(model_name)}, flat: false, tint: Tint::None }}"
        else:
            layers = []
            for index in range(5):
                value = textures.get(f"layer{index}")
                if not isinstance(value, str) or not value:
                    continue
                value = value.split(":", 1)[-1]
                layers.append(
                    "IconLayer { texture: "
                    f"{rust(value)}, tint: {tint_expr(item_id, index, tints[index], block_name)} }}"
                )
            if not layers:
                # Chests, skulls and banners are builtin/entity models drawn by
                # a tile-entity renderer; keep the model name for the UI.
                model_name = f"minecraft:{folder}/{name}"
                spec = (
                    f"IconSpec::BlockModel {{ model: {rust(model_name)}, "
                    "flat: false, tint: Tint::None }"
                )
            else:
                spec = "IconSpec::Flat { layers: &[" + ", ".join(layers) + "] }"
        entries.append(
            f"    IconEntry {{ item: ItemId::new({item_id}), damage: {damage}, "
            f"icon: Icon {{ spec: {spec}, glint: {'true' if glint else 'false'} }} }},"
        )

    entries.sort(key=lambda line: (int(line.split("item: ItemId::new(")[1].split(")")[0]),
                                   int(line.split("damage: ")[1].split(",")[0])))

    out = []
    out.append("// Generated by tools/gen_icons.py from tools/data/icons.tsv and the")
    out.append("// 1.8.9 client jar's model JSON. Do not edit by hand.")
    out.append("")
    out.append("use crate::icons::{FaceTint, Icon, IconEntry, IconLayer, IconSpec, Tint};")
    out.append("use crate::item::ItemId;")
    out.append("")
    out.append("/// Every icon the client jar defines, sorted by (item, damage).")
    out.append("pub static ICON_TABLE: &[IconEntry] = &[")
    out.extend(entries)
    out.append("];")
    out.append("")
    with open(OUT, "w", encoding="utf-8") as handle:
        handle.write("\n".join(out) + "\n")

    all_ids = sorted({int(f[1]) for f in probe})
    with_icon = {int(f[1]) for f in probe if f[3] != "?"}
    no_icon = sorted(set(all_ids) - with_icon)
    print(f"wrote {OUT}: {len(entries)} entries, {len(all_ids)} items, "
          f"{len(no_icon)} with no icon")
    if no_icon:
        print("no icon:", " ".join(str(i) for i in no_icon))


if __name__ == "__main__":
    sys.exit(main())
