<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sfe-logo-dark.svg">
    <img src="docs/assets/sfe-logo-light.svg" alt="SFE" width="320">
  </picture>
</h1>

Smart File Explorer: a keyboard-first file manager for Linux, written in Rust with GTK 4.

SFE is built on [Strata](https://github.com/lgse/strata), the GTK 4 file manager by LGSE Ltd.: it started as a fork, keeps Strata's engine and adds the features listed under [How SFE differs from Strata](#how-sfe-differs-from-strata).

SFE is early. It runs well enough for daily use on the author's machine. Debian and Fedora packages are on the [Releases](https://github.com/gourab026/SFE/releases) page; anything else is built from source.

![SFE in columns view, previewing a Markdown file beside the folder it sits in, with drive usage and free space in the sidebar](docs/assets/sfe-columns.png)

## What's new

The latest features, all in the current release:

| Feature | What you get |
|---|---|
| **Search in plain words** | Type "PDFs from last week over 10 MB" and SFE turns it into type, date and size filters you can change and save. No AI, and nothing leaves your computer. See [docs/search.md](docs/search.md). |
| **Folders open in place** | In List view, the arrow before a folder, or the Right key, shows its items below it. |
| **Type to jump** | Press a letter to go to the next file that starts with it. |
| **Compare two folders** | See what differs and copy only that. Nothing is deleted. See [docs/compare-folders.md](docs/compare-folders.md). |
| **Shelf** | Collect files from several folders with Ctrl+Alt+B, then copy or move them together. See [docs/shelf.md](docs/shelf.md). |
| **Disk Usage** | Right-click an empty space or a drive to see what fills it, largest first. See [docs/disk-usage.md](docs/disk-usage.md). |
| **Undo history** | Ctrl+Alt+Z lists what Undo would take back. |
| **Rules that keep watch** | A project's folder rules also run while its page is closed, and SFE suggests a rule after repeated moves. You still review every move. |
| **Match desktop theme** | SFE uses the colors of your desktop's GTK theme and changes with it. |
| **Swipes and notifications** | Swipe with two fingers to go back and forward, and get a desktop notification when a long copy ends. |
| **Projects** | Keep the folders, files, apps and links of one project together, in its own color, without moving anything. Open project brings back its tabs, split view, apps and terminal in one click. Its page has notes, a checklist, snippets, recent files, Git status, its own actions, and rules that find new files for it. Ctrl+Shift+P jumps to a project and Ctrl+Alt+P starts one. See [docs/projects.md](docs/projects.md). |
| **Recover deleted files** | Right-click a drive to search it for deleted photos, documents or anything else and save them on another drive. Uses PhotoRec; the drive is only read. Off until you turn it on. |
| **Updates from Settings** | Settings → Updates tells you about a new version, then downloads, checks and installs it when you say yes and enter your password. For the Debian package. |
| **LocalSend from Flatpak and Snap** | Send to → LocalSend now finds Flatpak and Snap copies too, and Settings says what is missing when there is none. |
| **Folder styles** | Right-click → More → Customize… gives folders two-color blends, glass, metal and wood looks, 16 shapes, about 100 icons, letters or your own picture. Style many at once, save your favourites, or set a style by folder name. |
| **Send to phone** | Right-click → Send to → Phone (Wi-Fi)… shows a QR code; your phone downloads the files, or a folder as one zip, over your own Wi-Fi. A secret link, private network only, ends after 10 minutes. Off until you turn it on. |
| **Overview start page** | SFE opens on a page that shows how full your drives are and what fills them, with your recent files and projects. See [docs/overview.md](docs/overview.md). |
| **Drive space at a glance** | Every drive in the sidebar shows a usage bar with "X free of Y" under it, red when nearly full; unmounted drives say so. |
| **Snap tabs side by side** | Drag a tab onto the left, right, top or bottom of the window to split beside it; F3 unsnaps. **More** also offers four panes at once. |
| **Free up space** | Finds thumbnails, app caches and old downloads; you choose what goes to the Trash. Off until you turn it on. |
| **Colour tags** | Coloured dots on files and folders, and a sidebar list of everything with each colour. |
| **Easy Connect to server** | Windows/NAS shares, SSH, FTP, WebDAV/Nextcloud and NFS with simple fields; `~/.ssh/config` hosts in one click, saved servers, and an optional remembered password. |
| **Default file manager in one click** | Settings → General makes SFE open your folders, including Super+E on Xfce. |
| **Reorganised Settings** | Grouped pages (Basics, Look, More) with search that finds any option. |
| **Status bar and effects** | Item counts and free space at the bottom; optional subtle motion effects. |

## What it does

- **Columns, list and icon views.** Folders open to the right, and the arrow keys move between them.
- **Split view.** F3 opens the current folder beside the one you're in. Shift+F3 stacks the two halves instead. With several tabs open, drag one onto the left, right, top or bottom of the window to show it there beside the current tab. F3 closes the split again. The **More** menu offers one, two or four panes; four need a window with room for them. Shift+F5 copies the selection to the other pane, Shift+F6 moves it; with four panes they ask which one.
- **Previews without opening anything.** Space previews video, audio, images, PDFs, code, Markdown and archives. Two halves of a split view can preview two files at once; with four panes previews are off.
- **Your own players and editors.** A preview's **More** menu lists the apps installed for that file type. Picking one pauses the preview; in mpv, VLC, Celluloid or MPlayer the video continues from the same second.
- **Rename many files at once.** Select several items and press F2: find and replace, add numbers, and check every new name in a live preview before anything changes. Names that would clash are refused.
- **Tabs**, global search, custom actions, network shares and phones through GVfs.
- **Every command has a key.** F1 lists them all, and Settings → Keyboard rebinds them.
- **113 themes, and a Theme page to make your own.** A new install follows your desktop's theme. SFE Tide is its own look: deep navy and a cyan accent. Edit any theme's colors part by part, try another theme's accent in one click, import and export theme files, or add your own CSS.
- **Fonts and icons on request.** Add font files for SFE alone, or download free fonts (interface, monospace, pixel and Noto). Swap the interface icons for Tabler, Phosphor or Iconoir. Nothing is fetched until you choose it, and every file is checked against a pinned fingerprint.

![A project page: the folders, files and link that belong to a master's thesis, what opens with it, and its notes](docs/assets/sfe-project-page.png)

![Further down a project page: a checklist, a saved snippet to copy, and the files changed most recently in its folders](docs/assets/sfe-project-checklist.png)

![Ctrl+Shift+P: go to a project by typing part of its name](docs/assets/sfe-project-picker.png)

![Searching for "PDFs from last week over 10 MB", with the type, date and size filters it became](docs/assets/sfe-search.png)

![Compare Folders: what differs between two folders, with each file to copy checked](docs/assets/sfe-compare-folders.png)

![The shelf: four files collected from a folder, ready to copy or move together](docs/assets/sfe-shelf.png)

![Disk Usage: the largest items in a folder first, with their share of it](docs/assets/sfe-disk-usage.png)

![Folders with their own colors, shapes and symbols: a book, a safe, a record, an envelope and more](docs/assets/sfe-folder-styles.png)

![Customize Folder: ready-made styles, your own saved styles, and styles by folder name](docs/assets/sfe-customize-folder.png)

![Split view: two tabs side by side, each a full browser with its own path](docs/assets/sfe-split-view.png)

![Renaming six files at once, with the new names previewed under the old ones](docs/assets/sfe-bulk-rename.png)

![SFE in the Nightfox theme with the Tabler icon pack, previewing a Python script with highlighted code](docs/assets/sfe-nightfox-tabler.png)

![Settings → Theme: the current theme above a searchable library of light and dark themes](docs/assets/sfe-theme-page.png)

![Settings → General: default file manager, language, units, date format and startup](docs/assets/sfe-settings-general.png)

![Settings → Files: copy behaviour, Free up space and Send to phone, each off until you turn it on](docs/assets/sfe-settings-files.png)

![Send to → Phone (Wi-Fi)… in the file menu](docs/assets/sfe-send-to-phone-menu.png)

![Send to phone: a QR code and link your phone opens on the same Wi-Fi to download the chosen files](docs/assets/sfe-send-to-phone.png)

![Choosing an interface icon pack: Lucide is built in, Tabler is in use, Phosphor and Iconoir can be downloaded](docs/assets/sfe-icon-packs.png)

SFE keeps its settings in `~/.config/sfe`, so it runs alongside Strata without touching Strata's settings.

## How SFE differs from Strata

SFE keeps Strata's core: its Rust engine for listing, sorting, copying and trash, its GTK 4 interface (through [gtk-rs](https://gtk-rs.org/)), and its previews built on GStreamer, GtkSourceView and Poppler. On top of that:

- **Split view.** F3 opens a second folder beside the first (Shift+F3 stacks them), or drag a tab onto an edge of the window to snap it beside the current one; **More → Split the view** also shows four panes; Shift+F5 and Shift+F6 copy or move to another pane, and so do **Copy to pane** and **Move to pane** in the menu of a file; split tabs come back after a restart.
- **Folders open in place.** In List view, the arrow before a folder (or Right) lists its items below it, and Left closes it again.
- **Type to jump.** Press a letter to go to the next file that starts with it; Settings → General → Typing in a file list brings back filtering instead.
- **Search filters**: type, date and size as chips you can edit, searches you can save, and plain sentences such as "PDFs from last week over 10 MB", which become those chips. No AI, nothing leaves the computer; see [`docs/search.md`](docs/search.md).
- **Quick menu** (Ctrl+J): type to reach any place, command or setting, and change switches and choices without leaving the panel; see [`docs/keyboard-navigation.md`](docs/keyboard-navigation.md#quick-menu).
- **Shelf**: collect items from several folders (Ctrl+Alt+B), then copy or move them together; see [`docs/shelf.md`](docs/shelf.md).
- **Compare two folders** and copy only the differences you leave checked; nothing is deleted; see [`docs/compare-folders.md`](docs/compare-folders.md).
- **Undo history** (Ctrl+Alt+Z) lists the last 32 steps.
- **Folder rules that keep watch**: a project's rules also run while its page is closed and tell you what is waiting; you still review every move. After repeated moves SFE suggests likely folders, or a rule; see [`docs/projects.md`](docs/projects.md).
- **Two-finger swipes** on a touchpad go back and forward, and a desktop notification tells you when a long copy ends.
- **Bulk rename** with find and replace, numbering, a live preview and clash checks; one Ctrl+Z undoes the whole batch.
- **Open With from the preview.** Lists the installed apps for the file; video continues from the same second in mpv, VLC, Celluloid or MPlayer.
- **Jump to folder knows zoxide.** Ctrl+Shift+K also lists the folders you visit in the terminal with zoxide, and forgives a typo or two.
- **File tags** in Properties (Alt+Enter), stored where Dolphin keeps them so both see the same tags; see [`docs/file-tags.md`](docs/file-tags.md).
- **Free up space** (off by default): finds thumbnails, app caches, old downloads and rebuildable project folders such as `node_modules` in your home folder; you pick what goes to the Trash; see [`docs/free-up-space.md`](docs/free-up-space.md).
- **Storage overview**: the sidebar's Devices section always lists This computer (`/`), plus Home drive when your home folder is on its own partition, and each local drive shows a bar for how full it is (red above 90%) with its free space underneath; a drive that is not mounted says so. The **Overview** page shows each drive's free space over the last 30 days and, once you ask it to count, its largest folders and file types; see [`docs/overview.md`](docs/overview.md). SFE opens on it; turn off Settings → General → Start in Overview to open your default folder instead. **Disk Usage…** in a drive's or folder's menu shows what fills it, biggest first; see [`docs/disk-usage.md`](docs/disk-usage.md).
- **Recover deleted files** (off by default): searches a drive for deleted or lost files with PhotoRec and saves them on another drive; the drive is only read, and PhotoRec runs without administrator rights; see [`docs/recover-deleted-files.md`](docs/recover-deleted-files.md).
- **Send to phone** (off by default): Send to → Phone (Wi-Fi)… shows a QR code; your phone downloads the chosen files (folders as a zip) over your own network for 10 minutes; see [`docs/send-to-phone.md`](docs/send-to-phone.md).
- **Folder styles**: right-click → More → Customize… changes a folder's colors, finish, texture, shape and symbol, for one folder or many; see [`docs/folder-styles.md`](docs/folder-styles.md).
- **Photos by date**: in the icons view, sort menu → Group by date taken shows a folder by month, with a list of months to jump to; it can include the photos in subfolders; see [`docs/preferences.md`](docs/preferences.md#photos-by-date).
- **Your own sidebar sections**: right-click the sidebar → New section, name it, and drag pinned folders in; see [`docs/keyboard-navigation.md`](docs/keyboard-navigation.md#arrows-the-header-and-the-sidebar).
- **Colour tags**: right-click → More → Colour tag puts a coloured dot on items, and the sidebar's Tags section lists every item of a colour; see [`docs/file-tags.md`](docs/file-tags.md#colour-tags).
- **Find duplicates** from a folder's menu: identical files grouped by content, the biggest wins first, and you choose which copies go to the Trash; see [`docs/duplicates.md`](docs/duplicates.md).
- **Git status badges**: an opt-in integration in Settings → Integrations marks conflicted, modified, staged and untracked files; see [`integrations/git/README.md`](integrations/git/README.md).
- **Text in pictures**: download the optional Ocrs models in Settings and Recognize Text reads, lets you correct, and copies the text in a picture, on this computer; see [`docs/text-recognition.md`](docs/text-recognition.md). Turn the row on and the search window (Ctrl+K) also finds pictures in folders you choose by the words in them; it is off by default and warns first, because the stored text can hold personal documents; see [`docs/picture-text-search/design.md`](docs/picture-text-search/design.md).
- **Search by meaning**: an optional 23 MB model (all-MiniLM-L6-v2) lets the search window list **Related** files by what they are about, not only by their exact words, so "tax bill" finds an accountant's invoice letter. It reads file names where search looks and the text of documents (text, code, PDF) in folders you choose, on this computer, at low priority; off by default; see [`docs/meaning-search/design.md`](docs/meaning-search/design.md).
- **Compare two files**: select two and choose Compare Files for a themed line-by-line diff; see [`docs/compare-files.md`](docs/compare-files.md).
- **Easy Connect to server**: pick Windows/NAS share, SSH, FTP, WebDAV/Nextcloud or NFS, type the server's name, and connect; SSH hosts from `~/.ssh/config` are one click, a pasted `\\nas\share` just works, and FTP and WebDAV are encrypted by default; see [`docs/connect-to-server.md`](docs/connect-to-server.md).
- **Free space in the status bar**: the current folder's drive shows how much room is left next to the selection size.
- **Optional effects** (Settings → Effects): a brief glitch on the folder name when you open a folder, and soft particles behind the sidebar; both off by default and still while Reduce motion is on.
- **Copies you can follow and stop:** each copy shows a speed graph and the time left, and its card can pause and resume it. Turn on Settings → Files → Copy one at a time and new copies wait their turn.
- **Links:** right-click → More → Create Link puts a link beside the item, and Paste as Link links to what you copied; Ctrl+Z takes it back.
- **New from Template:** files in your Templates folder are offered in the right-click menu; the new file opens for renaming at once.
- **Verify copies** (Settings → Files → File transfers): each copy is read back and compared with the original before it is kept.
- **Thumbnails on network drives** is a setting, off by default, so remote folders stay fast.
- **A new look:** a theme that follows your desktop, SFE Tide as its own, Source Sans 3 with Source Code Pro for code, theme-colored file icons, a logo of its own, and a drag card that names what you drag and where it will land.
- **12 more palettes:** Kanagawa Lotus, Kanso (Zen, Ink, Mist, Pearl), Nightfox, Dayfox, Terafox, Mellow, Mellow Light and Zenbones (dark and light).
- **A Theme page:** edit a theme's colors part by part with a readability warning, try another theme's accent, import and export theme files, and edit your own CSS.
- **Fonts and icon packs:** font files for SFE alone, free font downloads, and the Tabler, Phosphor and Iconoir icon packs, each file pinned and checked.
- **Its own identity:** the `sfe` command and `~/.config/sfe`, so it runs beside Strata; the updater and Strata's system integrations are off unless you turn them on.
- **Fixes**, among them a crash when closing a window after using Open With, split view losing keyboard commands, and Markdown previews breaking paragraphs at line ends.
- **A Debian package** built by `scripts/package-deb.sh`.

Strata's own README is kept in [`docs/upstream-strata-readme.md`](docs/upstream-strata-readme.md).

## Install

SFE comes as a ready-made package for two families of Linux, and as an AppImage for others. Pick the one that matches your system; if you are not sure, open a terminal and run `cat /etc/os-release`.

| Your system | Download from [Releases](https://github.com/gourab026/SFE/releases) | Needs |
|---|---|---|
| Debian 13 or newer, Kali, Ubuntu 26.04 | `sfe_<version>_amd64.deb` | glibc 2.39 or newer |
| Fedora 44 or 45 | `sfe-<version>.x86_64.rpm` | glibc 2.39 or newer |
| Another recent system | `sfe-<version>-x86_64.AppImage` | glibc 2.39 or newer, and GTK 4, GtkSourceView 5, Poppler, GStreamer and bubblewrap installed |

All of them hold the same program; only the `.deb` can update itself from Settings. On an older system the installer refuses with a message about `GLIBC`; build from source instead.

**The AppImage** is one file you keep anywhere. Make it executable (`chmod +x sfe-*.AppImage`) and open it. It uses your system's GTK, media codecs and preview sandbox, so it does not run on systems without them; see [`docs/packaging.md`](docs/packaging.md#appimage).

### Install step by step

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

### Update to a newer version

**Debian package, from 0.3.0:** open **Settings → Updates**. When there is a new version, click **Install update** and enter your password; SFE checks the download's signature, installs it and restarts. Turn off **Check for updates automatically** there if you don't want SFE to look by itself.

**Fedora, or from an older version:** download the new file and run the same install command. It replaces the old version; your settings stay. If it says the same version is already installed, use `sudo apt install --reinstall ./sfe_*_amd64.deb` or `sudo dnf reinstall ./sfe-*.x86_64.rpm`. Close SFE first, then reopen it.

On Fedora, an update from 0.6.0 or earlier does not add the optional packages that version left out. `sudo dnf install ffmpegthumbnailer gvfs-smb` gets faster video thumbnails and Windows shares.

**AppImage:** SFE tells you about a new version, and the button opens its page. Download the new file and use it instead of the old one.

### Set it up

Everything is in **Settings** (in **More** at the top right):

- **General → Default file manager** makes SFE open your folders from other apps, Super+E and “Show in folder”. **Undo** gives them back.
- **General → Start in Overview** chooses whether SFE opens on the Overview page or your home folder.
- **Theme** picks colours, fonts and icons; **Keyboard** changes any shortcut (F1 lists them all).
- **Files** turns on extras that start off: Free up space, Recover deleted files and Send to phone.

Your settings live in `~/.config/sfe`. `/usr/share/doc/sfe/README.Debian` (`README.Fedora` on Fedora) explains how to make SFE the system file chooser too.

### Open SFE with Super+E

On **Xfce**, Settings → General → Default file manager is enough: Super+E starts Xfce's preferred file manager, which that button changes. SFE is also listed in Xfce's own Settings → Default Applications → Utilities.

Xfce starts Thunar in the background when you log in. While it runs, folders on the desktop and “Show in folder” in other apps still open in Thunar. To stop that, open Xfce's Settings → Session and Startup → Current Session, set the Restart Style of **Thunar** to **Never**, press **Quit Program** (finish any Thunar copies first), then **Save Session**.

On **GNOME** (Fedora's default desktop), Super+E opens the default file manager, so turning on Settings → General → Default file manager is enough. To do it from a terminal:

```bash
xdg-mime default app.sfe.Sfe.desktop inode/directory
```

### Uninstall

Debian or Kali:

```bash
sudo apt remove sfe
```

Fedora:

```bash
sudo dnf remove sfe
```

This removes the program but keeps your settings, so a later reinstall picks up where you left off.

### Remove leftover files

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

To build your own Debian or Ubuntu package with a menu entry instead, run `./scripts/package-deb.sh` and `sudo apt install ./target/package/sfe_*.deb`. A package built this way runs on that release and newer ones.

Use the release build for everyday use: debug builds (`target/debug`) play video and scroll noticeably slower. If previews, thumbnails or drives misbehave, open **Settings → Diagnostics** and press **Run**; it names any missing package.

## Planned

- A terminal version (TUI) that shares the same engine, settings and themes
- Sandboxed WebAssembly plugins
- Flatpak and AppImage packages
- Retro themes: 1-bit and green phosphor

Design notes live in [`docs/design/`](docs/design/) and [`docs/sfe-visual/design.md`](docs/sfe-visual/design.md).

## Credits

SFE is a fork of [Strata](https://github.com/lgse/strata) by LGSE Ltd., released under the MIT licence; Strata's original README is kept in [`docs/upstream-strata-readme.md`](docs/upstream-strata-readme.md). Interface text uses Source Sans 3 and code uses Source Code Pro; JetBrains Mono, Red Hat Text and Red Hat Display are bundled too (all SIL Open Font License), and so is CozetteVector (MIT) for the 8-bit themes. The optional models are the Ocrs models (CC BY-SA 4.0) and all-MiniLM-L6-v2 by sentence-transformers (Apache 2.0), downloaded only on request and run with rten. Icons come from Lucide and Catppuccin, and from Pixelarticons (MIT) in the pixel themes; the optional icon packs come from Tabler, Phosphor and Iconoir, and the optional palettes from their own projects. Full notices are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

## Licence

MIT. See [`LICENSE`](LICENSE).
