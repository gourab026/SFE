# Distribution packaging

SFE ships a Debian package, which updates itself from Settings, a Fedora package and a Nix
package, which their package managers update, a [Flatpak](#flatpak) for trying, and an AppImage, which the user replaces by
hand. The upstream Strata packaging (AUR, COPR and
the release-archive installer) is not part of SFE.

## Install-source marker

A package whose manager owns the binary installs `<prefix>/share/strata/install-source.toml`,
which SFE reads once at start-up and shows in Diagnostics. The [Nix package](#nix) installs `nix/install-source.toml` (`manager = "Nix"`, `package = "strata"`, nothing else) so Diagnostics reports `Installed by Nix as strata.`

## Desktop metadata

Packages install the launcher `app.sfe.Sfe.desktop` and the icon `app.sfe.Sfe.svg` from `data/`, as `scripts/package-deb.sh` does.

`data/app.sfe.Sfe.FileManager1.service`, is a template users can install under `$XDG_DATA_HOME/dbus-1/services` to make SFE the D-Bus-activatable owner of `org.freedesktop.FileManager1`. Packages must not install it into a system service directory: multiple files providing that name in one directory are selected arbitrarily, and merely installing SFE must not change the user's preferred file manager. They may install the inactive template under `/usr/share/strata` so users can opt in without downloading the archive. Keep activation an explicit per-user choice as documented in the README. Packages must not run `--install-udiskie-unlock` in `package()` or a pacman hook.

### D-Bus activation and desktop portals

The FileManager1 service starts SFE with `--gapplication-service`, and the
FileChooser portal backend service starts it with `--portal`. For both launch
modes, SFE re-executes before GTK initialization with `no-portals` added to
`GDK_DEBUG`, preserving other debug flags. Keep those service arguments when
adapting the activation commands for a package.

This avoids a circular wait with desktop portals that synchronously dispatch
`OpenDirectory` to `FileManager1.ShowItems` or `OpenFile` to the FileChooser
backend: GTK can query the same portal's host registry during startup, before
SFE can answer. With GTK 4.24.1 and xdg-desktop-portal 1.22.1, that cycle
delays cold activation for approximately 25 seconds and stalls other portal
consumers.

This is a compatibility mitigation for the activated process, not a replacement
for asynchronous dispatch in the desktop portal. GTK portal integration is
disabled for that process's lifetime, and later launches of SFE reuse that
process until it exits. Programs it launches, file providers, and a restart from
Settings get the original `GDK_DEBUG` back; ordinary application launches
never acquire the override. Do not set `GDK_DEBUG=no-portals` globally to
address this problem.

## Nix

`flake.nix` exposes `packages.<system>.default` for `x86_64-linux` and `aarch64-linux`, built from `package.nix` with `nix build`, `nix run`, or a flake input in a NixOS or Home Manager configuration; the README shows the user-facing steps. It compiles from source, with `STRATA_UPDATER=disabled`, and with the [sandbox runtime paths](preview-sandbox.md#packaging-non-fhs-runtimes) and `STRATA_TRUSTED_COMMAND_PATH` embedded so bubblewrap and the preview helpers come from the package closure rather than a system profile. `nix flake check` builds the package; the Rust test suite is not run inside the Nix build because it needs the private display and D-Bus session described in [testing.md](testing.md).

`wrapGAppsHook4` turns `bin/strata` into a wrapper around `bin/.strata-wrapped`, and every store path changes on update. The runtime-installed integrations (file chooser portal, FileManager1 service, Omarchy setup, udiskie unlock hook) record `/proc/self/exe`, which on Nix is the wrapped binary of one build: a D-Bus-activated instance would start without the wrapper's GStreamer, gdk-pixbuf, and XDG environment, and the next update or garbage collection would leave the files pointing at a stale or missing store path. The package therefore compiles with [`STRATA_INTEGRATIONS=package`](#building-with-package-provided-integrations) and ships the files itself: `passthru.fileChooserPortal` holds `share/xdg-desktop-portal/portals/strata.portal` and the `org.freedesktop.impl.portal.desktop.strata` D-Bus service, and `passthru.fileManagerService` holds the `org.freedesktop.FileManager1` service, each with `Exec` pointing at the package's wrapper. They are separate derivations rather than part of `$out` because NixOS registers every system package's `share/dbus-1/services` with the session bus, so shipping the FileManager1 service in the main package would make every install claim that bus name ahead of or behind the desktop's own file manager, depending on directory order. The README shows the NixOS and Home Manager options that enable them; `nix flake check` builds both derivations. The inactive template under `share/strata` remains for the manual copy the README describes for other installs.

The default folder handler stays a user-level `xdg-mime` association because it stores only the desktop ID, which does not change between builds; Home Manager users set it through `xdg.mimeApps.defaultApplications`. The Omarchy shortcut block has no Nix equivalent, and the udiskie hook is a `services.udiskie.settings` entry.

## Fedora

`scripts/package-rpm.sh` builds `target/package/sfe-<version>.x86_64.rpm` from the files of
the Debian package, so both ship the same binary and data. The in-app updater installs `.deb`
files, so the RPM's binary is built with `STRATA_UPDATER=disabled` and dnf owns its updates.
It needs what `package-deb.sh` needs, and `cargo-generate-rpm`. Build it on the same release as
the `.deb`, so both need the same libraries:

```bash
scripts/build-container.sh debian:13 cargo install --locked cargo-generate-rpm --version 0.21.1
scripts/build-container.sh debian:13 scripts/package-rpm.sh
sudo dnf install ./target/package/sfe-*.rpm
```

Every run rebuilds. `SFE_DEB=<path>` repackages an existing `.deb` of the current version
instead, which must have been built with `SFE_UPDATER=disabled`; its program is not rebuilt.

`/usr/bin/ffmpeg` and `/usr/bin/ffprobe` are hard requirements, not `Recommends`: dnf
silently leaves out a recommended package when installing it would mean upgrading a package
that is already installed. They are file paths so that both Fedora's `ffmpeg-free` and RPM
Fusion's `ffmpeg` satisfy them. `README.Fedora` replaces `README.Debian` and describes dnf
updates and the missing HEVC decoder.

`.github/workflows/rpm.yml` builds the package. `build.yml` installs it on Fedora 44 and 45
with `scripts/test-rpm-install.sh`, which also runs locally with Docker:

```bash
scripts/test-rpm-install.sh registry.fedoraproject.org/fedora:44 target/package/sfe-*.rpm
```

`.github/workflows/fedora-desktop.yml`, started by hand, boots Fedora Cloud 44 and 45 in QEMU
with `scripts/fedora-desktop.sh` and uses the package in GNOME on Wayland with SELinux
enforcing. It uploads a screenshot after every check, and the journal. Its images are pinned
by checksum in that script.

## Debian and Ubuntu

`scripts/package-deb.sh` builds `target/package/sfe_<version>_<arch>.deb` from the
checkout. It compiles a release `sfe` with `STRATA_UPDATER=deb` and
`STRATA_INTEGRATIONS=package` set explicitly, strips it, and lets `dpkg-shlibdeps`
work out the library dependencies; the preview, thumbnail and network helpers that
Diagnostics checks for are `Recommends`. It needs `dpkg-dev` and `binutils`, and runs
`desktop-file-validate` when it is installed. `SFE_BINARY=<path>` packages an
existing binary instead, which must have been built with the same two settings.
The library versions come from the build machine, so build on the oldest release
the package should install on: a package built on Debian testing or Kali requires
their newer glibc.

```bash
./scripts/package-deb.sh
sudo apt install ./target/package/sfe_*.deb
```

### Released packages

`.github/workflows/build.yml` runs on every push to `main`: formatting, Clippy, and the
whole test suite on Debian testing, then the package on Debian 13, which it installs and
opens on Debian 13, Debian testing, Ubuntu 26.04 and Kali, and an [AppImage](#appimage) and
a [Flatpak](#flatpak) from that package. It has no secrets and cannot publish. `scripts/build-container.sh` and `scripts/test-deb-install.sh` run the same steps
locally with Docker.

To run only some tests on a branch, start it by hand with words from their names:
`gh workflow run build.yml --ref <branch> -f tests="continued backup"`. Nothing else is built
then, so a green result covers those tests only.

To release, set the version in `Cargo.toml` and `Cargo.lock`, push `main`, and wait for
the workflow to pass. Then take the packages and the AppImage it built for that commit, sign
the `.deb` on the machine that holds the key, and upload everything:

```bash
gh run download <run id> --name sfe-deb --dir release
gh run download <run id> --name sfe-rpm --dir release
gh run download <run id> --name sfe-appimage --dir release
gh run download <run id> --name sfe-flatpak --dir release
scripts/sign_deb_update.py --key <private key> release/sfe_*.deb
gh release create v<version> --target <commit> release/*
```

### In-app updates

`STRATA_UPDATER=deb` adds **Settings → Updates**: the installed package finds newer
releases on GitHub and installs their `.deb` through `pkexec` after asking. A release
is offered only when it carries the signed manifest, so after building, sign the
package and upload all three files to a release that is not marked as a pre-release
(GitHub's "latest release" skips those). See [Signed updates](signed-updates.md#sfes-debian-package).

```bash
scripts/sign_deb_update.py --key <private key> target/package/sfe_*.deb
```

`SFE_UPDATER=disabled` builds without it; `scripts/package-rpm.sh` does that, because
the updater only installs `.deb` files.

The package installs `/usr/bin/sfe`, the `app.sfe.Sfe` desktop entry and icon, and
`/usr/share/xfce4/helpers/app.sfe.Sfe.desktop`, which lets XFCE list SFE as a
preferred file manager without selecting it. Settings → General → Default file
manager selects it, and writes the user's own FileManager1 service, only when the
user presses the button; this also applies to `STRATA_INTEGRATIONS=package` builds.
The file chooser backend (`strata.portal` and its D-Bus service, `Exec=/usr/bin/sfe
--portal`), the FileManager1 service and an example `portals.conf` go under
`/usr/share/sfe` as inactive templates, per [Desktop metadata](#desktop-metadata):
xdg-desktop-portal can fall back to any installed backend when no configured one
matches, so a system-wide backend would not stay unused. `/usr/share/doc/sfe/README.Debian`,
from `packaging/deb/README.Debian`, gives the per-user copies that enable each one
and the udiskie `event_hook` entry that the **Unlock encrypted volumes** row points
to. The bus names are still Strata's, which the binary claims.

## AppImage

`scripts/package-appimage.sh` builds `target/package/sfe-<version>-<arch>.AppImage` from the
files of the Debian package, so both hold the same program. It needs `squashfs-tools` and
`curl`, and downloads the AppImage runtime (the part that opens the file) in a pinned
version whose checksum it verifies.

```bash
./scripts/package-appimage.sh                              # builds the Debian package first
./scripts/package-appimage.sh target/package/sfe_*.deb     # or takes one that exists
```

The `appimage` job in `.github/workflows/build.yml` does the same with the package it just
built, and `scripts/test-appimage.sh` starts the result on Debian 13. Like the package, it
is only uploaded as `sfe-appimage` for a maintainer to add to the release.

### What it takes from the system

The AppImage holds only SFE itself. Everything else comes from the system it runs on:

| Part | From the system | Without it |
| --- | --- | --- |
| glibc | At least the version the Debian package needs | SFE does not start |
| GTK 4, GtkSourceView 5, Poppler, GStreamer, libarchive | The libraries in the Debian package's `Depends` | SFE does not start, and says in a terminal which library is missing |
| Audio and video | GStreamer's plugins, `ffmpeg` and `ffmpegthumbnailer` | No playback or thumbnails for those formats |
| Preview sandbox | `bubblewrap` in a system folder | No previews and no thumbnails |
| Phones and network folders | GVfs | Those locations are missing |
| Opening the AppImage | FUSE 3 (`fusermount3`) | Start it with `--appimage-extract-and-run` |

It is therefore for systems that already have a recent GTK 4 but no package format SFE
offers. Bundling GTK, GStreamer and their modules would make the file many times larger, and
their security fixes would no longer come from the system.

### Preview sandbox

Files are read in the same [preview sandbox](preview-sandbox.md) as in the packages.
Bubblewrap is never bundled and never optional: SFE accepts only the system's own, resolved
as [described there](preview-sandbox.md#host-helper-directories), and binds its program from
the opened AppImage read-only into the sandbox. When bubblewrap is missing or cannot create
namespaces, previews stay off; there is no switch that reads files without it. Do not add
one to make the AppImage work on more systems.

### Updates and desktop integration

`AppRun`, from `packaging/appimage/`, passes the AppImage's path to SFE as `SFE_APPIMAGE`
and the folder it is opened in as `SFE_APPDIR`, and removes the runtime's own variables so
that programs opened from SFE do not see them. `InstallSource` counts a run as an AppImage only
when the program really is inside that folder. **Settings → Updates** and the update notice
then still announce a new release, but their button opens its page on GitHub instead of
installing the `.deb`. Diagnostics says that SFE runs from an AppImage.

The FileManager1 and file chooser services, the Xfce helper and the polkit policy are left
out, because they must name a program in a fixed place. **Settings → General → Default file
manager** stays off until an SFE launcher is installed, and then uses the program that
launcher starts, never the folder the AppImage is opened in.

## Flatpak

`scripts/package-flatpak.sh` builds `target/package/sfe-<version>-<arch>.flatpak` from the
files of the Debian package, so both hold the same program. It needs `flatpak-builder`, and
`org.gnome.Platform//51` and `org.gnome.Sdk//51` from Flathub. The manifest in
`packaging/flatpak/` adds Poppler, which the GNOME runtime lacks. The file is a test
version: it has no update source, so a new one is installed by hand.

```bash
flatpak install --user ./sfe-<version>-x86_64.flatpak
flatpak run app.sfe.Sfe
```

A file manager needs the whole computer, so this Flatpak protects SFE's previews, not the
computer from SFE. It may read and change all files the user can, and start programs outside.

| Part | How it works in the Flatpak |
|---|---|
| Settings, Trash, thumbnails | The user's own folders. `packaging/flatpak/sfe` sets them before SFE starts |
| Previews | The computer's bubblewrap opens the same box as everywhere else, filled with the Flatpak's runtime. Without bubblewrap there are no previews |
| Git, terminal, actions, wallpaper, drive tools | Started on the computer with `flatpak-spawn --host`, with the user's own search path |
| Opening files | Through the desktop portal, which shows the computer's apps |
| `/usr` and `/etc` | Show the Flatpak's runtime. The computer's are under `/run/host` |

Left out: SFE's own updates, Share on Network, What's using this?, and hardware video
decoding. Camera photos without a picture inside and icons of AppImages have no thumbnail,
because their decoders aren't in the runtime.

All of this goes through `strata_core::host`. Code that starts an outside program wraps the
finished command in `host::attached`, or `host::detached` when the program may outlive SFE,
and sets the streams after that. Only environment variables that the command names itself
reach the computer.

## Other distributions

A distribution's own Flatpak or Flathub build has its own dependency, sandboxing, update, and review requirements. The install-source marker in `packaging/flatpak/` belongs to the test version described under [Flatpak](#flatpak) and must not be reused for other packages; the Nix and Fedora packages rely on the updater being compiled out.

### Building without the in-app updater

A distribution whose own packages deliver SFE updates builds with the updater compiled out:

```bash
STRATA_UPDATER=disabled cargo build --locked --release
```

Such a build never checks for, downloads, or installs a release. Settings has no Updates page and its search finds no update settings, the update notice never appears, and `services::install_update` refuses to run. Diagnostics reports the installation as having in-app updates disabled, which tells a downstream build apart in bug reports. `STRATA_UPDATER` accepts only `disabled` (the default) and `deb` (SFE's own package); any other value, including upstream Strata's former `enabled`, fails the build, so a typo cannot ship an updater.

### Building with package-provided integrations

A package that cannot let SFE write its own integration files at runtime, because the executable path changes on every update (Nix, Guix, and other store-based or self-contained layouts), builds with the runtime installers compiled out:

```bash
STRATA_INTEGRATIONS=package cargo build --locked --release
```

Such a build never writes, removes, or refreshes the file chooser portal, the FileManager1 service, the Omarchy shortcut block, or the udiskie unlock hook. Settings → Files → Desktop integration keeps the **System file manager** and **Unlock encrypted volumes** rows, so search still finds them, but each explains that the package provides the integration instead of showing status indicators and setup actions. The command-line modes `--install-portal`, `--uninstall-portal`, `--dismiss-portal-prompt`, `--install-udiskie-unlock`, and `--uninstall-udiskie-unlock` exit with the same explanation, and the start-up check that restarts a stale per-user portal backend is skipped. The `--portal`, `--gapplication-service`, and `--udiskie-hook` modes that the shipped files invoke are unaffected. `STRATA_INTEGRATIONS` accepts only `runtime` (the default) and `package`; any other value fails the build. The package must then install the files `crates/strata-desktop/src/portal_setup.rs` would have written, with `Exec` lines that point at the executable users launch (the wrapper on Nix), and document how to enable them; the [Nix section](#nix) is the reference implementation.
