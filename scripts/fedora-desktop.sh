#!/usr/bin/env bash
# Boots Fedora Cloud in QEMU (needs KVM), installs GNOME and a built .rpm, and uses SFE in a
# Wayland session with SELinux enforcing:
#   scripts/fedora-desktop.sh 44 target/package/sfe-1.2.3.x86_64.rpm results
# Needs qemu-system-x86, qemu-utils and cloud-image-utils. Screenshots and the journal are
# written to the results folder, also when a check fails.
set -euo pipefail

usage="usage: fedora-desktop.sh <44|45> <package.rpm> <results folder>"
release=${1:?$usage}
package=$(realpath "${2:?$usage}")
mkdir -p "${3:?$usage}"
results=$(realpath "$3")
scripts=$(cd "$(dirname "$0")" && pwd)

# Checksums from Fedora's signed CHECKSUM files.
case $release in
    44) image=Fedora-Cloud-Base-Generic-44-1.7.x86_64.qcow2
        sum=28680fe5b371a5a82ebf43a31926e086a168e59949d03969c5093e7071f90b7f ;;
    45) image=Fedora-Cloud-Base-Generic-45-1.4.x86_64.qcow2
        sum=50bdc5e70f6a24f540932d15411c1c6ae9fcfa40fb990d876d83c5cc823b2ad0 ;;
    *) echo "$usage" >&2; exit 1 ;;
esac
[ -r /dev/kvm ] && [ -w /dev/kvm ] || { echo "fedora-desktop: /dev/kvm is missing or not writable" >&2; exit 1; }

work=$(mktemp -d "${TMPDIR:-/var/tmp}/sfe-desktop.XXXXXX")
cleanup() {
    [ ! -f "$work/qemu.pid" ] || kill "$(cat "$work/qemu.pid")" 2>/dev/null || :
    rm -rf "$work"
}
trap cleanup EXIT

curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location --retry 3 \
    --output "$work/base.qcow2" \
    "https://dl.fedoraproject.org/pub/fedora/linux/releases/$release/Cloud/x86_64/images/$image"
echo "$sum  $work/base.qcow2" | sha256sum --check
qemu-img create -q -f qcow2 -F qcow2 -b "$work/base.qcow2" "$work/disk.qcow2" 30G
qemu-img create -q -f raw "$work/luks.img" 256M

ssh-keygen -q -t ed25519 -N '' -f "$work/key"
cat >"$work/user-data" <<DATA
#cloud-config
users:
  - name: tester
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
    ssh_authorized_keys: ['$(cat "$work/key.pub")']
DATA
cloud-localds "$work/seed.img" "$work/user-data"

# The second disk is a USB stick, so that the session may unlock it without an administrator.
qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 8G -display none -vga none \
    -device virtio-vga \
    -drive "file=$work/disk.qcow2,if=virtio" \
    -drive "file=$work/seed.img,if=virtio,format=raw" \
    -device qemu-xhci \
    -drive "file=$work/luks.img,if=none,id=stick,format=raw" \
    -device usb-storage,drive=stick,removable=on \
    -audiodev none,id=audio -device intel-hda -device hda-duplex,audiodev=audio \
    -netdev user,id=net,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=net \
    -monitor "unix:$work/monitor,server,nowait" -serial "file:$results/console.log" \
    -daemonize -pidfile "$work/qemu.pid"

ssh_options=(-q -i "$work/key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null
    -o ConnectTimeout=5 -o ServerAliveInterval=30)
# Runs a script in the VM as tester, inside the desktop session once there is one.
# shellcheck disable=SC2087
vm() {
    ssh "${ssh_options[@]}" -p 2222 tester@127.0.0.1 bash -s <<SCRIPT
set -euo pipefail
export XDG_RUNTIME_DIR=/run/user/\$(id -u)
export DBUS_SESSION_BUS_ADDRESS=unix:path=\$XDG_RUNTIME_DIR/bus
$*
SCRIPT
}
copy() { scp "${ssh_options[@]}" -P 2222 -r "$@"; }
wait_for() { # seconds command...
    local end=$((SECONDS + $1))
    shift
    until "$@" >/dev/null 2>&1; do
        [ $SECONDS -lt $end ] || { echo "timed out waiting for: $*"; return 1; }
        sleep 3
    done
}
monitor() {
    python3 -I -c '
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.settimeout(10)
def prompt():
    seen = b""
    while b"(qemu) " not in seen:
        seen += s.recv(4096)
prompt()
for command in sys.argv[2:]:
    s.sendall(command.encode() + b"\n")
    prompt()
    time.sleep(0.15)
' "$work/monitor" "$@"
}
screenshot() { monitor "screendump $results/$1.png -f png" || echo "no screenshot $1"; }
type_text() { # lowercase letters and digits
    local keys=() i
    for ((i = 0; i < ${#1}; i++)); do keys+=("sendkey ${1:i:1}"); done
    monitor "${keys[@]}"
}
ui() { vm "python3 ~/guest.py $(printf '%q ' "$@")"; }
start() { vm "systemd-run --user --collect --quiet $*"; }
stop_sfe() { vm 'pkill -x sfe || true; sleep 2'; }

summary=()
failed=0
check() { # title function
    echo "::group::$1"
    local status=0
    set +e
    (set -e; "$2")
    status=$?
    set -e
    screenshot "$2"
    echo "::endgroup::"
    if [ $status = 0 ]; then
        summary+=("pass  $1")
    else
        summary+=("FAIL  $1")
        failed=1
    fi
}
collect() {
    screenshot end
    vm 'sudo journalctl -b --no-pager' >"$results/journal.txt" 2>/dev/null || :
    vm 'sudo ausearch -m avc,user_avc -ts boot 2>&1 || true' >"$results/selinux.txt" 2>/dev/null || :
    printf '%s\n' "${summary[@]}" | tee "$results/summary.txt"
}
trap 'collect; cleanup' EXIT

wait_for 300 vm true
vm 'sudo cloud-init status --wait >/dev/null || true'
copy "$package" tester@127.0.0.1:sfe.rpm
copy "$scripts/fedora-desktop-guest.py" tester@127.0.0.1:guest.py
copy "$scripts/fedora-samples.sh" "$scripts/fedora-removed.sh" "$scripts/testdata" tester@127.0.0.1:

# The package first and by itself, on an image that has not been upgraded.
vm 'sudo dnf -y -q install ~/sfe.rpm
    rpm -V sfe
    command -v ffmpeg ffprobe'
vm 'sudo dnf -y -q install gdm gnome-shell gnome-session gnome-settings-daemon gnome-keyring \
        xdg-desktop-portal-gnome xdg-desktop-portal-gtk xdg-utils pipewire-pulseaudio wireplumber \
        pulseaudio-utils dbus-daemon at-spi2-core python3-gobject libsecret cryptsetup gvfs udisks2 \
        mesa-dri-drivers
    test "$(getenforce)" = Enforcing'

vm 'bash ~/fedora-samples.sh ~/samples
    mkdir -p ~/play ~/pick
    ffmpeg -nostdin -v error -f lavfi -i testsrc=duration=120:size=320x240:rate=15 \
        -f lavfi -i sine=duration=120 -c:v libopenh264 -pix_fmt yuv420p -c:a aac ~/play/long.mp4
    echo pick >~/pick/pick.txt'
vm 'stick=$(readlink -f /dev/disk/by-id/usb-QEMU*-0:0)
    echo -n sfeluks | sudo cryptsetup luksFormat -q "$stick" -
    echo -n sfeluks | sudo cryptsetup open --key-file - "$stick" prepare
    sudo mkfs.ext4 -q /dev/mapper/prepare
    sudo mount /dev/mapper/prepare /mnt
    echo secret | sudo tee /mnt/inside-the-volume.txt >/dev/null
    sudo chown -R tester: /mnt
    sudo umount /mnt
    sudo cryptsetup close prepare'
# Autologin does not unlock a login keyring, so the default keyring has no password.
vm 'mkdir -p ~/.local/share/keyrings
    echo test >~/.local/share/keyrings/default
    printf "[keyring]\ndisplay-name=test\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n" \
        >~/.local/share/keyrings/test.keyring
    chmod 700 ~/.local/share/keyrings
    dbus-run-session -- bash -c "
        gsettings set org.gnome.desktop.interface toolkit-accessibility true
        gsettings set org.gnome.desktop.session idle-delay 0
        gsettings set org.gnome.shell welcome-dialog-last-shown-version 999"
    mkdir -p ~/.config && echo yes >~/.config/gnome-initial-setup-done
    printf "[daemon]\nAutomaticLoginEnable=True\nAutomaticLogin=tester\n" | sudo tee /etc/gdm/custom.conf >/dev/null
    sudo systemctl set-default graphical.target'
vm 'sudo systemctl reboot' || :
sleep 20
wait_for 300 vm true
wait_for 300 vm 'busctl --user status org.gnome.Shell && systemctl --user show-environment | grep -q ^WAYLAND_DISPLAY='
sleep 15
vm 'busctl --user set-property org.gnome.Shell /org/gnome/Shell org.gnome.Shell OverviewActive b false'
screenshot desktop

opens_and_stays_open() {
    start 'sfe /home/tester/samples'
    ui wait 'samples — SFE'
    sleep 30
    vm 'pgrep -x sfe >/dev/null'
}
thumbnails_made_by_the_app() {
    vm 'for file in h264.mp4 vp9.webm a.mp3 a.png a.pdf; do
            thumbnail=~/.cache/thumbnails/large/$(printf "file://%s" "$HOME/samples/$file" | md5sum | cut -c1-32).png
            test -s "$thumbnail" || { echo "no thumbnail of $file"; exit 1; }
        done'
}
video_plays() {
    stop_sfe
    start 'sfe /home/tester/play'
    ui wait long.mp4 'list item'
    monitor 'sendkey spc'
    ui wait 'Playback position'
    sleep 3
    before=$(ui value 'Playback position')
    sleep 3
    if [ "$(ui value 'Playback position')" = "$before" ]; then
        ui click 'Play or pause'
        sleep 3
        before=$(ui value 'Playback position')
        sleep 3
    fi
    after=$(ui value 'Playback position')
    [ "$before" != "$after" ] || { echo "the position stayed at $before"; return 1; }
    vm 'pactl list sink-inputs | grep -E "application\.(name|process\.binary) = \"sfe\""'
}
default_file_manager() {
    stop_sfe
    start 'sfe /home/tester/samples'
    ui click Settings button
    ui click 'Make SFE the default' button
    ui wait 'SFE opens your folders.'
    vm 'test "$(xdg-mime query default inode/directory)" = app.sfe.Sfe.desktop'
    screenshot settings_default
    stop_sfe
    start 'xdg-open /home/tester/pick'
    ui wait 'pick — SFE'
    ui click Settings button
    ui wait 'SFE opens your folders.'
}
file_chooser_portal() {
    stop_sfe
    # The steps of README.Fedora, with GNOME's backend in place of gtk.
    vm 'mkdir -p ~/.local/share/xdg-desktop-portal/portals ~/.local/share/dbus-1/services \
            ~/.config/xdg-desktop-portal
        cp /usr/share/sfe/strata.portal ~/.local/share/xdg-desktop-portal/portals/
        cp /usr/share/sfe/org.freedesktop.impl.portal.desktop.strata.service ~/.local/share/dbus-1/services/
        sed "s/strata;gtk;/strata;gnome;/" /usr/share/sfe/portals.conf >~/.config/xdg-desktop-portal/portals.conf
        busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
        systemctl --user restart xdg-desktop-portal
        rm -f ~/chooser.txt
        systemd-run --user --collect --quiet sh -c "python3 /home/tester/guest.py chooser /home/tester/pick >/home/tester/chooser.txt 2>&1"'
    ui wait pick.txt
    screenshot chooser_open
    vm 'pgrep -af "sfe.*--portal"'
    monitor 'sendkey down'
    ui click Open button
    wait_for 30 vm 'grep -q pick.txt ~/chooser.txt' || { vm 'cat ~/chooser.txt'; return 1; }
}
unlocked() {
    wait_for 60 vm 'findmnt -rn -o TARGET | grep -q "^/run/media/tester/"'
}
encrypted_volume_unlocks() {
    stop_sfe
    start "sfe --unlock-volume $(vm 'readlink -f /dev/disk/by-id/usb-QEMU*-0:0')"
    ui wait 'Passphrase required'
    type_text sfeluks
    ui click Forever 'toggle button'
    ui click Connect button
    unlocked
    ui wait inside-the-volume.txt
}
keyring_keeps_the_passphrase() {
    local stick
    stick=$(vm 'readlink -f /dev/disk/by-id/usb-QEMU*-0:0')
    vm "uuid=\$(sudo cryptsetup luksUUID $stick)
        secret-tool search --all gvfs-luks-uuid \$uuid 2>&1 | grep -q '^\[/'"
    stop_sfe
    vm "for mapper in /dev/disk/by-id/dm-uuid-CRYPT-LUKS*; do udisksctl unmount -b \$mapper; done
        udisksctl lock -b $stick"
    start "sfe --unlock-volume $stick"
    unlocked
    ui absent 'Passphrase required'
}
no_crash_or_denial() {
    # "! command" would not stop a script under set -e.
    vm 'none() { ! grep -E "$1" || exit 1; }
        { coredumpctl list --no-pager 2>/dev/null || true; } | none "/(sfe|bwrap|ffmpeg|ffprobe|ffmpegthumbnailer)"
        sudo journalctl -b --no-pager >~/journal
        none "panicked at|(sfe|ffmpeg|bwrap)\[[0-9]+\]: segfault|Preview helper failed" <~/journal
        { grep -E "avc: +denied" ~/journal || true; } | none "sfe|strata|bwrap|ffmpeg|ffprobe"'
}
removal_leaves_nothing() {
    stop_sfe
    vm 'rpm -ql sfe >~/files
        sudo dnf -y -q remove sfe
        if rpm -q sfe; then exit 1; fi
        bash ~/fedora-removed.sh ~/files'
}

check "SFE opens a folder and stays open" opens_and_stays_open
check "the app makes video, audio, image and PDF thumbnails" thumbnails_made_by_the_app
check "a video plays, with sound going to the sound server" video_plays
check "SFE becomes the default file manager and xdg-open uses it" default_file_manager
check "the file chooser portal returns a file chosen in SFE" file_chooser_portal
check "an encrypted disk unlocks and opens" encrypted_volume_unlocks
check "the passphrase is saved in the keyring and used again" keyring_keeps_the_passphrase
check "no crash and no SELinux denial" no_crash_or_denial
check "removal leaves nothing behind" removal_leaves_nothing
exit $failed
