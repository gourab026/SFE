# Locked Folders and Projects Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users lock any folder, and a project's details, with a password and a mandatory recovery key, using gocryptfs, so another person at the same computer cannot read them.

**Architecture:** A GTK-free `locked` service in `strata-fs` drives gocryptfs (init, mount, unmount, password change, recovery), keeps the per-folder marker, attempt counter, conversion journal and leftover purge, and publishes the set of unlocked folders to `strata-core`. The browser navigates to the **real mount path** of an unlocked folder, so every file operation, drag, "Open with" and terminal uses a path other apps can read. `Location` shows it under the folder's own path through an alias table, the same way project names are already published (`model::set_project_names`). A locked folder that is not unlocked is shown as an SFE page (`locked:///<id>`), like the Overview and project pages.

**Tech Stack:** Rust 1.99.1, GTK 4 (gtk-rs 0.11), gocryptfs 2.x via `std::process::Command`, `zbus` 5 (already a dependency) for login1 and ScreenSaver signals, `zeroize` and `zxcvbn` (new, MIT/Apache).

**Spec:** `docs/superpowers/specs/2026-12-19-locked-folders-design.md`

## Global Constraints

- Owner rules override the TDD rhythm below: **do not compile or run tests per task.** Write each task's tests and code, then compile and test in batches. Ask the owner before **every** build or test run, use `-j 1`, and check `free -h` first (stop if under about 5 GB available).
- Build with Rust 1.99.1 first on `PATH`: `PATH="$HOME/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin:$PATH" nice -n 10 ./scripts/test-headless.py -j 1 -- <filters>`.
- GTK-free logic goes in `crates/strata-fs` (lock service) and `crates/strata-core` (Location alias); never add `gtk4`, `gdk4`, `sourceview5` or `gstreamer` to a crate.
- Tests live in adjacent `tests.rs` modules declared with `#[cfg(test)] mod tests;`. No layout tests.
- Every new user-facing string goes into all 13 locale catalogs in the same change (`data/locales/<lang>.json`, or `data/locales/messages/<lang>.json` for formatted messages and shortcut descriptions).
- Keys only through `ui::keys`; shortcuts are catalog constants; labels come from `keys::label`.
- Icons: Lucide only, `strata-` prefix, tinted with `assets::primary_icon`/`set_primary_icon`; **no emoji anywhere**.
- Colours: `@strata_*` only. Tooltips only on icon-only buttons.
- Secrets never in argv, the environment, logs, files, preferences or the keyring. Hold them in `Secret` (zeroized on drop). Clear GTK entries after reading them.
- No home-made crypto and no custom secret format; gocryptfs does all encryption.
- Files under about 1,500 lines; functions under about 70 lines; more than four parameters go in a struct.
- Commits: Conventional Commits, **no Claude attribution** (no Co-Authored-By, no Generated-with). Push only `main`, and only when the owner says so.
- Licences must pass `deny.toml`.
- Mount root: `$XDG_RUNTIME_DIR/sfe/unlocked/<id>`, mode 0700. Marker file: `.sfe-lock`. Attempts: `$XDG_STATE_HOME/sfe/lock-attempts.json`. Journal: `$XDG_STATE_HOME/sfe/locking/<id>.json`. Locked project store: `$XDG_DATA_HOME/sfe/locked-projects/<id>/`.
- Preferences: `lock_idle_minutes` (Off=0, 5, 15, 30, 60; default 15) and `lock_project_folders` (default false).
- Password: at least 8 characters, typed twice; zxcvbn score below 3 warns with its reason but is allowed.
- Wrong-password waits: after 5 failures, wait 30 s, then 1 min, then 5 min, then 5 min each further failure.
- Recovery key: the 64-hex-digit gocryptfs master key, shown as 8 groups of 8; the user types back 2 groups chosen at random.
- Busy retry: every 5 seconds.

## Review Focus

1. **A locked folder renamed or moved by another app while SFE runs.** Expect SFE to find it again by its marker id on the next navigation, not to show a stale "unlocked" alias. Test added in Task 3.
2. **The mount disappears behind SFE's back** (gocryptfs idle timeout, `fusermount -u` from a terminal, gocryptfs killed). Expect every window to switch to the unlock page, with no listing error. Test added in Task 8.
3. **Two SFE windows showing the same folder when it locks.** Both must leave the folder; neither may keep a listing of the mount. Test added in Task 8.
4. **A folder name that cannot take the hidden-sibling suffix** (255-byte names; FAT/exFAT case-folding; a leftover `.<name>.sfe-locking` from an old crash). Expect a clear refusal or journal resume, never a clash with user data. Test added in Task 6.
5. **Paths that reach the mount without going through SFE's alias** (a symlink into the mount, a bookmark saved by another app, a tab restored from an old session). Expect the leftover filters to treat them as inside the locked folder. Test added in Task 9.

---

### Task 1: Location aliases and the locked page in `strata-core`

**Files:**
- Modify: `crates/strata-core/src/model/mod.rs` (next to `PROJECT_NAMES` at line ~213 and `PROJECT_PREFIX` at ~209)
- Test: `crates/strata-core/src/model/tests.rs`

**Interfaces:**
- Produces:
  - `pub struct UnlockedFolder { pub id: String, pub folder: PathBuf, pub mount: PathBuf }`
  - `pub fn set_unlocked_folders(folders: Vec<UnlockedFolder>)`
  - `pub fn unlocked_folder_of(path: &Path) -> Option<UnlockedFolder>` (the folder whose `mount` is `path` or an ancestor of it, after resolving `..`; never follows symlinks itself)
  - `pub const LOCKED_PREFIX: &str = "locked:///"`; `Location::locked(id: &str) -> Option<Location>`; `Location::locked_id(&self) -> Option<&str>` (ids are 32 lowercase hex characters)
  - `Location::is_page()` also true for a locked page.
  - `Location::shown_path(&self) -> Option<PathBuf>`: for a native path inside a mount, the same relative path under `folder`; else `native_path()`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_path_inside_an_unlocked_mount_shows_under_its_folder() {
    set_unlocked_folders(vec![UnlockedFolder {
        id: "0123456789abcdef0123456789abcdef".into(),
        folder: "/home/u/Taxes".into(),
        mount: "/run/user/1000/sfe/unlocked/0123456789abcdef0123456789abcdef".into(),
    }]);
    let inside = Location::local("/run/user/1000/sfe/unlocked/0123456789abcdef0123456789abcdef/2026/a.pdf");
    assert_eq!(inside.shown_path().unwrap(), Path::new("/home/u/Taxes/2026/a.pdf"));
    assert_eq!(inside.display_path(), "/home/u/Taxes/2026/a.pdf");
    let root = Location::local("/run/user/1000/sfe/unlocked/0123456789abcdef0123456789abcdef");
    assert_eq!(root.display_name(), "Taxes");
    assert_eq!(root.parent(), Some(Location::local("/home/u")));
    let crumbs: Vec<_> = inside.breadcrumbs().iter().map(Location::display_path).collect();
    assert_eq!(crumbs, ["/", "/home", "/home/u", "/home/u/Taxes", "/home/u/Taxes/2026", "/home/u/Taxes/2026/a.pdf"]);
    set_unlocked_folders(Vec::new());
}

#[test]
fn a_locked_page_is_an_sfe_page_with_no_parent() {
    let page = Location::locked("0123456789abcdef0123456789abcdef").unwrap();
    assert!(page.is_page());
    assert_eq!(page.locked_id(), Some("0123456789abcdef0123456789abcdef"));
    assert_eq!(page.parent(), None);
    assert!(Location::locked("../etc").is_none());
}
```

Breadcrumb locations under the alias must be the **mount** locations (navigable), with the alias only in their display; assert `crumbs` via `display_path` as above.

- [ ] **Step 2: Implement** the statics with `RwLock<Vec<UnlockedFolder>>` as `PROJECT_NAMES` does; route `display_path`, `display_name`, `parent` and `breadcrumbs` through `shown_path` for native locations; `display_name` of a locked page returns the folder's file name, looked up in a second table `set_locked_names(BTreeMap<String, String>)`.

- [ ] **Step 3: Commit** `feat(core): show unlocked folders under their own path`

### Task 2: Secrets, strength and the gocryptfs driver

**Files:**
- Modify: `crates/strata-fs/Cargo.toml` (add `zeroize = "1"` with `zeroize_derive` off, `zxcvbn = "3"`), `Cargo.lock`, `crates/strata-fs/src/services/mod.rs` (`pub mod locked;`)
- Create: `crates/strata-fs/src/services/locked.rs` (module root, re-exports), `locked/secret.rs`, `locked/strength.rs`, `locked/gocryptfs.rs`
- Test: `crates/strata-fs/src/services/locked/tests.rs`, plus `locked/fake_gocryptfs.sh` (test fixture, `#[cfg(test)]` path)

**Interfaces:**
- Produces:
  - `pub struct Secret(Zeroizing<String>)` with `Secret::new(String)`, `fn expose(&self) -> &str`; no `Debug`/`Display` that prints it (Debug prints `Secret(..)`).
  - `pub struct Strength { pub acceptable: bool, pub weak: bool, pub reason: Option<String> }`; `pub fn strength(password: &str, context: &[&str]) -> Strength` (`acceptable` = 8+ chars; `weak` = zxcvbn score < 3; `reason` = zxcvbn warning, English, translated at the UI).
  - `pub struct RecoveryKey(Secret)` with `fn groups(&self) -> [&str; 8]` and `fn parse(text: &str) -> Option<RecoveryKey>` (accepts groups with spaces or dashes, any case; 64 hex digits).
  - `pub struct Gocryptfs { program: PathBuf }`; `Gocryptfs::find() -> Option<Self>` (searches `PATH` for `gocryptfs`); `Gocryptfs::with_program(PathBuf)` for tests.
  - `fn init(&self, cipher: &Path, password: &Secret) -> Result<RecoveryKey, LockError>` (`-init -q --`, password on stdin, master key parsed from stdout)
  - `fn mount(&self, cipher: &Path, mount: &Path, unlock: &Unlock, idle_minutes: u32) -> Result<(), LockError>` where `pub enum Unlock { Password(Secret), RecoveryKey(RecoveryKey) }` (`-masterkey=stdin` for the key; `-idle Nm` when N > 0)
  - `fn change_password(&self, cipher: &Path, current: &Unlock, new: &Secret) -> Result<(), LockError>` (`-passwd`; both secrets through the extpass helper, see Step 4)
  - `pub fn unmount(mount: &Path, force: bool) -> Result<(), LockError>` (`fusermount3 -u`, `-uz` when forced)
  - `pub enum LockError { Missing, WrongPassword, Busy(Vec<Holder>), NotLocal, Nested, SpecialFiles(Vec<PathBuf>), NoSpace { needed: u64, free: u64 }, Interrupted, Tool(String) }` with `Holder { pub app: String, pub file: PathBuf }`.

- [ ] **Step 1: Write the failing tests.** The fake `gocryptfs` script appends its argv to `$FAKE_LOG` one per line and copies stdin to `$FAKE_STDIN`; on `-init` it prints the real tool's output shape (`Your master key is:` then 8 dash-joined groups); on mount with the wrong password it exits 12 (gocryptfs's wrong-password status).

```rust
#[test] fn init_passes_the_password_on_stdin_and_never_in_arguments()
// asserts: FAKE_LOG has no line equal to the password; FAKE_STDIN == "hunter22-correct\n"; returned key groups match the fake's.
#[test] fn a_wrong_password_is_reported_as_such()            // exit 12 -> LockError::WrongPassword
#[test] fn a_recovery_key_unlocks_through_masterkey_stdin()   // argv contains "-masterkey=stdin"; key on stdin, no dashes
#[test] fn idle_minutes_zero_adds_no_idle_flag()              // table: 0 -> no "-idle"; 15 -> "-idle" "15m"
#[test] fn recovery_keys_parse_with_spaces_dashes_and_case()  // ok and Err cases, 63 and 65 digits refused
#[test] fn strength_refuses_seven_characters_and_warns_on_common_words()
#[test] fn a_secret_never_prints_in_debug()                   // format!("{:?}", secret) == "Secret(..)"
```

- [ ] **Step 2: Implement `secret.rs` and `strength.rs`.**
- [ ] **Step 3: Implement `gocryptfs.rs`** on `std::process::Command` with `Stdio::piped()` stdin, stdout and stderr captured, `LC_ALL=C`; write secrets then drop the pipe; map exit status 12 to `WrongPassword`. Never log argv with secrets (there are none) and never log stdin.
- [ ] **Step 4: Two secrets (`change_password`).** Add a hidden CLI mode in `src/main.rs`, `sfe --lock-secret-fd <n>`, that reads one NUL-terminated secret from fd `n`, writes it to stdout and exits; pass `-extpass "<current exe> --lock-secret-fd <n>"` with an inherited, non-CLOEXEC pipe holding `current\0new\0`. **Verify against real gocryptfs before relying on it** (Task 12 integration test). If gocryptfs does not hand the fd to its extpass child, fall back to two sequential calls: mount check with `current`, then `-passwd -masterkey=stdin` writing the master key and the new password on stdin, and record which one was used in the module docs.
- [ ] **Step 5: Commit** `feat(fs): drive gocryptfs with secrets kept off the command line`

### Task 3: Markers, the folder registry and mounts

**Files:**
- Create: `crates/strata-fs/src/services/locked/marker.rs`, `locked/registry.rs`, `locked/mounts.rs`
- Test: `crates/strata-fs/src/services/locked/tests.rs` (extend)

**Interfaces:**
- Consumes: `model::{UnlockedFolder, set_unlocked_folders, set_locked_names}` (Task 1), `Gocryptfs`, `Unlock`, `LockError` (Task 2).
- Produces:
  - `pub struct Marker { pub version: u32, pub id: String, pub created: u64 }`; `.sfe-lock` is JSON `{"version":1,"id":"…","created":…}`.
  - `pub fn is_locked_folder(path: &Path) -> Option<Marker>` (marker **and** `gocryptfs.conf` present).
  - `pub fn mount_root() -> PathBuf` (`$XDG_RUNTIME_DIR/sfe/unlocked`, created 0700).
  - `pub struct Registry` (one per process, `Registry::shared()`), holding known locked folders `{ id, folder, name }` in `$XDG_STATE_HOME/sfe/locked-folders.json` (paths only, no secrets) and the live mounts.
  - `fn unlock(&self, folder: &Path, unlock: Unlock, idle_minutes: u32) -> Result<PathBuf, LockError>` returns the mount path, publishes aliases, and reports attempts (Task 4).
  - `fn lock(&self, id: &str, force: bool) -> Result<(), LockError>`; `fn lock_all(&self, force: bool) -> Vec<(String, LockError)>`.
  - `fn adopt_live_mounts(&self)` reads `/proc/self/mountinfo` (use the existing `adapters::MountTable` parser) for `fuse.gocryptfs` under `mount_root()`, re-adopts them and removes empty dead mount points; never unmounts.
  - `fn refresh(&self) -> bool`: re-reads mountinfo, drops vanished mounts, republishes aliases, returns whether anything changed (callers then update windows).
  - `fn find(&self, id: &str) -> Option<KnownFolder>`: if the recorded path no longer has the marker, look for the id among the parent's siblings and update the record (Review Focus 1).

- [ ] **Step 1: Write the failing tests:**
  - `a_folder_counts_as_locked_only_with_both_marker_and_config`
  - `unlock_publishes_the_alias_and_lock_withdraws_it` (fake gocryptfs: mount = create dir; unmount via fake `fusermount3` on `PATH`)
  - `live_mounts_are_adopted_and_dead_mount_points_removed` (fake mountinfo via `set_mountinfo_for_isolated_test`)
  - `a_moved_locked_folder_is_found_again_by_its_id` (Review Focus 1)
  - `the_mount_root_is_private_to_the_user` (mode 0700)
- [ ] **Step 2: Implement** the three files.
- [ ] **Step 3: Commit** `feat(fs): find, unlock and lock gocryptfs folders`

### Task 4: Wrong-password waits

**Files:**
- Create: `crates/strata-fs/src/services/locked/attempts.rs`
- Test: `locked/tests.rs`

**Interfaces:**
- Produces: `pub struct Attempts` over `lock-attempts.json` (`{"<id>": {"failures": n, "last": unix_secs}}`); `fn wait_left(&self, id: &str, now: u64) -> Option<Duration>`; `fn failed(&self, id: &str, now: u64)`; `fn succeeded(&self, id: &str)`. Registry `unlock` refuses with `LockError::Wait(Duration)` (add the variant) while a wait is running and records the result.

- [ ] **Step 1: Write the failing test** `waits_grow_after_five_failures_and_survive_a_restart`, table-driven: failures 1–4 → no wait; 5 → 30 s; 6 → 60 s; 7 → 300 s; 8 → 300 s; a new `Attempts` on the same file sees the same wait; success clears it.
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Commit** `feat(fs): slow down repeated wrong passwords per folder`

### Task 5: New locked folder

**Files:**
- Create: `crates/strata-fs/src/services/locked/create.rs`
- Test: `locked/tests.rs`

**Interfaces:**
- Produces: `pub fn create(parent: &Path, name: &str, password: &Secret, tool: &Gocryptfs) -> Result<Created, LockError>`; `pub struct Created { pub folder: PathBuf, pub id: String, pub key: RecoveryKey }`; `pub fn discard(created: Created) -> io::Result<()>` (removes the still-empty new folder after a cancelled key page; refuses if anything but `gocryptfs.conf`, `gocryptfs.diriv` and `.sfe-lock` is inside).

- [ ] **Step 1: Write the failing tests** `a_new_locked_folder_has_marker_config_and_a_recovery_key`, `discarding_refuses_a_folder_that_gained_files`, `a_name_that_exists_already_is_refused`.
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Commit** `feat(fs): create new locked folders`

### Task 6: Locking an existing folder, and removing a lock

**Files:**
- Create: `crates/strata-fs/src/services/locked/convert.rs`, `locked/journal.rs`, `locked/busy.rs`
- Test: `locked/tests.rs` (consider `locked/convert/tests.rs` if the file grows)

**Interfaces:**
- Consumes: the existing copy engine through `services::operations` `PasteRequest { verify: true, .. }` (the UI runs it as a normal progress card); `Registry`, `create`-style init.
- Produces:
  - `pub fn check_lockable(folder: &Path) -> Result<Preflight, LockError>` → `Preflight { bytes: u64, free: u64, has_acls: bool }`; refuses non-local, already locked, inside or containing a locked folder, sockets/FIFOs/devices (`SpecialFiles`), busy (`Busy`), and too little space (`NoSpace`).
  - `pub fn busy_holders(root: &Path) -> Vec<Holder>`: scans `/proc/<pid>/fd` of the user's processes, `app` from `/proc/<pid>/comm`.
  - `pub enum Step { Prepared, Copied, Verified, OriginalsRemoved, Renamed }` and `pub struct Journal { id, folder, sibling, step }` saved after each step.
  - `pub fn begin(folder: &Path, password: &Secret, tool: &Gocryptfs) -> Result<Conversion, LockError>` creates `.<name>.sfe-locking` (sibling name capped to 255 bytes; refuse if the sibling exists and no journal claims it), inits, mounts it, writes the journal; `Conversion { pub key: RecoveryKey, pub copy_into: PathBuf, .. }`.
  - `fn compare_trees(original: &Path, copy: &Path) -> Result<(), Mismatch>` compares names, sizes, file types, symlink targets, permissions, mtimes and xattrs.
  - `pub fn finish(conversion: Conversion) -> Result<(), LockError>`: compare, unmount, remove originals permanently, rename sibling to the original name, delete the journal.
  - `pub fn abandon(conversion: Conversion)`: unmount and remove the sibling; originals untouched.
  - `pub fn resume_or_roll_back() -> Vec<(PathBuf, Outcome)>` at start: before `OriginalsRemoved` → roll back; from `OriginalsRemoved` on → finish the rename.
  - `pub fn remove_lock(folder: &Path, unlock: Unlock, tool) -> Result<RemoveLock, LockError>`, the same steps in reverse (copy out with verify, then delete the cipher directory).

- [ ] **Step 1: Write the failing tests:**
  - `special_files_and_busy_folders_are_refused`
  - `a_mismatch_keeps_the_originals_and_removes_the_partial_copy`
  - `xattrs_permissions_and_mtimes_must_survive_the_copy` (table of each property changed in the copy → mismatch)
  - `a_crash_before_removing_originals_rolls_back` and `a_crash_after_removing_originals_finishes` (journal at each `Step`)
  - `a_255_byte_name_or_an_unclaimed_sibling_is_refused_cleanly` (Review Focus 4)
  - `an_acl_is_reported_by_the_preflight`
- [ ] **Step 2: Implement** `busy.rs`, `journal.rs`, `convert.rs`.
- [ ] **Step 3: Commit** `feat(fs): lock an existing folder safely, and remove a lock`

### Task 7: No leftovers

**Files:**
- Create: `crates/strata-fs/src/services/locked/leftovers.rs`
- Modify: `crates/strata-fs/src/adapters/thumbnail_cache.rs` (`store` at line 62), `crates/strata-fs/src/services/navigation_history.rs` (`record_at` at line 126), `crates/strata-fs/src/services/search.rs` and `background_index.rs` (`find_files`, line 142), `crates/strata-fs/src/services/zoxide.rs` (`folders`), `src/ui/open_with/launch.rs` (RecentManager add at line 285), `src/ui/tabs_session.rs` (save), the Recent files and Ctrl+K sources, and the diagnostics/log path formatter.
- Test: `locked/tests.rs`, plus each touched module's existing `tests.rs`

**Interfaces:**
- Produces:
  - `pub fn is_private(path: &Path) -> bool`: true for anything under `mount_root()`, for a registered locked folder or inside it, and for a path that **canonicalizes** to one of those (Review Focus 5).
  - `pub fn purge_other_apps_traces(folder_mount: &Path, folder: &Path)`: removes `~/.cache/thumbnails/{normal,large,x-large,xx-large,fail/*}/<md5(uri)>.png` for every file URI under both paths, and the matching `<bookmark href=…>` entries from `$XDG_DATA_HOME/recently-used.xbel` (rewrite atomically with a temp file and rename).
  - `pub fn redact(text: &str) -> String`: replaces any mount-root path with `<locked>`.
- Every listed store calls `is_private` before writing and skips. The saved tab session stores `Location::locked(id)` for a tab inside a locked folder.

- [ ] **Step 1: Write the failing tests:**
  - `paths_inside_a_mount_or_a_locked_folder_are_private`
  - `a_symlink_into_a_mount_is_private` (Review Focus 5)
  - `purging_removes_only_the_thumbnails_and_recent_entries_inside`
  - in `navigation_history/tests.rs`: `a_private_folder_is_not_recorded`
  - in `tabs_session/tests.rs`: `a_tab_inside_a_locked_folder_is_saved_as_its_locked_page`
  - `deleting_inside_an_unlocked_folder_never_uses_the_home_trash` (the item goes to a trash inside the mount, or the existing trashless path asks to delete permanently)
- [ ] **Step 2: Implement** `leftovers.rs` and the guards in each store.
- [ ] **Step 3: Commit** `feat(fs): keep locked folders out of caches, history and indexes`

### Task 8: Auto-lock

**Files:**
- Create: `src/ui/locked/auto_lock.rs`
- Modify: `src/main.rs` (`connect_shutdown` at line 413: `lock_all(true)`), `src/ui/close_guard.rs` (a guard returning a `CloseBlocker` with **Lock anyway** / **Don't quit** when `lock_all(false)` reports `Busy`), `src/ui/window.rs` (the window's `mount_monitor`: call `Registry::refresh()` on change and, when it returns true, send every browser view showing a mount path that is gone to `Location::locked(id)`)
- Test: `src/ui/locked/tests.rs`

**Interfaces:**
- Consumes: `Registry::{lock_all, refresh}`, `busy_holders`.
- Produces: `pub(crate) fn start(app: &gtk::Application)` subscribing with `zbus` on a background thread to `org.freedesktop.login1.Manager.PrepareForSleep(true)`, `org.freedesktop.login1.Session.Lock` for `$XDG_SESSION_ID` (or `/org/freedesktop/login1/session/auto`), and `org.freedesktop.ScreenSaver`/`org.gnome.ScreenSaver` `ActiveChanged(true)`, forwarding to the main loop via `glib::MainContext::channel`. Sleep and logout force (`lock_all(true)`); screen lock tries (`false`) and, when busy, shows the persistent notice and retries every 5 s.
- Busy notice text: "Can't lock %{folder}: %{app} is using %{file}" with **Lock now**, which asks for confirmation ("Unsaved work in %{app} may be lost") and then forces.

- [ ] **Step 1: Write the failing tests:**
  - `a_vanished_mount_sends_every_window_to_the_unlock_page` (two windows, Review Focus 2 and 3)
  - `quitting_with_a_busy_folder_asks_and_dont_quit_keeps_it_open`
  - `a_busy_folder_is_retried_until_it_locks` (fake `fusermount3` fails twice, then succeeds; drive the 5 s timer with a test clock)
  - `the_sleep_signal_forces_the_lock` (feed the forwarded message directly; no system bus in tests)
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Commit** `feat(locked): lock again on sleep, screen lock, quit and idle`

### Task 9: The unlock page and the dialogs

**Files:**
- Create: `src/ui/locked.rs` (module root), `src/ui/locked/unlock_page.rs`, `locked/password_page.rs` (password twice + strength meter), `locked/recovery_page.rs` (key in 8 groups, **Save to file…**, **Copy**, type back 2 random groups), `locked/dialogs.rs` (New locked folder, Lock with password, Change password, Unlock with recovery key, Remove lock)
- Modify: `src/ui/window/overview_page.rs` (`install`, line ~40: build the unlock page when `location.locked_id()` is set), `src/ui/browser.rs` (`navigate_location`, line 389: a native location that `is_locked_folder` goes to its mount if unlocked, else to `Location::locked(id)`)
- Test: `src/ui/locked/tests.rs`

**Interfaces:**
- Consumes: Tasks 2–7.
- Produces:
  - `pub(crate) fn build_unlock_page(view: &BrowserView, id: &str) -> gtk::Widget`: password entry, **Unlock**, **Use recovery key…**; a wrong password shakes the field (CSS class `shake`, removed after the animation) and keeps the error visible; a running wait shows the time left and disables **Unlock**. Help text: "Waiting only slows guessing here. A strong password is what protects a copy of this folder."
  - `pub(crate) fn show_new_locked_folder(view: &BrowserView)`, `show_lock_folder(view, &Path)`, `show_change_password(view, id)`, `show_recovery_unlock(view, id)`, `show_remove_lock(view, id)`.
  - The recovery page's **Save to file…** warns when the chosen file is inside the folder or on its drive. Cancelling the key page of a new folder calls `discard`.
  - Entries are cleared (`set_text("")`) right after the `Secret` is built.

- [ ] **Step 1: Write the failing tests:**
  - `opening_a_locked_folder_shows_the_unlock_page_at_its_own_path`
  - `a_wrong_password_keeps_the_page_and_shows_the_error`
  - `the_key_page_needs_two_typed_groups_before_continuing`
  - `cancelling_the_key_page_removes_the_new_folder`
  - `password_entries_are_empty_after_unlocking`
  - `copy_path_and_open_terminal_use_the_mount_path` (they read `native_path()`, never `shown_path()`)
  - `a_tab_restored_inside_a_locked_folder_opens_its_unlock_page` (Review Focus 5)
- [ ] **Step 2: Implement.** Reuse `controls::modal_layout` and the dialog helpers in `src/ui/projects/dialogs.rs` (`present`, `labelled_entry`).
- [ ] **Step 3: Commit** `feat(locked): unlock page, new locked folder and password dialogs`

### Task 10: Menus, sidebar, shortcuts, Settings and the missing-tool button

**Files:**
- Create: `src/ui/browser/context_menu/actions/locked.rs`, `src/ui/window/sidebar_locked.rs` (modelled on `sidebar_projects.rs`)
- Modify: `src/ui/browser/context_menu/folder_menu.rs` and `item_menu.rs`; `src/ui/keys/bindings/window.rs` (listed block); `src/ui/window/keyboard.rs` (`WINDOW_ACTIONS`); `src/ui/keys/conflicts.rs` (imports, `TENXER_PASSES`, `IN_TEXT_FIELDS`); `src/ui/window/keyboard/preview.rs` (`passes_through_preview`); `src/ui/window/composition/tabs.rs` (the action-removal list near line 172); `src/ui/settings/keyboard.rs` (rows); `src/ui/shortcut_reference.rs` (a "Locked folders" section in the default and 10xer sections); `src/ui/preferences.rs`, `preferences/defaults.rs`, `fixtures.rs`, `file_settings.rs`; `src/ui/settings/general.rs` (Files page: **Lock after** dropdown Off/5/15/30/60 minutes; **Locked projects lock their folders too** switch); `src/ui/settings/search/targets.rs`; `src/ui/missing_tools.rs` (gocryptfs entry with an **Install** button, as for LocalSend)
- Test: `src/ui/window/tests/keyboard_policy.rs` (extend `WINDOW_SHORTCUTS`), `src/ui/preferences/tests/preferences/{setters,saved_fixture}.rs`, `src/ui/window/tests/sidebar.rs`

**Interfaces:**
- Produces catalog entries (listed block):
  - `LOCK_TOGGLE: Command "lock_toggle" = Binding::ctrl_shift(Key::l);` → window action `lock-toggle` (lock with password, unlock or lock now, for the selection or the folder shown)
  - `LOCK_NEW: Command "lock_new" = Binding::new(Key::n, CONTROL | ALT | SHIFT);` → `new-locked-folder` (use the catalog's existing three-modifier constructor, or add `Binding::ctrl_alt_shift`)
  - `LOCK_ALL: Command "lock_all" = Binding::new(Key::l, CONTROL | ALT | SHIFT);` → `lock-all`
  - `LOCK_CHANGE_PASSWORD: Command "lock_change_password"` in the **unlisted/unbound** block (menu only, rebindable).
- Sidebar group **Locked folders** under Places: one row per known folder with `strata-lock` or `strata-lock-open`, and a **Lock all** row; hidden when there are none.
- Folder listing: a locked folder shows the `strata-lock` badge through the existing decoration badge path (`src/ui/thumbnail/slot.rs:111`).

- [ ] **Step 1: Write the failing tests:**
  - extend `WINDOW_SHORTCUTS` with `(Key::L, CONTROL.union(SHIFT), "lock-toggle")`, `(Key::N, CONTROL | ALT | SHIFT, "new-locked-folder")`, `(Key::L, CONTROL | ALT | SHIFT, "lock-all")`, and include them in the 10xer `bound` list
  - `lock_idle_minutes_and_lock_project_folders_follow_both_windows_live` (two windows, per `docs/preferences.md`)
  - `the_locked_folders_group_lists_known_folders_and_lock_all`
  - the catalog conflict audit (`audit_of_default_tables_is_clean`) must pass unchanged
- [ ] **Step 2: Implement**, including the 13-language strings and `docs/keyboard-shortcuts.md` / `docs/preferences.md` rows.
- [ ] **Step 3: Commit** `feat(locked): menus, sidebar group, shortcuts and settings`

### Task 11: Locked projects

**Files:**
- Modify: `crates/strata-fs/src/services/projects.rs` (`Project`: `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub locked: bool`), `projects/store.rs` (a locked project's details are read from and saved to `<store>/project.json` through its mount), `src/ui/projects.rs`, `src/ui/projects/page.rs`, `src/ui/window/sidebar_projects.rs`, `src/ui/browser/overview.rs`, `src/ui/search/results.rs` (lock icon on name rows)
- Test: `crates/strata-fs/src/services/projects/tests.rs`, `src/ui/projects/tests.rs`

**Interfaces:**
- Consumes: `create`, `Registry::{unlock, lock}`, `Location::locked` with a project's `id`.
- Produces: `pub fn lock_project(id: &str, password: &Secret, tool: &Gocryptfs) -> Result<RecoveryKey, LockError>` moves everything but `id, name, colour, icon` into the store and sets `locked: true`; `pub fn unlock_project(id, Unlock) -> Result<(), LockError>`; `pub fn remove_project_lock(id, Unlock)`. With `lock_project_folders` off, the lock dialog lists the project's unlocked folders with **Lock these folders too…**; with it on, it walks through them one by one (each its own password).

- [ ] **Step 1: Write the failing tests:**
  - `a_locked_project_saves_only_its_name_colour_and_icon_in_projects_json`
  - `an_unlocked_project_saves_into_its_store`
  - `a_locked_project_shows_its_unlock_page_and_a_lock_icon_in_the_sidebar`
- [ ] **Step 2: Implement.**
- [ ] **Step 3: Commit** `feat(projects): lock a project's details with a password`

### Task 12: Real gocryptfs, packaging, QA and docs

**Files:**
- Modify: `tests/container/` image inputs (add `gocryptfs`, `fuse3`), `scripts/qa.sh` and `scripts/quality.sh` (`--device /dev/fuse` when present), `scripts/package-deb.sh` line ~90 (`Recommends:` add `gocryptfs, fuse3`), `scripts/package-rpm.sh` (recommends list: `gocryptfs`, `fuse3`), `packaging/rpm/strata.spec.in` (`Recommends:`), `THIRD_PARTY_LICENSES.md` (Lucide `shield-check` if added), `data/icons/scalable/actions/strata-shield-check.svg` (copied unchanged from Lucide)
- Create: `crates/strata-fs/tests/locked_gocryptfs.rs` (integration, skips with a printed notice when `gocryptfs` or `/dev/fuse` is missing), `tests/qa/scenarios/locked_folders/lock-unlock-autolock.jsonl`, `docs/locked-folders.md`; README features row and bullet
- Test: the integration file and the QA scenario

**Interfaces:**
- Consumes: everything above.

- [ ] **Step 1: Ask the owner** before changing the test image (`STRATA_CONTAINER_ENGINE=podman python3 scripts/image_base.py build`, once).
- [ ] **Step 2: Write the integration tests** against real gocryptfs:
  - `init_mount_write_lock_and_the_files_are_scrambled_on_disk`
  - `a_recovery_key_unlocks_and_sets_a_new_password`
  - `change_password_with_two_secrets_never_puts_them_in_argv` (scan `/proc/<pid>/cmdline` of the spawned processes while they run)
  - `idle_timeout_unmounts_by_itself` (`-idle 1m` with a short test override if gocryptfs accepts seconds; otherwise mark `#[ignore]` with the reason)
- [ ] **Step 3: Write the QA scenario:** lock a folder, see scrambled names from a plain listing of the cipher folder outside SFE, unlock, and see the page return after the mount ends.
- [ ] **Step 4: Packaging and docs:** Recommends lines, `docs/locked-folders.md` (what it protects, what it doesn't, recovery key, other apps' leftovers, SSD note), README.
- [ ] **Step 5: Commit** `feat(locked): package gocryptfs, real-tool tests, QA scenario and docs`

### Final batch (owner approval before each run)

- [ ] Scoped compile and tests on `-j 1`: `locked`, `projects`, `navigation_history`, `tabs_session`, `thumbnail`, `keyboard_policy`, `keys::`, `shortcut_reference`, `settings::search`, `preferences`, `sidebar`, `i18n::`, `missing_tools`.
- [ ] Container QA scenario via `./scripts/qa.sh lock-unlock-autolock` (after the image change).
- [ ] `cargo fmt --all --check` and clippy on `-j 1`; `git diff --check`; `cargo deny check licenses`.
- [ ] One whole-branch review (one subagent, cheaper model), then fixes, then a final scoped rerun of what the fixes touched.
