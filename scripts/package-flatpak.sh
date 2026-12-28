#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Builds target/package/sfe-<version>-<arch>.flatpak from the files of the Debian package,
# so both hold the same program:
#   scripts/package-flatpak.sh [package.deb]
# Without a package it builds one first. Needs flatpak-builder and, from Flathub,
# org.gnome.Platform//51 and org.gnome.Sdk//51; see docs/packaging.md.
# SFE_FLATPAK_BUILDER="flatpak run org.flatpak.Builder" uses the builder from Flathub.
set -euo pipefail
cd "$(dirname "$0")/.."

read -ra builder <<<"${SFE_FLATPAK_BUILDER:-flatpak-builder}"
for tool in dpkg-deb flatpak "${builder[0]}"; do
    command -v "$tool" >/dev/null || {
        echo "package-flatpak: $tool is required (install dpkg, flatpak and flatpak-builder)" >&2
        exit 1
    }
done

deb=${1:-$(scripts/package-deb.sh | tail -n 1)}
version=$(dpkg-deb --field "$deb" Version)
arch=$(uname -m)

work=target/package/flatpak
rm -rf "$work/files" "$work/repo"
mkdir -p "$work/files"
dpkg-deb -x "$deb" "$work/files"

"${builder[@]}" --force-clean --disable-rofiles-fuse --state-dir="$work/state" \
    --repo="$work/repo" "$work/build" packaging/flatpak/app.sfe.Sfe.yml
image=target/package/sfe-$version-$arch.flatpak
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$image" app.sfe.Sfe test
echo "$image"
