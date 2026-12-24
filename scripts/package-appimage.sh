#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Builds target/package/sfe-<version>-<arch>.AppImage from the files of the Debian
# package, so both hold the same program:
#   scripts/package-appimage.sh [package.deb]
# Without a package it builds one first. GTK, media codecs and the preview sandbox stay
# the system's own; see docs/packaging.md.
# SFE_APPIMAGE_RUNTIME=<file> uses a runtime downloaded earlier instead of fetching it.
set -euo pipefail
cd "$(dirname "$0")/.."

for tool in dpkg-deb mksquashfs curl sha256sum; do
    command -v "$tool" >/dev/null || {
        echo "package-appimage: $tool is required (install dpkg, squashfs-tools and curl)" >&2
        exit 1
    }
done

deb=${1:-$(scripts/package-deb.sh | tail -n 1)}
version=$(dpkg-deb --field "$deb" Version)
case $(dpkg-deb --field "$deb" Architecture) in
    amd64)
        arch=x86_64
        runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
        ;;
    arm64)
        arch=aarch64
        runtime_sha256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
        ;;
    *)
        echo "package-appimage: no AppImage runtime for the architecture of $deb" >&2
        exit 1
        ;;
esac

work=target/package/appimage
rm -rf "$work"
mkdir -p "$work/files" "$work/AppDir"
dpkg-deb -x "$deb" "$work/files"

# The part every AppImage starts with. It opens the rest and runs AppRun.
runtime=$work/runtime
if [ -n "${SFE_APPIMAGE_RUNTIME:-}" ]; then
    cp "$SFE_APPIMAGE_RUNTIME" "$runtime"
else
    curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location --output "$runtime" \
        "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch"
fi
echo "$runtime_sha256  $runtime" | sha256sum --check --quiet

# The portal, FileManager1 and polkit files are left out: they name /usr/bin/sfe and only
# work from a system folder.
content=$work/AppDir
for path in usr/bin/sfe usr/share/applications/app.sfe.Sfe.desktop \
    usr/share/icons/hicolor/scalable/apps/app.sfe.Sfe.svg usr/share/doc/sfe/copyright; do
    install -D --mode="$(stat --format=%a "$work/files/$path")" "$work/files/$path" "$content/$path"
done
cp -r "$work/files/usr/share/doc/sfe/licenses" "$content/usr/share/doc/sfe/licenses"
install -m644 packaging/appimage/RUNTIME-LICENSE \
    "$content/usr/share/doc/sfe/licenses/AppImage-runtime.txt"
install -m755 packaging/appimage/AppRun "$content/AppRun"
# Desktops and app stores read the launcher and icon from the top folder.
install -m644 "$content/usr/share/applications/app.sfe.Sfe.desktop" \
    "$content/usr/share/icons/hicolor/scalable/apps/app.sfe.Sfe.svg" "$content/"
ln -s app.sfe.Sfe.svg "$content/.DirIcon"

mksquashfs "$content" "$work/content.squashfs" -root-owned -noappend -comp zstd -quiet -no-progress
image=target/package/sfe-$version-$arch.AppImage
cat "$runtime" "$work/content.squashfs" >"$image"
chmod 755 "$image"
echo "$image"
