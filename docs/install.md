# Install, update and uninstall

SFE comes as a ready-made package for two families of Linux, and as an AppImage for others. Pick the one that matches your system; if you are not sure, open a terminal and run `cat /etc/os-release`.

| Your system | Download from [Releases](https://github.com/gourab026/SFE/releases) | Needs |
|---|---|---|
| Debian 13 or newer, Kali, Ubuntu 26.04 | `sfe_<version>_amd64.deb` | glibc 2.39 or newer |
| Fedora 44 or 45 | `sfe-<version>.x86_64.rpm` | glibc 2.39 or newer |
| Another recent system | `sfe-<version>-x86_64.AppImage` | glibc 2.39 or newer, and GTK 4, GtkSourceView 5, Poppler, GStreamer, libarchive and bubblewrap installed |

All of them hold the same program; only the `.deb` can update itself from Settings. On an older system the installer refuses with a message about `GLIBC`; build from source instead.

**The AppImage** is one file you keep anywhere. Make it executable (`chmod +x sfe-*.AppImage`) and open it. It uses your system's GTK, media codecs and preview sandbox, so it does not run on systems without them; see [`packaging.md`](packaging.md#appimage).

## Install step by step

1. Download the file for your system from the Releases page. It lands in your **Downloads** folder.
2. Open a terminal (search for "Terminal" in your app menu).
3. Go to Downloads and install it. Type your password when asked; nothing shows while you type, which is normal.

   Debian or Kali:

   ```bash
   cd ~/Downloads
   sudo apt install ./sfe_*_amd64.deb
   ```

   Fedora:

   ```bash
   cd ~/Downloads
   sudo dnf install ./sfe-*.x86_64.rpm
   ```

   The installer also fetches anything SFE needs (GTK 4, GStreamer, Poppler and so on).
   Fedora's FFmpeg cannot decode HEVC (H.265), so those videos have no preview or
   thumbnail unless you use [RPM Fusion's FFmpeg](https://rpmfusion.org/Configuration)
   instead (`sudo dnf swap ffmpeg-free ffmpeg --allowerasing`).
4. Open **SFE** from your app menu, or type `sfe` in the terminal.

## Update to a newer version

**Debian package, from 0.3.0:** open **Settings → Updates**. When there is a new version, click **Install update** and enter your password; SFE checks the download's signature, installs it and restarts. Turn off **Check for updates automatically** there if you don't want SFE to look by itself.

**Fedora, or from an older version:** download the new file and run the same install command. It replaces the old version; your settings stay. If it says the same version is already installed, use `sudo apt install --reinstall ./sfe_*_amd64.deb` or `sudo dnf reinstall ./sfe-*.x86_64.rpm`. Close SFE first, then reopen it.

On Fedora, an update from 0.6.0 or earlier does not add the optional packages that version left out. `sudo dnf install ffmpegthumbnailer gvfs-smb` gets faster video thumbnails and Windows shares.

**AppImage:** SFE tells you about a new version, and the button opens its page. Download the new file and use it instead of the old one.

## Set it up

Everything is in **Settings** (in **More** at the top right):

- **General → Default file manager** makes SFE open your folders from other apps, Super+E and “Show in folder”. **Undo** gives them back.
- **General → Start in Overview** chooses whether SFE opens on the Overview page or your home folder.
- **Theme** picks colours, fonts and icons; **Keyboard** changes any shortcut (F1 lists them all).
- **Files** turns on extras that start off: Free up space, Recover deleted files, Send to phone and Share on network.

Your settings live in `~/.config/sfe`. `/usr/share/doc/sfe/README.Debian` (`README.Fedora` on Fedora) explains how to make SFE the system file chooser too.

## Open SFE with Super+E

On **Xfce**, Settings → General → Default file manager is enough: Super+E starts Xfce's preferred file manager, which that button changes. SFE is also listed in Xfce's own Settings → Default Applications → Utilities.

Xfce starts Thunar in the background when you log in. While it runs, folders on the desktop and “Show in folder” in other apps still open in Thunar. To stop that, open Xfce's Settings → Session and Startup → Current Session, set the Restart Style of **Thunar** to **Never**, press **Quit Program** (finish any Thunar copies first), then **Save Session**.

On **GNOME** (Fedora's default desktop), Super+E opens the default file manager, so turning on Settings → General → Default file manager is enough. To do it from a terminal:

```bash
xdg-mime default app.sfe.Sfe.desktop inode/directory
```

## Uninstall

Debian or Kali:

```bash
sudo apt remove sfe
```

Fedora:

```bash
sudo dnf remove sfe
```

This removes the program but keeps your settings, so a later reinstall picks up where you left off.

## Remove leftover files

To also delete SFE's settings, downloaded fonts and icon packs, thumbnails and other cached data:

```bash
rm -rf ~/.config/sfe ~/.local/share/sfe ~/.cache/sfe
```

If SFE was your default file manager, press **Undo** in Settings → General → Default file manager before removing it. If it is already gone, pick another one under your desktop's default applications (Xfce: Settings → Default Applications → Utilities; GNOME: `xdg-mime default org.gnome.Nautilus.desktop inode/directory`) and delete `~/.local/share/dbus-1/services/app.sfe.Sfe.FileManager1.service`. SFE 0.5 and earlier used `io.github.lgse.Strata.FileManager1.service`; delete that file only if its `Exec=` line runs `sfe`, because Strata installs a file with the same name.

## Build from source

You need Rust 1.99.1 (pinned in `mise.toml`), GTK 4.12 or newer and glibc 2.39 or newer.

On Debian, Ubuntu or Kali:

```bash
sudo apt-get install -y build-essential pkg-config \
  libarchive-dev libfontconfig1-dev libgtk-4-dev libgtksourceview-5-dev libpoppler-glib-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  ffmpeg ffmpegthumbnailer gstreamer1.0-libav gstreamer1.0-plugins-good gvfs-backends
```

On Arch:

```bash
sudo pacman -S --needed bubblewrap ffmpeg ffmpegthumbnailer fontconfig libarchive \
  gstreamer gst-libav gst-plugins-base gst-plugins-good gtk4 gtksourceview5 gvfs poppler-glib
```

Then:

```bash
git clone https://github.com/gourab026/SFE.git
cd SFE
cargo build --release
./target/release/sfe
```

To build your own Debian or Ubuntu package with a menu entry instead, run `./scripts/package-deb.sh` and `sudo apt install ./target/package/sfe_*.deb`. A package built this way runs on that release and newer ones.

Use the release build for everyday use: debug builds (`target/debug`) play video and scroll noticeably slower. If previews, thumbnails or drives misbehave, open **Settings → Diagnostics** and press **Run**; it names any missing package.
