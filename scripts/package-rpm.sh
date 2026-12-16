#!/usr/bin/env bash
# Builds a Fedora/RHEL package (target/package/sfe-<version>.x86_64.rpm) from
# the files of the Debian package, so both ship the same binary and data.
# Needs binutils and cargo-generate-rpm (cargo install --locked cargo-generate-rpm); rpmbuild is not
# needed.
set -euo pipefail
cd "$(dirname "$0")/.."

# The libraries the binary links, and the symbol versions it needs from them. cargo-generate-rpm's own
# auto-req also lists what this machine's libraries link, whose Debian names Fedora does not provide.
library_requirements() {
    objdump -p "$1" | awk '
        $1 == "NEEDED" { print $2 "()(64bit)" }
        $1 == "required" { library = substr($3, 1, length($3) - 1) }
        $1 ~ /^0x/ && library != "" && NF == 4 { print library "(" $4 ")(64bit)" }' | sort -u
}

version=$(sed -n '/^name = "strata"$/{n;s/^version = "\(.*\)"$/\1/p;q}' Cargo.toml)
# The in-app updater installs .deb files, so this package's binary is built without it.
source=target/package/rpm-source
deb=$source/sfe_${version}_amd64.deb
[ -f "$deb" ] || SFE_UPDATER=disabled SFE_PACKAGE_DIR=$source bash scripts/package-deb.sh
stage=target/package/rpm-root
rm -rf "$stage"
dpkg-deb -x "$deb" "$stage"

project=$PWD/target/package/rpm-project
rm -rf "$project"; mkdir -p "$project/src"
: > "$project/src/lib.rs"
root=$PWD
{
    echo '[package]'
    echo 'name = "sfe"'
    echo "version = \"$version\""
    echo 'edition = "2021"'
    echo 'license = "MIT"'
    echo 'description = "SFE, a fast keyboard-friendly file manager"'
    echo '[workspace]'
    echo '[package.metadata.generate-rpm]'
    echo 'name = "sfe"'
    echo "version = \"$version\""
    echo 'summary = "SFE, a fast keyboard-friendly file manager"'
    echo 'license = "MIT"'
    echo 'url = "https://github.com/gourab026/SFE"'
    echo 'auto-req = "no"'
    echo 'post_install_script = "update-desktop-database -q /usr/share/applications 2>/dev/null || :; gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || :"'
    echo 'post_uninstall_script = "update-desktop-database -q /usr/share/applications 2>/dev/null || :; gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || :; [ \"$1\" -gt 0 ] || rmdir /usr/share/sfe /usr/share/doc/sfe/licenses /usr/share/doc/sfe 2>/dev/null || :"'
    echo 'assets = ['
    (cd "$stage" && find . -type f | sort) | while read -r file; do
        path=${file#.}
        mode=644; [ "$path" = /usr/bin/sfe ] && mode=755
        doc=false; case $path in /usr/share/doc/*) doc=true ;; esac
        echo "  { source = \"$root/$stage$path\", dest = \"$path\", mode = \"$mode\", doc = $doc },"
    done
    echo ']'
    echo '[package.metadata.generate-rpm.requires]'
    library_requirements "$stage/usr/bin/sfe" | sed 's/.*/"&" = "*"/'
    # GTK loads it by name and aborts without it, so no package requires it.
    echo '"libGLESv2.so.2()(64bit)" = "*"'
    echo '[package.metadata.generate-rpm.recommends]'
    for package in bubblewrap ffmpeg-free ffmpegthumbnailer gstreamer1-plugin-libav \
        gstreamer1-plugins-good gvfs gvfs-mtp gvfs-smb xdg-desktop-portal; do
        echo "$package = \"*\""
    done
} > "$project/Cargo.toml"

(cd "$project" && cargo generate-rpm --target-dir "$root/target" -o "$root/target/package/sfe-$version.x86_64.rpm")
echo "target/package/sfe-$version.x86_64.rpm"
