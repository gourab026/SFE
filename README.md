# SFE

Smart File Explorer: a keyboard-first file manager for Linux, written in Rust with GTK 4.

SFE is early. It runs well enough for daily use on the author's machine, but there are no packaged releases yet. Build it from source.

![SFE in columns view, previewing a Markdown file beside the folder it sits in](docs/assets/sfe-columns.png)

## What it does

- **Columns, list and icon views.** Folders open to the right, and the arrow keys move between them.
- **Split view.** F3 opens the current folder beside the one you're in. Shift+F3 stacks the two halves instead. Shift+F5 copies the selection to the other half, Shift+F6 moves it.
- **Previews without opening anything.** Space previews video, audio, images, PDFs, code, Markdown and archives. Two halves of a split view can preview two files at once.
- **Your own players and editors.** The arrow next to a preview's open button lists the apps installed for that file type. Picking one pauses the preview; in mpv, VLC, Celluloid or MPlayer the video continues from the same second.
- **Rename many files at once.** Select several items and press F2: find and replace, add numbers, and check every new name in a live preview before anything changes. Names that would clash are refused.
- **Tabs**, global search, custom actions, network shares and phones through GVfs.
- **Every command has a key.** F1 lists them all, and Settings → Keyboard rebinds them.
- **97 themes.** The default is SFE Tide: deep navy, a teal accent, amber folders and a monospace face; SFE Graphite (black and copper) is one pick away.

![Split view with two folders side by side, each previewing its own file](docs/assets/sfe-split-view.png)

![Renaming six files at once, with the new names previewed under the old ones](docs/assets/sfe-bulk-rename.png)

SFE keeps its settings in `~/.config/sfe`, so it runs alongside Strata without touching Strata's settings.

## Build from source

You need Rust 1.99.1 (pinned in `mise.toml`), GTK 4.12 or newer and glibc 2.39 or newer.

On Debian, Ubuntu or Kali:

```bash
sudo apt-get install -y build-essential pkg-config \
  libfontconfig1-dev libgtk-4-dev libgtksourceview-5-dev libpoppler-glib-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  ffmpeg ffmpegthumbnailer gstreamer1.0-libav gstreamer1.0-plugins-good gvfs-backends
```

On Arch:

```bash
sudo pacman -S --needed bubblewrap ffmpeg ffmpegthumbnailer fontconfig \
  gstreamer gst-libav gst-plugins-base gst-plugins-good gtk4 gtksourceview5 gvfs poppler-glib
```

Then:

```bash
git clone https://github.com/gourab026/SFE.git
cd SFE
cargo build --release
./target/release/sfe
```

To install it as a Debian or Ubuntu package with a menu entry instead, run `./scripts/package-deb.sh` and `sudo apt install ./target/package/sfe_*.deb`; `/usr/share/doc/sfe/README.Debian` explains how to make it the default file manager and file chooser.

Use the release build for everyday use: debug builds (`target/debug`) play video and scroll noticeably slower. If previews, thumbnails or drives misbehave, open **Settings → Diagnostics** and press **Run**; it names any missing package.

## Planned

- A terminal version (TUI) that shares the same engine, settings and themes
- Sandboxed WebAssembly plugins
- Flatpak and AppImage packages
- Retro themes: 8-bit, 1-bit and green phosphor

Design notes live in [`docs/superpowers/`](docs/superpowers/) and [`docs/sfe-visual/design.md`](docs/sfe-visual/design.md).

## Credits

SFE is a fork of [Strata](https://github.com/lgse/strata) by LGSE Ltd., released under the MIT licence; Strata's original README is kept in [`docs/upstream-strata-readme.md`](docs/upstream-strata-readme.md). Interface text uses Red Hat Text and Red Hat Display (SIL Open Font License). Icons come from Lucide and Catppuccin. Full notices are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

## Licence

MIT. See [`LICENSE`](LICENSE).
