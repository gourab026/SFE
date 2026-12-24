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
| Project folders | Folders an install or a build makes again, 1 MB or larger, with their project and last change | anywhere in the home folder; see below |
| Trash | What the Trash already holds, with an **Empty Trash…** button | `~/.local/share/Trash` |

An app cache or project folder changed in the last hour, or a cache too big to check fully, is
marked **in use**: close that app before moving it. A folder in Downloads counts as old only if nothing inside it changed
in 90 days, and one that could not be read to the end is not offered. Hidden items
and unfinished downloads (`.part`, `.crdownload`) are never listed.

### Project folders

A folder's name is not enough: something beside it, and for most also something inside it, must
show which tool made it.

| Folder | Beside it | Also needed |
|---|---|---|
| `node_modules` | a lock file such as `package-lock.json`, or `package.json` | with `package.json` alone, the package manager's own record inside |
| `target` | `Cargo.toml` or `pom.xml` | Cargo's or Maven's own files inside |
| `.venv`, `venv` | `pyproject.toml`, `requirements.txt`, `setup.py`, `setup.cfg`, `Pipfile` or `uv.lock` | `pyvenv.cfg` inside |
| `__pycache__` | a `.py` file | |
| `.gradle` | `build.gradle` or `settings.gradle` (also `.kts`) | |
| `.next` | `package.json` | Next.js output inside |
| `build` | `build.gradle` or `CMakeLists.txt` | Gradle's or CMake's own files inside |
| `build`, `dist` | `package.json`, `pyproject.toml` or `setup.py` | Git ignores the folder |

A folder is left out when Git tracks any file in it, when Git can't say, when it holds a
repository of its own, or when it could not be read to the end. Hidden folders such as `~/.nvm`
and `~/snap` are not searched, because installed software looks like a project there. The search
goes ten folders deep. The same checks run again just before moving.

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
- **Bounded.** The search stops after 20 seconds or 2 million entries, and the search for project
  folders after as much again; sizes it could not finish show as "at least". Each group lists at most 300 items, largest first.

Not included: `/tmp` and the system's package cache. They sit outside the home folder and can't
go to your Trash, so moving them could not be undone.

The scan is `strata_fs::services::cleanup`; its tests and those in
`src/ui/browser/free_up_space/view/tests.rs` cover the rules above.
