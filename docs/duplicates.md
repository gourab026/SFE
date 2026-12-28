# Find duplicates

Right-click an empty part of a folder and choose **Find Duplicates…** to list the files under it
that have identical content.

- Files are grouped by size, then by a SHA-256 hash of their first 64 KiB, then by a hash of the
  whole file. Same name or date is never enough; only identical bytes are.
- Hidden files and folders, symbolic links and empty files are skipped, and so are drives mounted
  inside the folder. Hard links to one file count once, since removing one frees nothing.
- Network shares are refused: reading every file over the network would be slow.
- The sets that would free the most space come first, up to 500 of them.
- Nothing is chosen at first, and **Move to Trash** stays off while every copy of a set is chosen.
- Before anything moves, each chosen copy and the copies it leaves behind are checked again. A set
  where any copy changed or vanished since the search is left alone, and the dialog says so.
- Chosen copies go through the usual Move to Trash, so they can be undone or restored.

## Similar photos

The second tab, **Similar photos**, lists photos that look nearly the same: several shots of one
moment, a smaller copy, a lightly edited one. It starts when you open the tab. SFE compares the
photos' thumbnails, made by the sandboxed decoder or taken from the thumbnail cache, never the
originals in its own process, so a folder seen before is quick. Plain pictures, such as an empty
page, are left out, because they all look alike.

These photos are not identical. Nothing is ticked for you, and you can tick every photo of a group.
A photo that changed since the search is left alone. One search covers 20,000 photos and shows 500
groups. `strata_fs::services::similar_photos` holds the search.

## Tests

The scanner is `strata_fs::services::duplicates`; its tests and
`src/ui/browser/duplicates/view/tests.rs` cover grouping, cancelling and the safety checks.
