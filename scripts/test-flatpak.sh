#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Installs a built Flatpak for this account and checks that SFE starts, that no library is
# missing, and that a preview can be drawn in the box the computer opens:
#   scripts/test-flatpak.sh target/package/sfe-1.2.3-x86_64.flatpak 1.2.3
# Meant for a throwaway machine: it replaces an installed app.sfe.Sfe.
set -euo pipefail

usage="usage: test-flatpak.sh <image.flatpak> <version>"
image=${1:?$usage}
version=${2:?$usage}

flatpak install --user --noninteractive --reinstall "$image"
started=$(dbus-run-session -- flatpak run --user app.sfe.Sfe --version)
[[ $started == "sfe $version"* ]] || { echo "Unexpected answer: $started"; exit 1; }
missing=$(flatpak run --user --command=ldd app.sfe.Sfe /app/libexec/sfe | grep 'not found' || true)
[[ -z $missing ]] || { echo "Missing libraries: $missing"; exit 1; }
# shellcheck disable=SC2016
drawn=$(dbus-run-session -- flatpak run --user --command=sh app.sfe.Sfe -c '
    runtime=$(sed -n "s/^runtime-path=//p" /.flatpak-info)
    flatpak-spawn --host --watch-bus bwrap --unshare-all --die-with-parent \
        --ro-bind "$runtime" /usr --ro-bind "$runtime/lib" /lib --ro-bind "$runtime/lib64" /lib64 \
        --proc /proc --dev /dev /usr/bin/ffmpeg -version')
[[ $drawn == "ffmpeg version"* ]] || { echo "The preview box answered: $drawn"; exit 1; }
echo "sfe $version starts from its Flatpak"
