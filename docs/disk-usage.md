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
