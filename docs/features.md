# Features

Everything SFE does, in short. The [README](../README.md) shows the main ones in motion.

## What it does

- **Columns, list and icon views.** Folders open to the right, and the arrow keys move between them.
- **Split view.** F3 opens the current folder beside the one you're in. Shift+F3 stacks the two halves instead. With several tabs open, drag one onto the left, right, top or bottom of the window to show it there beside the current tab. Dragging a folder from the files or the sidebar onto an edge opens it there too, and the tab bar or **+** opens it in a new tab. F3 closes the split again. The **More** menu offers one, two or four panes; four need a window with room for them. Shift+F5 copies the selection to the other pane, Shift+F6 moves it; with four panes they ask which one.
- **Previews without opening anything.** Space previews video, audio, images, PDFs, code, Markdown and archives. Two halves of a split view can preview two files at once; with four panes previews are off.
- **Your own players and editors.** A preview's **More** menu lists the apps installed for that file type. Picking one pauses the preview; in mpv, VLC, Celluloid or MPlayer the video continues from the same second.
- **Rename many files at once.** Select several items and press F2: find and replace, add numbers, and check every new name in a live preview before anything changes. Names that would clash are refused. Pictures can take their names from the text in them, such as the title of a scan; that needs the text recognition download.
- **Archives.** Extract ZIP, 7z, RAR, TAR (plain, gz, xz, bz2, zst), single gz, xz, bz2 and zst files, ISO, CAB, DEB, JAR, CBZ and CBR from the right-click menu, and mount an ISO to open it like a drive. See [docs/archives.md](archives.md).
- **Tabs**, global search, custom actions, network shares and phones through GVfs.
- **Every command has a key.** F1 lists them all, and Settings → Keyboard rebinds them.
- **113 themes, and a Theme page to make your own.** A new install follows your desktop's theme. SFE Tide is its own look: deep navy and a cyan accent. Edit any theme's colors part by part, try another theme's accent in one click, import and export theme files, or add your own CSS.
- **Fonts and icons on request.** Add font files for SFE alone, or download free fonts (interface, monospace, pixel and Noto). Swap the interface icons for Tabler, Phosphor or Iconoir. Nothing is fetched until you choose it, and every file is checked against a pinned fingerprint.

SFE keeps its settings in `~/.config/sfe`, so it runs alongside Strata without touching Strata's settings.

## More in detail

| Feature | What you get |
|---|---|
| **Search in plain words** | Type "PDFs from last week over 10 MB" and SFE turns it into type, date and size filters you can change and save. No AI, and nothing leaves your computer. See [docs/search.md](search.md). |
| **Folders open in place** | In List view, the arrow before a folder, or the Right key, shows its items below it. |
| **Type to jump** | Press a letter to go to the next file that starts with it. |
| **Compare two folders** | See what differs and copy only that. Nothing is deleted. See [docs/compare-folders.md](compare-folders.md). |
| **Shelf** | Collect files from several folders with Ctrl+Alt+B, then copy or move them together. See [docs/shelf.md](shelf.md). |
| **Disk Usage** | Right-click an empty space or a drive to see what fills it, largest first. See [docs/disk-usage.md](disk-usage.md). |
| **Undo history** | Ctrl+Alt+Z lists what Undo would take back. |
| **Select by pattern** | Ctrl+S, then `*.pdf`, selects every matching name. |
| **Rotate pictures** | Turn JPEG and PNG pictures without losing quality, many at once. Ctrl+Z turns them back. |
| **Wallpaper, print, email, Bluetooth** | In the right-click menu of a picture, a PDF or any file. |
| **Rules that keep watch** | A project's folder rules also run while its page is closed, and SFE suggests a rule after repeated moves. You still review every move. |
| **Match desktop theme** | SFE uses the colors of your desktop's GTK theme and changes with it. |
| **Swipes and notifications** | Swipe with two fingers to go back and forward, and get a desktop notification when a long copy ends. |
| **Projects** | Keep the folders, files, apps and links of one project together, in its own color, without moving anything. Open project brings back its tabs, split view, apps and terminal in one click. Its page shows where you left off, what is worth a look and how many files changed each day, with stages, notes, a checklist, snippets, Git status, its own actions, and rules that find new files for it. All projects compares them in one list. Ctrl+Shift+P jumps to a project and Ctrl+Alt+P starts one. See [docs/projects.md](projects.md). |
| **Security scans** | Have the code a project has on GitHub checked by [Sentrint](https://sentrint.com), an online service, and read the problems and their fixes in SFE. Needs a Sentrint key. SFE never sends your files. Off until you turn it on. See [docs/security-scans.md](security-scans.md). |
| **Recover deleted files** | Right-click a drive to search it for deleted photos, documents or anything else and save them on another drive. Uses PhotoRec; the drive is only read. Off until you turn it on. |
| **Updates from Settings** | Settings → Updates tells you about a new version, then downloads, checks and installs it when you say yes and enter your password. For the Debian package. |
| **LocalSend from Flatpak and Snap** | Send to → LocalSend now finds Flatpak and Snap copies too, and Settings says what is missing when there is none. |
| **Folder styles** | Right-click → More → Customize… gives folders two-color blends, glass, metal and wood looks, 16 shapes, about 100 icons, letters or your own picture. Style many at once, save your favourites, or set a style by folder name. |
| **Send to phone** | Right-click → Send to → Phone (Wi-Fi)… shows a QR code; your phone downloads the files, or a folder as one zip, over your own Wi-Fi. A secret link, private network only, ends after 10 minutes. Off until you turn it on. |
| **Overview start page** | SFE opens on a page that shows how full your drives are and what fills them, with your recent files and projects. See [docs/overview.md](overview.md). |
| **Drive space at a glance** | Every drive in the sidebar shows a usage bar with "X free of Y" under it, red when nearly full; unmounted drives say so. |
| **Snap tabs side by side** | Drag a tab, or a folder, onto the left, right, top or bottom of the window to split beside it; F3 unsnaps. **More** also offers four panes at once. |
| **Free up space** | Finds thumbnails, app caches and old downloads; you choose what goes to the Trash. Off until you turn it on. |
| **Colour tags** | Coloured dots on files and folders, and a sidebar list of everything with each colour. |
| **Easy Connect to server** | Windows/NAS shares, SSH, FTP, WebDAV/Nextcloud and NFS with simple fields; `~/.ssh/config` hosts in one click, saved servers, and an optional remembered password. |
| **Install AppImages** | Open an AppImage and SFE offers to install it: it moves to `~/Applications` and gets an entry in the app menu. Or run it once. Right-click an installed one to uninstall it. See [docs/appimages.md](appimages.md). |
| **Default file manager in one click** | Settings → General makes SFE open your folders, including Super+E on Xfce. |
| **Reorganised Settings** | Grouped pages (Basics, Look, More) with search that finds any option. |
| **Status bar and effects** | Item counts and free space at the bottom; optional subtle motion effects. |

## How SFE differs from Strata

SFE keeps Strata's core: its Rust engine for listing, sorting, copying and trash, its GTK 4 interface (through [gtk-rs](https://gtk-rs.org/)), and its previews built on GStreamer, GtkSourceView and Poppler. On top of that:

- **Split view.** F3 opens a second folder beside the first (Shift+F3 stacks them), or drag a tab or a folder onto an edge of the window to snap it beside the current one; **More → Split the view** also shows four panes; Shift+F5 and Shift+F6 copy or move to another pane, and so do **Copy to pane** and **Move to pane** in the menu of a file; split tabs come back after a restart.
- **Folders open in place.** In List view, the arrow before a folder (or Right) lists its items below it, and Left closes it again.
- **Type to jump.** Press a letter to go to the next file that starts with it; Settings → Search → Typing in a file list brings back filtering instead.
- **Search filters**: type, date and size as chips you can edit, searches you can save, and plain sentences such as "PDFs from last week over 10 MB", which become those chips. No AI, nothing leaves the computer; see [`search.md`](search.md).
- **Quick menu** (Ctrl+J): type to reach any place, command or setting, and change switches and choices without leaving the panel; see [`keyboard-navigation.md`](keyboard-navigation.md#quick-menu).
- **Shelf**: collect items from several folders (Ctrl+Alt+B), then copy or move them together; see [`shelf.md`](shelf.md).
- **Compare two folders** and copy only the differences you leave checked; nothing is deleted; see [`compare-folders.md`](compare-folders.md).
- **Undo history** (Ctrl+Alt+Z) lists the last 32 steps.
- **Folder rules that keep watch**: a project's rules also run while its page is closed and tell you what is waiting; you still review every move. After repeated moves SFE suggests likely folders, or a rule; see [`projects.md`](projects.md).
- **Two-finger swipes** on a touchpad go back and forward, and a desktop notification tells you when a long copy ends.
- **Bulk rename** with find and replace, numbering, a live preview and clash checks; one Ctrl+Z undoes the whole batch.
- **Open With from the preview.** Lists the installed apps for the file; video continues from the same second in mpv, VLC, Celluloid or MPlayer.
- **Jump to folder knows zoxide.** Ctrl+Shift+K also lists the folders you visit in the terminal with zoxide, and forgives a typo or two.
- **File tags** in Properties (Alt+Enter), stored where Dolphin keeps them so both see the same tags; see [`file-tags.md`](file-tags.md).
- **Free up space** (off by default): finds thumbnails, app caches, old downloads and rebuildable project folders such as `node_modules` in your home folder; you pick what goes to the Trash; see [`free-up-space.md`](free-up-space.md).
- **Storage overview**: the sidebar's Devices section always lists This computer (`/`), plus Home drive when your home folder is on its own partition, and each local drive shows a bar for how full it is (red above 90%) with its free space underneath; a drive that is not mounted says so. The **Overview** page shows each drive's free space over the last 30 days and, once you ask it to count, its largest folders and file types; see [`overview.md`](overview.md). SFE opens on it; turn off Settings → General → Start in Overview to open your default folder instead. **Disk Usage…** in a drive's or folder's menu shows what fills it, biggest first; see [`disk-usage.md`](disk-usage.md).
- **Recover deleted files** (off by default): searches a drive for deleted or lost files with PhotoRec and saves them on another drive; the drive is only read, and PhotoRec runs without administrator rights; see [`recover-deleted-files.md`](recover-deleted-files.md).
- **Send to phone** (off by default): Send to → Phone (Wi-Fi)… shows a QR code; your phone downloads the chosen files (folders as a zip) over your own network for 10 minutes; see [`send-to-phone.md`](send-to-phone.md).
- **Share on Network** (off by default): More → Share on Network… in a folder's menu lets Windows, Mac, Linux and phones open the folder through Samba, with a password you choose in Settings; see [`share-on-network.md`](share-on-network.md).
- **Folder styles**: right-click → More → Customize… changes a folder's colors, finish, texture, shape and symbol, for one folder or many; see [`folder-styles.md`](folder-styles.md).
- **Photos by date**: in the icons view, sort menu → Group by date taken shows a folder by month, with a list of months to jump to; it can include the photos in subfolders; see [`preferences.md`](preferences.md#photos-by-date).
- **Your own sidebar sections**: right-click the sidebar → New section, name it, and drag pinned folders in. Every section, built-in ones too, moves up or down by its heading; see [`keyboard-navigation.md`](keyboard-navigation.md#arrows-the-header-and-the-sidebar).
- **Colour tags**: right-click → More → Colour tag puts a coloured dot on items, and the sidebar's Tags section lists every item of a colour; see [`file-tags.md`](file-tags.md#colour-tags).
- **Find duplicates** from a folder's menu: identical files grouped by content, the biggest wins first, and you choose which copies go to the Trash. A second tab finds similar photos; see [`duplicates.md`](duplicates.md).
- **Git status badges**: an opt-in integration in Settings → Integrations marks conflicted, modified, staged and untracked files; see [`integrations/git/README.md`](../integrations/git/README.md).
- **Text in pictures**: download the optional Ocrs models in Settings and Recognize Text reads, lets you correct, and copies the text in a picture, on this computer; see [`text-recognition.md`](text-recognition.md). Turn the row on and the search window (Ctrl+K) also finds pictures in folders you choose by the words in them; it is off by default and warns first, because the stored text can hold personal documents; see [`picture-text-search/design.md`](picture-text-search/design.md).
- **Search by meaning**: an optional 23 MB model (all-MiniLM-L6-v2) lets the search window list **Related** files by what they are about, not only by their exact words, so "tax bill" finds an accountant's invoice letter. It reads file names where search looks and the text of documents (text, code, PDF) in folders you choose, on this computer, at low priority; off by default; see [`meaning-search/design.md`](meaning-search/design.md).
- **Compare two files**: select two and choose Compare Files for a themed line-by-line diff; see [`compare-files.md`](compare-files.md).
- **Easy Connect to server**: pick Windows/NAS share, SSH, FTP, WebDAV/Nextcloud or NFS, type the server's name, and connect; SSH hosts from `~/.ssh/config` are one click, a pasted `\\nas\share` just works, and FTP and WebDAV are encrypted by default; see [`connect-to-server.md`](connect-to-server.md).
- **Free space in the status bar**: the current folder's drive shows how much room is left next to the selection size.
- **Optional effects** (Settings → Effects): a brief glitch on the folder name when you open a folder, and soft particles behind the sidebar; both off by default and still while Reduce motion is on.
- **Copies you can follow and stop:** each copy shows a speed graph and the time left, and its card can pause and resume it. Turn on Settings → Files → Copy one at a time and new copies wait their turn.
- **Links:** right-click → More → Create Link puts a link beside the item, and Paste as Link links to what you copied; Ctrl+Z takes it back.
- **Select by pattern:** Ctrl+S, or **Select by Pattern…** in an empty space's menu. `*` stands for any text and `?` for one character; `*.jpg, *.png` takes either, and plain text matches any name that contains it.
- **Rotate pictures:** right-click → More → **Rotate Left** or **Rotate Right**, for one or many JPEG and PNG pictures. A JPEG's picture data is not touched, only the note that says which way up it is; a PNG is saved again without loss (up to 16 megapixels). Undo turns them back.
- **Set as Wallpaper:** right-click → More, on GNOME, Cinnamon, MATE, Xfce, KDE Plasma, Budgie and Pantheon.
- **Print…:** right-click → More, for pictures and PDFs.
- **Send to → Email… and Bluetooth…** hand files to your mail program or Bluetooth. They show when this computer has one, and only for files.
- **New from Template:** files in your Templates folder are offered in the right-click menu; the new file opens for renaming at once.
- **Copies that say what is wrong:** SFE asks before a copy that will not fit, goes on past a file it cannot copy and lists it at the end, shows what a slow pendrive has really stored, and offers to delete an unfinished copy left on a drive.
- **Copies that can go on:** after a crash or an unplugged drive, SFE asks whether to **Continue** or **Discard** the copy or move that was cut off. Continue keeps the files that are whole, starts a half-written one again, and leaves a file you changed in the meantime alone; a move deletes an original only after comparing it with its copy, byte by byte. It works between drives of this computer, not with phones or network places, and small copies (under 64 MB and 200 files) are not written down.
- **Plug in and back up:** right-click a drive → **Back up to this drive…** and choose the folders once. Each time the drive is plugged in, SFE compares them and asks: "12 new files, 3 changed files. Back up?" Nothing that was backed up is deleted; a version that gets replaced moves to **Older versions** in a folder with the date. The drive is known by its ID, not its name, and the files are ordinary files in **SFE Backup** that any computer can open. Links are left out on FAT, exFAT and NTFS drives, and so are the cache folder, the Trash and other drives inside a chosen folder.
- **Check File Types…** (a folder's menu, under More) lists files whose ending doesn't fit what is inside, such as a PNG picture named `.pdf`, and renames the ones you tick. It also names programs that are called like a document; opening one of those asks first.
- **What's using this?** (More) names the programs that have a file or a folder open. When a drive won't eject, SFE names them too. Linux only shows your own programs.
- **Previous Versions…** (More) shows a file or folder as it was in the snapshots of a Btrfs or ZFS drive, and brings an old version back as a copy beside today's. SFE makes no snapshots itself; Snapper, for example, does.
- **Keep for 7 days** (More) puts a file in the Trash after a week, with Undo. **Keep for good** in the same place takes that back. SFE has to run for it to happen; if it doesn't, the file waits until the next start.
- **A dot on new files** shows what came into Downloads since your last visit. Settings → Browsing can show it in every folder, or turn it off.
- **Choose the rows of the right-click menu** in Settings → Browsing. See [`preferences.md`](preferences.md).
- **Git in projects:** commit, push, pull, branches, history and conflicts on a project's page. See [`projects.md`](projects.md#git).
- **Verify copies** (Settings → Files → File transfers): each copy is read back and compared with the original before it is kept.
- **Thumbnails on network drives** is a setting, off by default, so remote folders stay fast.
- **A new look:** a theme that follows your desktop, SFE Tide as its own, Source Sans 3 with Source Code Pro for code, theme-colored file icons, a logo of its own, and a drag card that names what you drag and where it will land.
- **12 more palettes:** Kanagawa Lotus, Kanso (Zen, Ink, Mist, Pearl), Nightfox, Dayfox, Terafox, Mellow, Mellow Light and Zenbones (dark and light).
- **A Theme page:** edit a theme's colors part by part with a readability warning, try another theme's accent, import and export theme files, and edit your own CSS.
- **Fonts and icon packs:** font files for SFE alone, free font downloads, and the Tabler, Phosphor and Iconoir icon packs, each file pinned and checked.
- **Its own identity:** the `sfe` command and `~/.config/sfe`, so it runs beside Strata; the updater and Strata's system integrations are off unless you turn them on.
- **Fixes**, among them a crash when closing a window after using Open With, split view losing keyboard commands, and Markdown previews breaking paragraphs at line ends.
- **A Debian package** built by `scripts/package-deb.sh`.

Strata's own README is kept in [`upstream-strata-readme.md`](upstream-strata-readme.md).
