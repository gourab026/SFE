#!/usr/bin/env bash
# Runs a command on this checkout inside the packaging/deb/Dockerfile environment:
#   scripts/build-container.sh debian:13 scripts/package-deb.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

base=${1:?usage: build-container.sh <base image> <command> [arguments]}
shift
image=sfe-build:${base//[^a-z0-9]/-}
mkdir -p target
docker build --quiet --build-arg "BASE=$base" --build-arg "USER_ID=$(id -u)" \
    --tag "$image" - <packaging/deb/Dockerfile >&2
# The previews run in bubblewrap, which Docker's default profiles stop from making namespaces.
exec docker run --rm --init --shm-size=1g --pids-limit=-1 \
    --security-opt seccomp=unconfined --security-opt apparmor=unconfined \
    --security-opt systempaths=unconfined \
    --tmpfs /tmp:rw,exec,nosuid,nodev,mode=1777 \
    --mount "type=bind,source=$PWD,target=/workspace" \
    --env CARGO_TERM_COLOR \
    "$image" "$@"
