#!/bin/sh
# Rebuild the LLVM emitter from the same sources twice. The caller first
# runs the Rust seed's workspace checks and supplies the resulting binary.
set -eu
export LC_ALL=C
seed=${1:?expected a seed-built Byg emitter}
out=${2:?expected a new output directory}
mkdir "$out"

# The emitter currently takes one compilation unit as a command argument.
# Keep the exact bootstrap closure explicit. Never drop an unknown import.
(
    cd "$(dirname "$0")/.."
    awk '
        /^use / {
            if ($0 !~ /^use (packages\.(frontend|backend)|standard\.(text|numbers|utf8))$/) {
                print "Unexpected bootstrap import: " $0 > "/dev/stderr"
                exit 1
            }
            next
        }
        !/^module / { print }
    ' compiler/services/emit/*.byg compiler/packages/frontend/*.byg \
      compiler/packages/backend/*.byg standard/numbers/numbers.byg \
      standard/text/text.byg runtime/utf8.byg
) > "$out/emitter.byg"

source_text=$(cat "$out/emitter.byg")
"$seed" "$source_text" > "$out/first.ll"
clang -Wno-override-module -O0 "$out/first.ll" -o "$out/emitter"
"$out/emitter" "$source_text" > "$out/second.ll"
cmp "$out/first.ll" "$out/second.ll"
