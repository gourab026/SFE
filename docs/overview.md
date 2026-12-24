# Overview

SFE opens on the Overview, unless **Settings → General → Start in Overview** is off. It shows
how full your drives are, what fills them, and the way back to recent files and projects.

## Drives

Pick a drive to see its free space and a line of the last 30 days. Point at the line to read a
day. SFE notes a drive's free space at most once a day while it runs, so days without SFE have
no point of their own.

**Count this drive** adds up what fills it. SFE never starts this by itself, and only one drive
is counted at a time. The count goes on while you work or leave the page, and stops when you
press **Stop** or release the drive.

- **Folders** lists the largest folders. On the drive with your home folder, the folders inside
  it stand next to the drive's other top folders. Choose one to open it.
- **Types** groups files by their extension. Everything in the places programs and games are
  installed to counts as **Apps and games**.
- Sizes are the space taken on disk, by the same rules as [Disk Usage](disk-usage.md).
- **This week** compares with a count made six to eight days before. When the closest one is
  older or newer, or the last count is more than a day old, the heading gives a date instead. There is nothing to compare with after
  the first count.
- One count a day is kept, up to ten for a drive.

## Numbers

- **Changed this week** comes from the last count of the home drive. Hidden folders and folders
  tools fill on their own, such as `node_modules`, are left out.
- **Can be freed** is what [Free up space](free-up-space.md) found last. It is there only while
  that is turned on.
- **Trash** is the size of your home folder's Trash.

Network drives and drives that are not mounted are not shown here. They are in the sidebar.

## Where it is kept

`~/.local/state/sfe/drives.json` holds free space by day and the counts, with folder names. It
stays on this computer. Deleting it only clears the history.

The counting is `strata_fs::services::drive_summary`; `src/ui/drive_summary.rs` runs it for all
windows, and `src/ui/window/overview_page/` draws the page.
