# AppImages

An AppImage is an app in one file. Open one in SFE and it offers two ways to use it:

- **Install** moves the file to `~/Applications`, makes it executable and adds the app to the
  app menu, with its own name and icon.
- **Run once** makes it executable and starts it where it is.

Opening an AppImage that is already in the app menu, or a link to one, starts it. This also goes for apps another
tool installed, such as AppImageLauncher or Gear Lever. **Open With…** still opens the file in
any other app.

Installing a newer version replaces the one SFE installed before, and the old file goes to the
Trash. An existing file in `~/Applications` is never overwritten.

To remove an app, right-click its file in `~/Applications` and choose **Uninstall app…**. The
file goes to the Trash and the entry disappears. SFE only offers this for apps it installed.
The app's own settings stay.

## Safety

An app runs with all your permissions, whether it is installed or run once. SFE does not check
who made it, so only use apps you trust.

Before you choose, SFE reads the app's name, version and icon in the same sandbox as previews,
without starting the app. From the app's launcher it takes a fixed list of keys only.

## When an app does not start

Most AppImages open their own file with FUSE, and older ones need `libfuse2`, which many
systems no longer install. When something is missing, SFE starts the app in a way that unpacks
it to a temporary folder first. That needs no FUSE, but each start is slower. SFE decides this
when it installs the app; after installing FUSE, uninstall the app and install it again to
change it.

SFE tells you when an app cannot run at all:

- It is made for another type of processor.
- It is too old to unpack itself, and `libfuse2` is missing. The package is called `libfuse2`,
  `libfuse2t64`, `fuse2` or `fuse-libs`, depending on your system.
- The drive does not let programs run, as with some USB drives. Installing copies the app to
  your home folder.

An app can still need something else that SFE does not see, such as a newer glibc. Start it in
a terminal to read its message.

`unsquashfs` (from `squashfs-tools`) and Bubblewrap are needed to read the name and icon.
Without them the app gets its file name and a general icon.

If AppImageLauncher's background service watches `~/Applications`, it may add a second entry
for an app SFE installs. Use one of the two tools for that folder.

## Where things are

| What | Where |
|---|---|
| Apps | `~/Applications` |
| Entries | `~/.local/share/applications/sfe-appimage-*.desktop` |
| Icons | `~/.local/share/sfe/appimages` |

The work is in `strata_fs::services::appimage`; `src/ui/browser/appimage.rs` has the dialogs.
