#!/usr/bin/env bash
# Rebuild tools/data/mc189.tsv from the local 1.8.9 reference jar.
#
#   tools/probe/run_probe.sh
#
# The jar and its SRG remap are gitignored (they live under
# crates/rscraft-worldgen/.local/mc189). Nothing Mojang-owned is committed:
# only the numeric dump the probe prints.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MC="${MC189_DIR:-$ROOT/crates/rscraft-worldgen/.local/mc189}"
BUILD="$ROOT/tools/probe/build"
mkdir -p "$BUILD" "$ROOT/tools/data"

[ -f "$MC/srg.jar" ] || {
  echo "missing $MC/srg.jar (see rscraft-worldgen/VERIFICATION.md)" >&2
  exit 1
}

javac -cp "$MC/srg.jar" -d "$BUILD" "$ROOT/tools/probe/BlockItemProbe.java"
java -cp "$MC/srg.jar:$BUILD" BlockItemProbe > "$ROOT/tools/data/mc189.tsv"
echo "wrote $ROOT/tools/data/mc189.tsv ($(wc -l < "$ROOT/tools/data/mc189.tsv") lines)"
