#!/bin/sh
# Run from a dedicated directory containing runner.sb, actions/, tmp/ and home/.
set -eu
toolchain="$HOME/.rustup/toolchains/1.95.0-aarch64-apple-darwin"
root="$PWD"
cd actions
exec /usr/bin/sandbox-exec -D ACCOUNT="$HOME" -D PARENT="$(dirname "$root")" \
    -D RUNNER="$root" -D TOOLCHAIN="$toolchain" -f "$root/runner.sb" \
    /usr/bin/env -i HOME="$root/home" TMPDIR="$root/tmp/" \
    PATH="$toolchain/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
    LANG=en_US.UTF-8 DOTNET_CLI_HOME="$root/home" \
    /bin/bash ./run.sh

