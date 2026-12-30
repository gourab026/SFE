<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sfe-logo-dark.svg">
    <img src="docs/assets/sfe-logo-light.svg" alt="SFE" width="300">
  </picture>
</p>

<p align="center"><strong>Smart File Explorer: a keyboard-first file manager for Linux.</strong><br>Written in Rust with GTK 4. Free, open source, and your files stay on your computer.</p>

<p align="center">
  <a href="https://github.com/gourab026/SFE/releases/latest"><img alt="Latest release" src="docs/assets/release-badge.svg"></a>
  <a href="LICENSE"><img alt="Licence: MIT" src="docs/assets/licence-badge.svg"></a>
  <a href="https://sentrint.com"><img alt="Sentrint security scan: built in" src="docs/assets/sentrint-badge.svg"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#see-it-work">See it work</a> ·
  <a href="docs/features.md">All features</a> ·
  <a href="#keys-to-start-with">Keys</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#questions">Questions</a>
</p>

![A film of SFE told against a clock: a taxi comes in 75 seconds and seven jobs are on a list. Four scans are named after the text on them and the boiler warranty is found, a program dressed up as a photo is stopped, copies of a film and similar photos are removed, a copy goes on after a power cut, changes in a project are committed with Git and the history is shown, and a security scan runs while files are previewed, restored, moved, searched for, kept for seven days and shown in other themes. The scan finds seven problems, one of them a password in the code, and the steps that fix one are copied. Every job is crossed off as the clock reaches zero](docs/assets/sfe-film-0.7.6.webp)

<p align="center"><sub>SFE 0.7.6 with made-up files and scan results. The security scan is optional and uses Sentrint, an online service.</sub></p>

![A one-minute film of SFE: six photos without names are renamed at once and the renaming is undone, files are previewed without opening them, a plain sentence finds two PDFs, the Overview names what fills the drive, five of six identical copies are ticked, photos move across a split view, files from two folders wait on the shelf, a project's page and the list of all projects are scrolled, a security scan finds seven problems and the steps that fix one are copied, the undo history opens, then tags, folder styles, unpacking an archive, comparing folders, photos by date, sending to a phone, connecting to a server, moving a sidebar section, the quick menu and nine themes](docs/assets/sfe-film.webp)

<p align="center"><sub>SFE 0.7.4 with made-up files, projects and scan results. The security scan is optional and uses Sentrint, an online service.</sub></p>

## See it work

Click a clip to see it larger.

<table>
  <tr>
    <td width="50%" valign="top"><a href="docs/assets/clips/preview.webp"><img src="docs/assets/clips/preview.webp" alt="Moving down a list with the arrow keys while the panel beside it shows photos, Python code, a PDF and Markdown"></a><br><b>Preview without opening</b><br>Pictures, video, audio, PDF, code, Markdown and archives, beside the list.</td>
    <td width="50%" valign="top"><a href="docs/assets/clips/search.webp"><img src="docs/assets/clips/search.webp" alt="Typing PDFs from last week over 10 MB, which turns into a type, a date and a size filter and leaves two files"></a><br><b>Search in plain words</b><br>A sentence becomes filters you can change and save. No AI, and nothing leaves your computer.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><a href="docs/assets/clips/split.webp"><img src="docs/assets/clips/split.webp" alt="Selecting four photos and dragging them from Downloads to the folder in the other half of the window"></a><br><b>Split view</b><br>Two folders side by side, or four at once. Drag between them, or press Shift+F6 to move.</td>
    <td width="50%" valign="top"><a href="docs/assets/clips/shelf.webp"><img src="docs/assets/clips/shelf.webp" alt="Collecting files from two folders on the shelf, then copying all four into a third folder"></a><br><b>The shelf</b><br>Collect files from several folders, then copy or move them together.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><a href="docs/assets/clips/rename.webp"><img src="docs/assets/clips/rename.webp" alt="Renaming six photos at once, with every new name shown before anything changes"></a><br><b>Rename many at once</b><br>Check every new name first. One Ctrl+Z takes the whole batch back.</td>
    <td width="50%" valign="top"><a href="docs/assets/clips/project.webp"><img src="docs/assets/clips/project.webp" alt="Going to a project by typing its name, then scrolling its page: the stages, the files changed last, what is worth a look, key numbers, and the files changed on each day"></a><br><b>A home for each project</b><br>Where you left off, what needs a look, and what changed each day. Beside your files, notes and tasks; nothing is moved.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><a href="docs/assets/clips/projects.webp"><img src="docs/assets/clips/projects.webp" alt="Opening All projects from the sidebar: what is worth a look, the busiest projects, and a table with each project's stage, last 30 days, next task, last change and size"></a><br><b>All projects at a glance</b><br>Stage, activity, next task and size of every project, from electronics to films. No AI, and nothing leaves your computer.</td>
    <td width="50%" valign="top"><a href="docs/assets/clips/scan.webp"><img src="docs/assets/clips/scan.webp" alt="Starting a security scan of an example project from its Files tab, waiting for it, then opening its results: a grade, the problems by severity and folder, and how to fix one"></a><br><b>Security scans, if you want them</b><br>Have a project's code on GitHub checked by <a href="https://sentrint.com">Sentrint</a> and read the results here. Off until you turn it on.<br><sub>The project and its problems in this clip are examples.</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center" valign="top"><a href="docs/assets/sfe-themes.webp"><img src="docs/assets/sfe-themes.webp" alt="The same folder in six themes: SFE Tide, Catppuccin Latte, Nightfox, Gruvbox, Pixel Light and 8-bit Dark"></a><br><b>113 themes, light, dark and 8-bit</b><br>Follow your desktop, pick one, or make your own part by part.</td>
  </tr>
</table>

<details>
<summary><b>More of what it does</b></summary>
<br>

- **See what takes space:** The [Overview](docs/overview.md), [Disk Usage](docs/disk-usage.md), [duplicates](docs/duplicates.md) and [Free up space](docs/free-up-space.md)
- **Reach other places:** [Windows and NAS shares, SSH, FTP, WebDAV and NFS](docs/connect-to-server.md), phones, and [Send to phone](docs/send-to-phone.md) with a QR code
- **Compare:** [Two folders](docs/compare-folders.md) or [two files](docs/compare-files.md), and copy only what differs
- **Organise:** [Colour tags](docs/file-tags.md), [folder styles](docs/folder-styles.md), your own sidebar sections, photos by date
- **Check your code:** [Security scans](docs/security-scans.md) by Sentrint, an online service. Optional, and it needs a key
- **Stay safe:** Undo history, copies you can pause and verify, [recovery of deleted files](docs/recover-deleted-files.md), previews in a [sandbox](docs/preview-sandbox.md)
- **Find by content:** Optional, and all on your computer: [text in pictures](docs/text-recognition.md) and [search by meaning](docs/meaning-search/design.md)
- **In 13 languages:** English, French, German, Spanish, Italian, Brazilian Portuguese, Hungarian, Russian, Japanese, Korean, Vietnamese, Simplified and Traditional Chinese

The full list is in [docs/features.md](docs/features.md).

</details>

## Install

Download the file for your system from [Releases](https://github.com/gourab026/SFE/releases/latest), then run its command in the folder you saved it to.

| Your system | File | Command |
|---|---|---|
| Debian 13 or newer, Kali, Ubuntu 26.04 | `.deb` | `sudo apt install ./sfe_*_amd64.deb` |
| Fedora 44 or 45 | `.rpm` | `sudo dnf install ./sfe-*.x86_64.rpm` |
| Another recent system | `.AppImage` | `chmod +x sfe-*.AppImage`, then open it |
| Bazzite and others with Flatpak (test version) | `.flatpak` | `flatpak install --user ./sfe-*.flatpak` |

All need a 64-bit Intel or AMD computer, and all but the Flatpak glibc 2.39 or newer. The AppImage uses your system's GTK 4, GtkSourceView 5, Poppler, GStreamer, libarchive and bubblewrap; see [packaging](docs/packaging.md#appimage).

SFE is early. It runs well enough for daily use on the author's machine, so please [report what breaks](https://github.com/gourab026/SFE/issues/new).

[Step by step, updating, Super+E and uninstalling](docs/install.md)

## Keys to start with

| Keys | What they do |
|---|---|
| `Ctrl+J` | Quick menu: any place, command or setting |
| `Ctrl+K` | Search files |
| Arrow keys, `Space` | Move, and show or hide the preview |
| `F3`, `Shift+F3` | Split side by side, or one above the other |
| `Shift+F5`, `Shift+F6` | Copy or move to the other half |
| `F2` | Rename one item or many |
| `Ctrl+Alt+B` | Put on the shelf |
| `Ctrl+Shift+P` | Go to a project |
| `Ctrl+Z`, `Ctrl+Alt+Z` | Undo, and the undo history |
| `F1` | Every key, and **Settings → Keyboard** changes them |

## Questions

<details>
<summary>How is it different from Strata?</summary>
<br>

SFE started as a fork of [Strata](https://github.com/lgse/strata), the GTK 4 file manager by LGSE Ltd. It keeps Strata's engine and adds its own features, look and packages. It uses `~/.config/sfe`, so both can be installed together. The differences are listed in [docs/features.md](docs/features.md#how-sfe-differs-from-strata).

</details>

<details>
<summary>Does it send anything about me or my files?</summary>
<br>

No. SFE needs no account and has no tracking. It goes online to look for a new version, which you can turn off in **Settings → Updates**, and for things you ask for: a server you connect to, or a font, icon pack or optional search model you download.

[Security scans](docs/security-scans.md) are the one feature that uses an account, with Sentrint. They are off until you turn them on. SFE then sends the address of your GitHub repository, the branch and the commit, never your files.

</details>

<details>
<summary>Can it be my default file manager?</summary>
<br>

Yes: **Settings → General → Default file manager**, and **Undo** there gives it back. For Super+E on Xfce and GNOME, see [docs/install.md](docs/install.md#open-sfe-with-supere).

</details>

<details>
<summary>A preview, thumbnail or drive does not work. What now?</summary>
<br>

Open **Settings → Diagnostics** and press **Run**. It names any package that is missing.

</details>

## Build from source

You need Rust 1.99.1, GTK 4.12 or newer and glibc 2.39 or newer. The packages to install first are in [docs/install.md](docs/install.md#build-from-source).

```bash
git clone https://github.com/gourab026/SFE.git
cd SFE
cargo build --release
./target/release/sfe
```

Planned next: a terminal version with the same engine, sandboxed plugins and a Flatpak. Design notes are in [`docs/design/`](docs/design/).

## Credits

SFE is a fork of [Strata](https://github.com/lgse/strata) by LGSE Ltd., released under the MIT licence; Strata's original README is kept in [`docs/upstream-strata-readme.md`](docs/upstream-strata-readme.md). Interface text uses Source Sans 3 and code uses Source Code Pro; JetBrains Mono, Red Hat Text and Red Hat Display are bundled too (all SIL Open Font License), and so is CozetteVector (MIT) for the 8-bit themes. The optional models are the Ocrs models (CC BY-SA 4.0) and all-MiniLM-L6-v2 by sentence-transformers (Apache 2.0), downloaded only on request and run with rten. Icons come from Lucide and Catppuccin, and from Pixelarticons (MIT) in the pixel themes; the optional icon packs come from Tabler, Phosphor and Iconoir, and the optional palettes from their own projects. Full notices are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).

The photos in the pictures above are by NASA, which does not endorse SFE.

## Licence

MIT. See [`LICENSE`](LICENSE).
