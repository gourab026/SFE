#!/usr/bin/env bash
# Installs a built .deb on a clean system and opens SFE there:
#   scripts/test-deb-install.sh kalilinux/kali-rolling target/package/sfe_1.2.3_amd64.deb
set -euo pipefail

base=${1:?usage: test-deb-install.sh <base image> <package.deb>}
package=$(realpath "${2:?usage: test-deb-install.sh <base image> <package.deb>}")
version=$(dpkg-deb --field "$package" Version)

docker run --rm --init --env "VERSION=$version" --env DEBIAN_FRONTEND=noninteractive \
    --mount "type=bind,source=$package,target=/package/sfe.deb,readonly" \
    "$base" bash -euo pipefail -c '
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends /package/sfe.deb \
            dbus-daemon xauth xdotool xvfb >/dev/null
        test "$(dpkg-query --show --showformat="\${Version}" sfe)" = "$VERSION"
        dpkg --verify sfe
        useradd --create-home tester
        cat >/tmp/open.sh <<"OPEN"
export GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none NO_AT_BRIDGE=1 GIO_USE_VFS=local
sfe /usr/share >/tmp/sfe.log 2>&1 &
for _ in $(seq 60); do
    for window in $(xdotool search --onlyvisible --name ".*" 2>/dev/null); do
        [[ $(xdotool getwindowname "$window" 2>/dev/null) == "share "* ]] || continue
        sleep 2
        kill -0 $! && echo "SFE opened a folder" && kill $! && exit 0
    done
    kill -0 $! 2>/dev/null || break
    sleep 1
done
echo "SFE did not open a window:"
cat /tmp/sfe.log
exit 1
OPEN
        su tester -c "xvfb-run -a -s \"-screen 0 1280x900x24\" dbus-run-session -- bash /tmp/open.sh"
    '
echo "sfe $version works on $base"
