#!/bin/sh
# Replay the input and list upgrades without relying on an installed Byg.
# These are historical steps. Never replace a pin when the language evolves.
set -eu
export LC_ALL=C BYG_NO_CACHE=1
test "$#" -eq 1 || { echo "usage: sh compiler/replay.sh NEW_DIRECTORY" >&2; exit 2; }
mkdir "$1"
out=$(cd "$1" && pwd -P)
cd "$(dirname "$0")/.."

extract() {
    git archive --format=tar --prefix="$1/" -o "$out/$1.tar" "$2"
    tar -C "$out" -xf "$out/$1.tar"
    printf '%s %s\n' "$2" "$1" >> "$out/revisions.txt"
}
extract seed 7c72e1a9628aeb7a9243847174be8a7c8a492b94
extract expanded 9e9a5dba07330f0e41c4370b39225e93a60e7b62
extract bridge a21fa658d5ce9688afe1ba2d7ad9e30dcc0c85f3
extract stream 2b14df93e19facfedfb4c0131f58c719715e467f
extract lists 62a4d52441a783c5e6fdb7b01584947ed8c30d74

cd "$out/seed"
rustc -Vv > "$out/toolchain.txt"
cargo --version >> "$out/toolchain.txt"
clang --version >> "$out/toolchain.txt"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
cargo build --locked --release
"$CARGO_TARGET_DIR/release/byg" build compiler/services/emit --release

cd "$out"
sh expanded/compiler/rebuild.sh seed/compiler/services/emit/.byg/bin/main capacity
sh bridge/compiler/rebuild.sh capacity/emitter input
sh stream/compiler/rebuild.sh input/emitter upgrade --argument-seed
sh stream/compiler/rebuild.sh upgrade/emitter replay
for artifact in emitter.ll emitter.o emitter; do
    cmp "upgrade/second/$artifact" "replay/second/$artifact"
done

# Test the resulting compiler against an independent input and result.
replay/emitter - < stream/examples/input.byg > count.ll
clang -Wno-override-module -O3 count.ll -o count
printf 'Byg\n' > message.txt
./count < message.txt > actual.txt
printf '4\n' > expected.txt
cmp expected.txt actual.txt

# Install the new runtime before standard.text itself starts using lists.
sh lists/compiler/rebuild.sh replay/emitter collections --runtime-seed
collections/emitter - < lists/examples/lists.byg > readings.ll
clang -Wno-override-module -O3 readings.ll -o readings
./readings > readings.txt
printf 'South\n' > expected-readings.txt
cmp expected-readings.txt readings.txt

set -- ./*/emitter.byg ./*/second/emitter.ll ./*/second/emitter.o ./*/second/emitter
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$@" > SHA256SUMS
else
    shasum -a 256 "$@" > SHA256SUMS
fi
echo "Verified the input and list upgrades and native examples. Evidence in $out"
