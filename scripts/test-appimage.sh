#!/usr/bin/env bash
# Starts a built AppImage on a system that has only the libraries SFE needs:
#   scripts/test-appimage.sh debian:13 target/package/sfe_1.2.3_amd64.deb target/package/sfe-1.2.3-x86_64.AppImage
# The Debian package brings those libraries and is removed again before the start.
set -euo pipefail

usage="usage: test-appimage.sh <base image> <package.deb> <image.AppImage>"
base=${1:?$usage}
package=$(realpath "${2:?$usage}")
image=$(realpath "${3:?$usage}")
version=$(dpkg-deb --field "$package" Version)

docker run --rm --init --env "VERSION=$version" --env DEBIAN_FRONTEND=noninteractive \
    --mount "type=bind,source=$package,target=/package/sfe.deb,readonly" \
    --mount "type=bind,source=$image,target=/package/sfe.AppImage,readonly" \
    "$base" bash -euo pipefail -c '
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends /package/sfe.deb >/dev/null
        dpkg --remove sfe >/dev/null
        useradd --create-home tester
        # Containers have no FUSE, so the content is unpacked instead of mounted.
        started=$(su tester -c "/package/sfe.AppImage --appimage-extract-and-run --version")
        [[ $started == "sfe $VERSION"* ]] || { echo "Unexpected answer: $started"; exit 1; }
    '
echo "sfe $version starts from its AppImage on $base"
