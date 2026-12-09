#!/usr/bin/env bash
# Rebuild tools/data/icons.tsv from the 1.8.9 client jar.
#
#   tools/probe/run_icon_probe.sh
#
# Needs the gitignored reference setup under crates/rscraft-worldgen/.local/mc189
# (client.jar, joined.srg, ss.jar). It remaps the client to SRG names once, then
# downloads the small 1.8.9 runtime libraries the client classes expect. Nothing
# from the jar or the libraries is committed.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MC="${MC189_DIR:-$ROOT/crates/rscraft-worldgen/.local/mc189}"
BUILD="$ROOT/tools/probe/build"
LIBS="$MC/icon-libs"
mkdir -p "$BUILD" "$LIBS" "$ROOT/tools/data"

[ -f "$MC/client.jar" ] || { echo "missing $MC/client.jar" >&2; exit 1; }

if [ ! -f "$MC/srg-client.jar" ]; then
  [ -f "$MC/ss.jar" ] || { echo "missing $MC/ss.jar (SpecialSource)" >&2; exit 1; }
  java -jar "$MC/ss.jar" --in-jar "$MC/client.jar" --out-jar "$MC/srg-client.jar" \
    --srg-in "$MC/joined.srg"
fi

fetch() { # repo path, file name
  [ -f "$LIBS/$2" ] || curl -sfL -o "$LIBS/$2" "https://repo1.maven.org/maven2/$1"
}
fetch org/apache/logging/log4j/log4j-api/2.0-beta9/log4j-api-2.0-beta9.jar log4j-api.jar
fetch org/apache/logging/log4j/log4j-core/2.0-beta9/log4j-core-2.0-beta9.jar log4j-core.jar
fetch com/google/guava/guava/17.0/guava-17.0.jar guava.jar
fetch com/google/code/gson/gson/2.2.4/gson-2.2.4.jar gson.jar
fetch org/apache/commons/commons-lang3/3.3.2/commons-lang3-3.3.2.jar commons-lang3.jar
fetch commons-io/commons-io/2.4/commons-io-2.4.jar commons-io.jar
fetch commons-codec/commons-codec/1.9/commons-codec-1.9.jar commons-codec.jar
fetch net/sf/jopt-simple/jopt-simple/4.5/jopt-simple-4.5.jar jopt-simple.jar
fetch io/netty/netty-all/4.0.23.Final/netty-all-4.0.23.Final.jar netty-all.jar

CP="$MC/srg-client.jar:$BUILD:$(ls "$LIBS"/*.jar | tr '\n' ':')"
javac -cp "$MC/srg-client.jar" -d "$BUILD" "$ROOT/tools/probe/IconProbe.java"
java -cp "$CP" IconProbe > "$ROOT/tools/data/icons.tsv"
echo "wrote $ROOT/tools/data/icons.tsv ($(wc -l < "$ROOT/tools/data/icons.tsv") lines)"
