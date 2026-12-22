# Locked folders and projects

Status: approved in conversation on 2026-12-19; this document records it for planning.

## Why

The owner shares a computer, sometimes on one shared Linux account. Private
folders and private project details must be unreadable to the other person,
whether they sit at the same login or have their own account. On one account
Linux permissions give no protection, so the protection is encryption, plus
locking again quickly and automatically.

## Goals

- Lock any folder with its own password: an existing folder, or a new empty one.
- Lock a project's own details (notes, checklist, snippets, links, apps,
  actions, rules, saved tabs); optionally its folders too.
- Recovery like BitLocker: a recovery key is mandatory, shown once.
- Lock again by itself: screen lock or sleep, SFE quitting, logout, and 15
  minutes unused (adjustable).
- Leave nothing readable behind: no thumbnails, index entries, history or
  recent-file entries for anything inside a locked folder.
- Every action has a keyboard shortcut, shown in F1 and editable in Settings → Keyboard.
- Professional finish: Lucide icons tinted by the theme, all 13 languages, and
  no emoji anywhere.

## Non-goals

- Hiding a folder's existence or its size. An observer can see that a locked
  folder exists and roughly how big it is.
- Protecting against malware running as the owner while a folder is unlocked.
  Any program on the account can read an unlocked folder; auto-lock limits the
  window.
- Network shares and folders inside other locked folders (no nesting).
- Secure erasure of originals on SSDs (see "Locking an existing folder").
- Syncing, sharing or exporting locked folders as single files.

## Anti-goals (failure even if it works)

- Home-made cryptography, or any custom file format for secrets.
- A password or recovery key written anywhere: disk, keyring, logs, crash
  reports, Settings, preferences or command lines (`ps` shows arguments).
- Locking silently failing, or a folder that looks locked but isn't.
- Losing files: during conversion, a crash, or an auto-lock while a file is open.
- Emoji in any part of the interface.

## Constraints

- AGENTS.md: GTK-free logic in `crates/` (here `strata-fs`), presentation in
  the root package; i18n in 13 languages; key input through `ui::keys`; Lucide
  icons via `assets::primary_icon`; `@strata_*` colours; tooltips only on
  icon-only buttons; tests in adjacent `tests.rs`; files under ~1,500 lines.
- Licences must pass `deny.toml` (MIT/Apache/BSD/ISC).
- Packaging: `.deb` and `.rpm` declare `gocryptfs` (and `fuse3`) as
  Recommends, which apt and dnf install by default. SFE still offers an
  Install button (the LocalSend pattern, `missing_tools`) when it is absent.

## Approaches

| Approach | Pros | Cons | Verdict |
|---|---|---|---|
| **gocryptfs** (FUSE, per-file AES-256-GCM, scrypt) | Audited (2017), used by KDE Plasma Vaults, in Debian and Fedora, works on any local filesystem, per-folder password, master key = recovery key, password change without re-encrypting | Leaks file count, sizes and folder structure; needs FUSE | **Chosen** |
| CryFS | Hides sizes and structure | Slower; more fragile on crash; master-key recovery is awkward | Rejected |
| fscrypt (kernel) | No FUSE, fast | Needs root to enable per filesystem; ext4/f2fs only; unlocks per login session, not per folder in practice | Rejected |
| Own Rust encryption (e.g. `age` archives) | No external tool | Files usable only inside SFE, or plaintext extracted to disk; home-made design | Rejected (anti-goal) |

## What a locked folder is

- The folder at its usual path, such as `~/Taxes`, becomes a gocryptfs cipher
  directory: scrambled names and contents, plus `gocryptfs.conf` and a small
  non-secret marker `.sfe-lock` (format version, id, created date). SFE
  recognises a locked folder by the marker together with `gocryptfs.conf`.
- Unlocking mounts it at `$XDG_RUNTIME_DIR/sfe/unlocked/<id>` (directory mode
  0700, tmpfs, gone at reboot). SFE shows the contents at the folder's own
  path: the location bar, tabs and breadcrumbs say `~/Taxes`, never the mount.
  Other apps reach it through that mount, and through **Open in other app**,
  which passes mount paths.
- Secrets go to gocryptfs on stdin or through `-extpass` pointing at a tiny
  SFE helper that reads from an inherited pipe fd, never as an argument or in
  the environment. The master key uses `-masterkey=stdin`. Two secrets at once
  (old and new password, or recovery key and new password) use the helper.
  SFE's own copies are zeroized (`zeroize` crate) right after the call, and
  the GTK entry is cleared; the toolkit's internal buffer is the accepted
  residual copy.
- Locking means a clean `fusermount3 -u`. A failed unmount (file in use) keeps
  it open; see Auto-lock.
- After an SFE crash the gocryptfs process survives, so at start SFE
  re-adopts any live mount under `$XDG_RUNTIME_DIR/sfe/unlocked/` (found in
  `/proc/self/mountinfo`) and applies the normal auto-lock rules to it. It
  never force-unmounts at start. Dead mount points are removed.

## Flows

### New locked folder

Dialog: name, password twice with a strength meter (`zxcvbn`; at least 8
characters; weak passwords warn with the reason but are allowed). SFE then
creates the folder (gocryptfs generates the master key during `-init`), shows
the recovery key page, and unlocks only after the key is confirmed. Cancelling
the key page deletes the new, still empty folder.

### Locking an existing folder

1. Checks: the folder is local, not already locked, not inside a locked folder,
   and contains no locked folder; enough free space for a second copy.
2. Same password and recovery pages as above. The dialog states once that on
   SSDs the old unencrypted copies may remain recoverable, and that new
   private work belongs in a locked folder from the start.
3. Refuse folders holding sockets, FIFOs or device files, and folders that
   another app has open (same lookup as Auto-lock). SFE's own tabs,
   bookmarks and projects pointing at it are kept; they reach the locked
   folder afterwards. Then create the cipher directory as a hidden sibling (`.Taxes.sfe-locking`),
   mount it, and copy everything in with the existing copy engine and
   **verify copies** forced on, as a normal progress card.
4. Compare the tree (names, sizes, types, symlinks, permissions, modification
   times and extended attributes, which carry file tags; gocryptfs keeps
   xattrs unless `-noxattr` is given) after the verify pass read each copy
   back. ACLs are not kept and the dialog says so if any exist. Any mismatch aborts: the originals stay, the partial
   locked copy is removed, and the error is shown.
5. Unmount, remove the originals permanently (never to the Trash, where
   plaintext would remain), and rename the cipher directory to the original
   name. A small journal in `$XDG_STATE_HOME/sfe/locking/` lets a crash at any
   step resume or roll back at the next start, without losing either copy.

### Recovery key

The gocryptfs master key (64 hex digits), shown once in 8 groups of 8, in a
monospace font. Actions: **Save to file…** (the chooser warns if it points
into the folder or its drive) and **Copy**. To continue, the user types back
two groups chosen at random. SFE keeps no copy.

### Unlock

Opening a locked folder (double-click, Enter, a path, a bookmark, a tab
restore) shows an inline unlock panel in place of the listing: password field,
**Unlock**, and **Use recovery key…**. Wrong password: the field shakes, a
message appears and stays visible, and after 5 failures a growing wait
starts (30 s, 1 min, 5 min, then 5 min each). This only slows guessing at
the keyboard; the dialog's help text says plainly that password strength is
the real protection, since a copy of the folder can be attacked elsewhere. The counter is kept per folder
in `$XDG_STATE_HOME/sfe/lock-attempts.json` (no secrets), so restarting SFE
does not reset it.

### Folder menu (right-click, and the panel's menu)

On a plain folder: **Lock with password…**. On a locked folder:
**Unlock…** or **Lock now**, **Change password…**, **Unlock with recovery
key…** (which also sets a new password), and **Remove lock…** (password
required, copies back out with verify, then deletes the locked copy).
Sidebar: a **Locked folders** group under Places lists each known locked
folder with a lock or open-lock icon, plus **Lock all**.

### Auto-lock

Triggers: screen lock (org.freedesktop.login1 Session `Lock` and the
`org.freedesktop.ScreenSaver`/`org.gnome.ScreenSaver` `ActiveChanged`),
sleep (login1 `PrepareForSleep`), SFE quitting (last window closed or the
application exiting), logout (session end), and idle. Idle is measured by gocryptfs itself with `-idle N`: no file
system activity from any app and no open files for N minutes, so editing in
another app keeps it open. N defaults to 15 and is set in Settings (Off, 5,
15, 30, 60), stored as `lock_idle_minutes`; a change applies at the next
unlock. SFE notices the unmount through mount monitoring and updates every
window.

If a file is in use, the folder stays open and a persistent notice names the
app and file when SFE can find them (`/proc/*/fd` of the user's processes):
"Can't lock Taxes: LibreOffice is using report.odt". SFE retries every 5
seconds and locks as soon as it can. **Lock now** forces it after a
confirmation warning that unsaved work in that app may be lost: a lazy
unmount, then ending the gocryptfs process so the key leaves memory and the
open app loses access. Quitting SFE while a folder is busy shows the same
choice (**Lock anyway** or **Don't quit**). At logout and sleep SFE forces
the lock, since no one can answer.

### Projects

- `projects.json` keeps only `id`, `name`, `color`, `icon` and `locked: true`
  for a locked project. Everything else moves into a project store:
  a gocryptfs directory at `$XDG_DATA_HOME/sfe/locked-projects/<id>/`
  holding `project.json`, with the same password, recovery key and auto-lock
  rules as a folder.
- A locked project shows its name with a lock icon in the sidebar, on the
  Overview and in Ctrl+K. Opening it shows the unlock panel. Unlocked, it
  behaves as today and saves into the store.
- Setting **Settings → Files → Locked projects lock their folders too**
  (`lock_project_folders`, off by default). Off: the lock dialog lists the
  project's unlocked folders and offers **Lock these folders too…**, one at a
  time, each with its own password. On: locking a project walks through its
  folders the same way without asking first.

### No leftovers

Anything under an unlocked mount, or a path that resolves to one, is excluded
from: thumbnail caches (SFE's own and `~/.cache/thumbnails`), the search and
OCR/meaning indexes, GtkRecentManager, zoxide and navigation history, the
saved tab session (a tab inside a locked folder is restored as the locked
folder's unlock panel), Ctrl+K, Recent files, the clipboard history if any,
and diagnostics and logs (paths inside appear as `<locked>`). SFE's own stores (colour tags list, bookmarks,
project items, sidebar places) may name a locked folder itself but never a
path inside it. When a folder locks, SFE also removes the entries other apps
left for files inside it from `~/.cache/thumbnails` (by the URI's MD5) and
from `recently-used.xbel`; what other apps keep elsewhere is out of scope and
the docs say so. Copy path, drag and drop, Open in other app and Open
terminal here use the mount path, the one other apps can use. Deleting inside
an unlocked folder uses a trash inside the locked folder; if that is not
possible, SFE asks to delete permanently instead.

## Keyboard shortcuts

All in the `ui::keys::bindings` catalog, shown in F1, editable in Settings →
Keyboard, and checked by the catalog's conflict tests. Proposed (the builder
must confirm no conflicts):

| Action | Shortcut |
|---|---|
| Lock with password… / Unlock… / Lock now (selection or current locked folder) | Ctrl+Shift+L |
| New locked folder… | Ctrl+Alt+Shift+N |
| Lock all | Ctrl+Alt+Shift+L |
| Change password… | none by default; reachable from the menu key / Shift+F10 |

Ctrl+Alt+L is avoided because many desktops use it to lock the screen (which
locks all folders anyway).

## Icons

Lucide `lock`, `lock-open`, `key-round`, `shield-check` and `folder-lock`,
copied under `data/icons/scalable/actions/` as `strata-*`, tinted via
`assets::primary_icon`; licence entry in `THIRD_PARTY_LICENSES.md`. A locked
folder in the listing gets a lock badge drawn by the existing folder-art
badge path. No emoji.

## Testing

- `strata-fs` service with a fake gocryptfs binary for unit tests (password
  on stdin, never in argv; journal resume and rollback; leftover exclusion;
  attempt counter), plus an integration test against real gocryptfs, run in
  the pinned container and CI (add `gocryptfs` and `fuse3` to the image; FUSE
  needs `/dev/fuse` in the container).
- GTK tests for the unlock panel, menus, shortcuts routing, Settings rows and
  live preferences across two windows, per `docs/preferences.md`.
- A QA scenario: lock a folder, see scrambled contents from outside, unlock,
  auto-lock on idle.
- i18n catalog and interpolation tests for every new string.

## Test environment

Adding `gocryptfs` and `fuse3` to the pinned test image changes environment
inputs: per AGENTS.md this needs one `image_base.py build` and the owner's
yes before it runs, and the container needs `/dev/fuse`
(`--device /dev/fuse`). Until the published base has them, the real-gocryptfs
tests skip with a visible notice in CI and run in the local container.

## Left to the builder

- Exact module layout, D-Bus wiring, and how the mount path is translated in
  the browser model.
- The journal format, the retry timing details and the in-use process lookup.
- Wording of messages (plain, short, consistent with the rest of SFE).
- FAT/exFAT details: names are limited to 255 bytes and the drive ignores
  letter case, which also affects the hidden sibling's name.
