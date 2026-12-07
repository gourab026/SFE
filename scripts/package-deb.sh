#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Builds a Debian package of SFE from this checkout:
#   target/package/sfe_<version>_<arch>.deb
# SFE_BINARY=<path> packages an existing release binary instead, which must be built
# the same way: without the updater and with package-provided integrations.
# SFE_MAINTAINER="Name <email>" sets the package's Maintainer field.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

for tool in dpkg-deb dpkg-shlibdeps dpkg-architecture strip; do
    command -v "$tool" >/dev/null || {
        echo "package-deb: $tool is required (install dpkg-dev and binutils)" >&2
        exit 1
    }
done

version=$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "package-deb: no version in Cargo.toml's [package]" >&2; exit 1; }
arch=$(dpkg-architecture -qDEB_HOST_ARCH)

binary=${SFE_BINARY:-}
if [ -z "$binary" ]; then
    # Never inherit an updater or runtime installers from the caller's environment.
    STRATA_UPDATER=disabled STRATA_INTEGRATIONS=package cargo build --release --locked --bin sfe
    binary=target/release/sfe
fi
[ -x "$binary" ] || { echo "package-deb: $binary is not an executable" >&2; exit 1; }

out=target/package
stage=$out/deb
rm -rf "$stage"
mkdir -p "$stage/DEBIAN"

install -Dm755 "$binary" "$stage/usr/bin/sfe"
strip --strip-unneeded "$stage/usr/bin/sfe"
install -Dm644 data/app.sfe.Sfe.desktop "$stage/usr/share/applications/app.sfe.Sfe.desktop"
install -Dm644 data/icons/scalable/apps/app.sfe.Sfe.svg \
    "$stage/usr/share/icons/hicolor/scalable/apps/app.sfe.Sfe.svg"
# Inactive templates that users copy to opt in: installing SFE must not claim
# org.freedesktop.FileManager1, and xdg-desktop-portal may fall back to any
# installed file chooser backend.
templates=$stage/usr/share/sfe
install -Dm644 data/portal/strata.portal "$templates/strata.portal"
sed 's|@STRATA_EXECUTABLE@|/usr/bin/sfe|' \
    data/portal/org.freedesktop.impl.portal.desktop.strata.service.in |
    install -Dm644 /dev/stdin "$templates/org.freedesktop.impl.portal.desktop.strata.service"
install -Dm644 data/io.github.lgse.Strata.FileManager1.service \
    "$templates/io.github.lgse.Strata.FileManager1.service"
install -Dm644 data/portal/portals.conf "$templates/portals.conf"
install -Dm644 packaging/deb/README.Debian "$stage/usr/share/doc/sfe/README.Debian"
cat LICENSE THIRD_PARTY_LICENSES.md | install -Dm644 /dev/stdin "$stage/usr/share/doc/sfe/copyright"
for license in data/licenses/*.txt; do
    install -Dm644 "$license" "$stage/usr/share/doc/sfe/licenses/${license##*/}"
done

if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$stage/usr/share/applications/app.sfe.Sfe.desktop"
fi

# dpkg-shlibdeps reads the source package's name from debian/control.
shlibs=$(mktemp -d)
trap 'rm -rf "$shlibs"' EXIT
mkdir -p "$shlibs/debian"
printf 'Source: sfe\n\nPackage: sfe\nArchitecture: any\n' >"$shlibs/debian/control"
depends=$(cd "$shlibs" && dpkg-shlibdeps -O "$root/$stage/usr/bin/sfe" 2>/dev/null |
    sed -n 's/^shlibs:Depends=//p')
[ -n "$depends" ] || { echo "package-deb: could not work out the library dependencies" >&2; exit 1; }

find "$stage" -type d -exec chmod 0755 {} +
installed_size=$(du -sk --exclude=DEBIAN "$stage" | cut -f1)
cat >"$stage/DEBIAN/control" <<EOF
Package: sfe
Version: $version
Architecture: $arch
Maintainer: ${SFE_MAINTAINER:-SFE developers <noreply@localhost>}
Installed-Size: $installed_size
Depends: $depends
Recommends: bubblewrap, ffmpeg, ffmpegthumbnailer, gstreamer1.0-libav,
 gstreamer1.0-plugins-good, gvfs-backends, xdg-desktop-portal
Section: utils
Priority: optional
Homepage: https://github.com/gourab026/SFE
Description: Keyboard-first file manager
 SFE browses folders in Miller columns, list and icon views, with split view,
 previews of media, documents, code and archives, and bulk rename.
EOF

package="$out/sfe_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$stage" "$package" >/dev/null
echo "$package"
