#!/bin/sh
# Rebuild the LLVM emitter from the same sources twice. The caller first
# runs the Rust seed's workspace checks and supplies the resulting binary.
set -eu
export LC_ALL=C
seed=${1:?expected a seed-built Byg emitter}
out=${2:?expected a new output directory}
case $# in
    2) transport=stdin ;;
    3) test "$3" = "--argument-seed" || exit 2
       transport=argument ;;
    *) exit 2 ;;
esac
mkdir "$out"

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

# Keep input, object and executable names identical in separate directories.
# A random temporary object name can change the linked Mach-O UUID.
build_emitter() (
    cd "$1"
    clang -Wno-override-module -O0 -c emitter.ll -o emitter.o
    clang emitter.o -o emitter
)

mkdir "$out/first" "$out/second"
if [ "$transport" = argument ]; then
    # One-time upgrade from the compiler that implements read_input but
    # predates the "-" entry point. Preserve trailing newlines as well.
    unit=$(cat "$out/emitter.byg" && printf .)
    "$seed" "${unit%.}" > "$out/first/emitter.ll"
else
    "$seed" - < "$out/emitter.byg" > "$out/first/emitter.ll"
fi
build_emitter "$out/first"
"$out/first/emitter" - < "$out/emitter.byg" > "$out/second/emitter.ll"
cmp "$out/first/emitter.ll" "$out/second/emitter.ll"
build_emitter "$out/second"
cmp "$out/first/emitter.o" "$out/second/emitter.o"
cmp "$out/first/emitter" "$out/second/emitter"

# Keep the original entry points for callers of this script.
cp "$out/first/emitter.ll" "$out/first.ll"
cp "$out/second/emitter.ll" "$out/second.ll"
cp "$out/second/emitter" "$out/emitter"
