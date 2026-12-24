#!/usr/bin/env bash
# Installs a built .rpm on a clean Fedora, previews media, opens SFE and removes it:
#   scripts/test-rpm-install.sh registry.fedoraproject.org/fedora:44 target/package/sfe-1.2.3.x86_64.rpm
set -euo pipefail

base=${1:?usage: test-rpm-install.sh <base image> <package.rpm>}
package=$(realpath "${2:?usage: test-rpm-install.sh <base image> <package.rpm>}")
scripts=$(cd "$(dirname "$0")" && pwd)

# The previews run in bubblewrap, which Docker's default profiles stop from making namespaces.
docker run --rm --init \
    --security-opt seccomp=unconfined --security-opt apparmor=unconfined \
    --security-opt systempaths=unconfined \
    --mount "type=bind,source=$package,target=/package/sfe.rpm,readonly" \
    --mount "type=bind,source=$scripts,target=/scripts,readonly" \
    "$base" bash -euo pipefail -c '
        fail() { echo "FAIL: $*" >&2; exit 1; }
        # The image skips documentation, which would hide what SFE installs there.
        dnf() { command dnf -y -q --setopt=tsflags= "$@"; }

        # First and alone, without an upgrade: what a user who has not updated gets.
        dnf install /package/sfe.rpm
        rpm -V sfe || fail "installed files differ from the package"
        requires=$(rpm -q --requires sfe)
        for need in /usr/bin/ffmpeg /usr/bin/ffprobe "libGLESv2.so.2()(64bit)"; do
            grep -qxF "$need" <<<"$requires" || fail "the package does not require $need"
        done
        for tool in ffmpeg ffprobe bwrap ffmpegthumbnailer; do
            command -v "$tool" >/dev/null || fail "$tool was not installed with the package"
        done
        libraries=$(ldconfig -p)
        grep -q "libGLESv2\.so\.2 " <<<"$libraries" || fail "libGLESv2.so.2 is missing"
        test -f /usr/share/doc/sfe/README.Fedora || fail "README.Fedora is missing"

        useradd --create-home tester
        su tester -c "bash /scripts/fedora-samples.sh /home/tester/samples"
        preview() { # operation file size
            su tester -c "cd && timeout 60 sfe --preview-helper $1 samples/$2 out $3 software" &&
                test -s /home/tester/out
            local status=$?
            rm -f /home/tester/out
            return $status
        }
        for case in thumbnail-video:h264.mp4:256 thumbnail-video:vp9.webm:256 \
            audio-cover:a.mp3:256 thumbnail-image:a.png:256 thumbnail-pdf:a.pdf:256 \
            preview-media:h264.mp4:320x240 preview-media:vp9.webm:320x240; do
            IFS=: read -r operation file size <<<"$case"
            preview "$operation" "$file" "$size" || fail "$operation $file"
            echo "ok   $operation $file"
        done
        # Fedora builds FFmpeg without an HEVC decoder; see README.Fedora.
        ! preview thumbnail-video hevc.mp4 256 2>/dev/null ||
            fail "HEVC decodes now; update README.Fedora and this test"
        echo "ok   HEVC fails, as documented"

        dnf install dbus-daemon xorg-x11-server-Xvfb xorg-x11-xauth xdotool
        cat >/tmp/open.sh <<"OPEN"
export GDK_BACKEND=x11 GTK_A11Y=none NO_AT_BRIDGE=1 GIO_USE_VFS=local
sfe ~/samples >/tmp/sfe.log 2>&1 &
for _ in $(seq 60); do
    for window in $(xdotool search --onlyvisible --name ".*" 2>/dev/null); do
        [[ $(xdotool getwindowname "$window" 2>/dev/null) == "samples "* ]] || continue
        sleep 15
        kill -0 $! || break 2
        ! grep -iE "panicked|segmentation|core dumped|Preview helper failed" /tmp/sfe.log || break 2
        echo "ok   SFE opened a folder and stayed open"
        kill $!
        exit 0
    done
    kill -0 $! 2>/dev/null || break
    sleep 1
done
echo "SFE did not open a window, or crashed:"
cat /tmp/sfe.log
exit 1
OPEN
        su tester -c "cd && xvfb-run -a -s \"-screen 0 1280x900x24\" dbus-run-session -- bash /tmp/open.sh" ||
            fail "window"

        rpm -ql sfe >/tmp/files
        dnf remove sfe
        ! rpm -q sfe >/dev/null || fail "sfe is still installed"
        bash /scripts/fedora-removed.sh /tmp/files
        echo "ok   removal left nothing behind"
    '
echo "$(basename "$package") works on $base"
