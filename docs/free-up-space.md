# Free up space

Free up space finds things in your home folder that you can safely move to the Trash. It is off
by default.

## Turning it on

Open **Settings → Files → Clean up** and turn on **Free up space**. Then right-click **Trash** in
the sidebar and choose **Free up space…**.

## What it finds

| Group | What it is | Where |
|---|---|---|
| Thumbnails | Small previews of pictures and videos, made again when needed | `~/.cache/thumbnails` |
| App caches | Files apps keep to start faster, 1 MB or larger | each folder in `~/.cache` |
| Old downloads | Files and folders not changed in 90 days | `~/Downloads` |
| Trash | What the Trash already holds, with an **Empty Trash…** button | `~/.local/share/Trash` |

An app cache changed in the last hour, or one too big to check fully, is marked **in use**: close
that app before moving it. A folder in Downloads counts as old only if nothing inside it changed
in 90 days, and one that could not be read to the end is not offered. Hidden items
and unfinished downloads (`.part`, `.crdownload`) are never listed.

## How it keeps your files safe

- **Nothing is chosen for you.** Every item starts unticked, and **Move to Trash** stays off until
  you tick something.
- **Moving is not deleting.** Chosen items go to the Trash, where you can restore them or use
  Undo. The space is freed only when you empty the Trash, which asks first.
- **Home folder only.** Each place it looks must be a real folder inside your home folder that
  you own. A place that is a link, or that points outside the home folder, is skipped and the
  dialog says so.
- **No links, no other drives.** Links are never followed. An item that holds another drive is
  not offered, so moving it can never carry that drive's files into the Trash.
- **Checked again before moving.** An item that was replaced, moved or deleted since the search
  is left alone.
- **SFE's own files stay.** `~/.cache/sfe` (fonts and search indexes) is never offered, and the
  downloaded text and meaning models live elsewhere.
- **Bounded.** The search stops after 20 seconds or 2 million entries; sizes it could not finish
  show as "at least". Each group lists at most 300 items, largest first.

Not included: `/tmp` and the system's package cache. They sit outside the home folder and can't
go to your Trash, so moving them could not be undone.

The scan is `strata_fs::services::cleanup`; its tests and those in
`src/ui/browser/free_up_space/view/tests.rs` cover the rules above.
