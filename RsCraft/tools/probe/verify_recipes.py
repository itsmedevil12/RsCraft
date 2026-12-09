#!/usr/bin/env python3
"""Rebuild every 1.8 recipe as a 3x3 grid and ask the jar what it crafts.

Inputs:  tools/data/prismarine/recipes.json (MIT minecraft-data)
Output:  tools/data/recipes_verified.tsv

Each output row is: shape, nine cells (`id:meta` or `-`), expected result from
the JSON, actual result from the jar's `CraftingManager`. `gen_mc189.py` trusts
the actual column, which fixes results the JSON omits (wool colours).

Requires the gitignored SRG jar; run tools/probe/run_probe.sh first for the
same environment.
"""

import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MC = os.environ.get("MC189_DIR", os.path.join(ROOT, "crates", "rscraft-worldgen", ".local", "mc189"))
BUILD = os.path.join(ROOT, "tools", "probe", "build")
DATA = os.path.join(ROOT, "tools", "data")


def cell(value):
    if isinstance(value, int):
        return f"{value}:0"
    return f"{value['id']}:{value.get('metadata', 0)}"


def main():
    recipes = json.load(open(os.path.join(DATA, "prismarine", "recipes.json")))
    grids = []
    shapes = []
    for _, entries in recipes.items():
        for recipe in entries:
            cells = ["-"] * 9
            if "inShape" in recipe:
                for y, row in enumerate(recipe["inShape"]):
                    for x, value in enumerate(row):
                        if value is not None:
                            cells[y * 3 + x] = cell(value)
                shapes.append("S")
            else:
                for i, value in enumerate(recipe["ingredients"]):
                    cells[i] = cell(value)
                shapes.append("L")
            result = recipe["result"]
            grid = "\t".join(cells)
            grids.append((grid, f"{result['id']}:{result.get('metadata', 0)}:{result['count']}"))

    with tempfile.NamedTemporaryFile("w", suffix=".tsv", delete=False) as handle:
        for grid, result in grids:
            handle.write(f"{grid}\t{result}\n")
        grid_path = handle.name

    subprocess.run(
        ["javac", "-cp", os.path.join(MC, "srg.jar"), "-d", BUILD,
         os.path.join(ROOT, "tools", "probe", "RecipeVerifier.java")],
        check=True,
    )
    run = subprocess.run(
        ["java", "-cp", f"{os.path.join(MC, 'srg.jar')}:{BUILD}", "RecipeVerifier", grid_path],
        check=True, capture_output=True, text=True,
    )
    lines = [l for l in run.stdout.splitlines() if l.startswith("ROW\t")]
    if len(lines) != len(grids):
        raise SystemExit(f"expected {len(grids)} rows, got {len(lines)}")
    rows = []
    for line, shape in zip(lines, shapes):
        parts = line.split("\t")
        grid = parts[1:10]
        actual = parts[-1]
        rows.append(shape + "\t" + "\t".join(grid) + "\t" + actual)
    out = os.path.join(DATA, "recipes_verified.tsv")
    open(out, "w").write("\n".join(rows) + "\n")
    print(f"wrote {out}: {len(rows)} rows")


if __name__ == "__main__":
    sys.exit(main())
