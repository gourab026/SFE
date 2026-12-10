#!/usr/bin/env bash
# Builds a Fedora/RHEL package (target/package/sfe-<version>.x86_64.rpm) from
# the files of the Debian package, so both ship the same binary and data.
# Needs cargo-generate-rpm (cargo install --locked cargo-generate-rpm); rpmbuild is not needed.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n '/^name = "strata"$/{n;s/^version = "\(.*\)"$/\1/p;q}' Cargo.toml)
deb=target/package/sfe_${version}_amd64.deb
[ -f "$deb" ] || bash scripts/package-deb.sh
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
    echo 'auto-req = "builtin"'
    echo 'post_install_script = "update-desktop-database -q /usr/share/applications 2>/dev/null || :; gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || :"'
    echo 'post_uninstall_script = "update-desktop-database -q /usr/share/applications 2>/dev/null || :; gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || :"'
    echo 'assets = ['
    (cd "$stage" && find . -type f | sort) | while read -r file; do
        path=${file#.}
        mode=644; [ "$path" = /usr/bin/sfe ] && mode=755
        doc=false; case $path in /usr/share/doc/*) doc=true ;; esac
        echo "  { source = \"$root/$stage$path\", dest = \"$path\", mode = \"$mode\", doc = $doc },"
    done
    echo ']'
} > "$project/Cargo.toml"

(cd "$project" && cargo generate-rpm --target-dir "$root/target" -o "$root/target/package/sfe-$version.x86_64.rpm")
echo "target/package/sfe-$version.x86_64.rpm"
