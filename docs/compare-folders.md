# Compare folders

Select two folders and choose **Compare Folders**, or, in split view with two panes, choose **Compare with the
Other Half…** from the menu of a folder's empty space. SFE lists what differs and copies only
what you leave checked, from the first folder to the second. **Swap** turns the direction around.

- Two files are the same when their size and date match. When only the dates differ, SFE reads
  both files and compares their contents.
- New files, new folders and files that replace an older one are checked. A file that would
  replace a newer one, or one of the same date, is not: check it yourself if you want it.
- Files that exist only in the destination are counted and left alone. Nothing is deleted.
- A name that is a file on one side and a folder or link on the other is left alone too.
- Links are compared by where they point and are not followed.

Before copying, SFE checks that the chosen files are still as they were compared; if not, it
compares again. The copy runs like any other: it shows in the progress dock and Undo reverts it.
Differences in several subfolders are copied one folder after another, each with its own Undo
step. Cancelling one stops the rest.

Folders on network shares are not compared. The comparison is
`strata_fs::services::folder_compare`, the window `src/ui/browser/compare_folders.rs`.
