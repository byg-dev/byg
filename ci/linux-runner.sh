#!/bin/sh
# Provision a fresh runner. Read a one-time registration token on stdin.
set -eu
case "$(docker info --format '{{.Architecture}}')" in
    x86_64|amd64) label=byg-linux-x64 ;;
    aarch64|arm64) label=byg-linux-arm64 ;;
    *) echo "Unsupported runner architecture" >&2; exit 1 ;;
esac
image=byg-bootstrap:2.339.1
if docker volume inspect "$label-data" >/dev/null 2>&1; then
    echo "Existing runner volume. Inspect the installation before registering another." >&2
    exit 1
fi
docker image inspect "$image" >/dev/null
set -- --user 10001:10001 --security-opt no-new-privileges --cap-drop ALL \
    --pids-limit 512 --memory 4g --cpus 3 --read-only --tmpfs /tmp:exec,size=1g \
    --mount "type=volume,source=$label-data,target=/home/runner" \
    --log-opt max-size=10m --log-opt max-file=3
docker run --rm -i "$@" "$image" bash -ec '
    read -r ACTIONS_RUNNER_INPUT_TOKEN
    export ACTIONS_RUNNER_INPUT_TOKEN
    ./config.sh --unattended --url https://github.com/byg-dev \
        --runnergroup byg-bootstrap --name "$1" --labels "$1" --work _work
' bash "$label"
docker run -d "$@" --name "$label" --restart unless-stopped "$image"

