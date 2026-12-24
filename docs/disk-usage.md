# Disk usage

**Disk Usage…** is in the menu of a folder's empty space and of every drive under Devices.
It measures everything inside, hidden files included, and lists the largest items first.
Choose a folder to look inside it, a file to show it in its folder, and **Open Folder** to
leave for the folder on screen. Nothing is deleted from this window.

- Sizes are the space taken on disk, so a sparse file counts only what it stores.
- A file with several hard links counts once. Symbolic links are not followed.
- Other drives mounted inside the folder are left out, and so are network folders.
- Items under 1 MiB, and all but the 200 largest, are added up in one line at the end.
- Folders SFE may not read are counted below the total. Measuring `/` usually has some.

The scan is `strata_fs::services::disk_usage`; closing the window stops it.

## Folder sizes in the list

**Settings → Files → Folder sizes in the list** shows the same totals in List view's Size
column, in place of each folder's item count. It is off by default.

- Only folders in view are measured, two at a time. The item count stays until the total is
  known, and scrolling away or leaving the folder stops the measurement.
- A total is kept until SFE changes something inside the folder, an item is added to or
  removed from the folder itself, or you refresh. A change another program makes deeper
  inside shows after a refresh.
- Links, network folders, folders with a network share mounted inside, and system folders
  such as `/proc` keep their item count.
- Sorting by size uses the totals known so far. With the largest first, folders not measured
  yet stay on top until they are, so the order becomes complete by itself; with the smallest
  first they stay last until you scroll to them.

The totals come from `strata_fs::services::folder_sizes`, which uses the scan above.
