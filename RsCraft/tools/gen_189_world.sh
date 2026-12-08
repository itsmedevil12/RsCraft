#!/usr/bin/env bash
# Generate a small flat world with the real 1.8.9 server, for rscraft-save's
# real-world test. Everything here lives under the gitignored .cache/ folder.
#
#   tools/gen_189_world.sh [--force]
#
# The test looks for <repo>/.cache/mc189/server/world, or RSCRAFT_MC189_WORLD.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
dir="$here/.cache/mc189/server"
world="$dir/world"

if [ "${1:-}" = "--force" ]; then rm -rf "$world"; fi
if [ -d "$world" ]; then echo "world already at $world"; exit 0; fi

mkdir -p "$dir"
cd "$dir"

url="https://launcher.mojang.com/v1/objects/b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd/server.jar"
sha="b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd"
if [ ! -f server.jar ] || [ "$(sha1sum server.jar | cut -d' ' -f1)" != "$sha" ]; then
  echo "downloading the 1.8.9 server jar..."
  curl -fsSL -o server.jar "$url"
fi
if [ "$(sha1sum server.jar | cut -d' ' -f1)" != "$sha" ]; then
  echo "server.jar checksum mismatch" >&2
  exit 1
fi

echo "eula=true" > eula.txt
cat > server.properties <<'EOF'
level-type=FLAT
level-name=world
online-mode=false
generate-structures=false
spawn-npcs=false
spawn-animals=false
spawn-monsters=false
max-tick-time=-1
view-distance=4
EOF

# Prefer a Java 21 if one is installed (1.8.9 predates modules but runs fine).
JAVA=${JAVA_BIN:-}
if [ -z "$JAVA" ]; then
  for c in "$HOME"/java/21*/bin/java "$HOME"/java/17*/bin/java; do
    if [ -x "$c" ]; then JAVA=$c; break; fi
  done
fi
[ -z "$JAVA" ] && JAVA=$(command -v java)
echo "using $($JAVA -version 2>&1 | head -1)"

# Start the server, wait for it to finish generating, then stop it cleanly.
( for _ in $(seq 1 240); do
    grep -q 'Done (' server.log 2>/dev/null && break
    sleep 0.5
  done
  echo stop ) | timeout 240 "$JAVA" -Xmx1G -jar server.jar nogui > server.log 2>&1

if [ ! -f "$world/level.dat" ]; then
  echo "world generation failed; see $dir/server.log" >&2
  tail -20 server.log >&2
  exit 1
fi

echo "world ready: $world"
ls "$world/level.dat" "$world"/region/*.mca
