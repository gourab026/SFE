# SFE state

SFE (Smart File Explorer) started as a fork of Strata (MIT). On 2026-12-02 the owner chose a fresh history: github.com/gourab026/SFE `main` is one root commit, "SFE 0.1.0" (a587f7a1). Strata's 1,284-commit history survives only in the local branch `strata-history-backup`. The `upstream` remote and Strata's `.github` workflows, issue templates, FUNDING and dependabot files are gone. Upstream Strata fixes can no longer be merged; copy them by hand. Work happens on feature branches off `main` (now `feat/phase2`). GitHub Actions is off on the repo by the owner's choice.

- Architecture spec: `docs/design/architecture.md`
- Visual spec: `docs/sfe-visual/design.md`
- Phase 0 plan (done): removed from the tree; see `git show 9c07c1e2:docs/superpowers/plans/2026-12-02-sfe-phase0-and-look.md`

## Done (2026-12-02)

All verified on the host (Kali, GTK 4.24.1, Rust 1.99.1) with `./scripts/test-headless.py`:

| Task | Proof |
|---|---|
| Identity: `strata_core::product` (app ID `app.sfe.Sfe`, dirs `sfe`, window title, About, QA titles, nav history, providers, paths shown in Settings) | `product::`, `ui::search`, `ui::browser::peek`, `letter_bookmarks`, `ui::window::tests::preferences`, `navigation_history` pass |
| Updater off unless `STRATA_UPDATER=deb`; default features `[]` (no UnRAR) | `build_info::` pass |
| `sfe-graphite` theme, fresh-profile default | `ui::preferences::`, `ui::theme::` (71) pass |
| Red Hat Text/Display bundled; interface stack falls back to sans | `font::tests`, `interface_font_applies`, `assets::` pass |
| Sidebar headings sentence case, caption tracking removed | `ui::window::tests::sidebar` (14), `i18n::` (12) pass |

Screenshot: `~/Desktop/sfe-vs-strata.png` (top stock Strata, bottom SFE).
Full suites, QA container scenarios, fmt and clippy have **not** been run yet.

## Done after the owner said "skip tests" (2026-12-02)

No test suites ran for these commits; each was built and checked by hand on a private Xvfb display.

| Commit | What |
|---|---|
| 5684cbbf | Strata-named portal, D-Bus and udiskie installers off by default (`STRATA_INTEGRATIONS=runtime` restores) |
| 486fafe7 | Blank header space drags and maximizes the window |
| d5c17321 | Split view: F3, Shift+F3 direction, Shift+F5/F6 copy/move to other half (`src/ui/window/composition/tabs/split.rs`) |
| 1ddeb114 | Preview "Open With" chevron: installed apps, video resumes at the same second |
| 84c7b5d5 | GTK automatic font rendering (fixes "F1Shortcuts" squeeze, bunched letters) |
| bb8dfc86 | Clicking a row in a clipped column scrolls it into view |
| 892a136e | Rebrand: README, LICENSE, Cargo metadata v0.1.0, every catalog value says SFE, sfe wordmark icon |
| 81a5cbe8 | No letter-spaced capitals: 631 labels sentence case, tracking removed |
| a587f7a1 | Fresh history: GitHub `main` is one root commit (owner's choice) |
| 25d0d905 | Command `sfe`; desktop entry and icon `app.sfe.Sfe`; install, Nix, D-Bus and QA scripts follow |
| a12a47dc | Split button in the header; while split only one sidebar and one set of window buttons |
| 576b7df1 | Bulk rename: 2+ items → dialog (find/replace, numbers, live preview, clash checks); sequential renames, one undo step each; planner `strata-fs app::bulk_rename` has 4 passing unit tests |
| da264612 | Split: F1 hint shown once (bottom-left half) |
| b86d5263 | Setting "Thumbnails on network drives", off by default (GVfs locations only) |

## Done (2026-12-07)

Each fix has a regression test that failed before the fix and passes after, run with `./scripts/test-headless.py` on the host.

| Commit | What | Proof |
|---|---|---|
| b8fbdf64 | Open With history was written to Strata's `~/.local/share/strata/recent-apps.toml`; now under `sfe` (old SFE history there is not migrated, it mixes Strata's) | `recent_apps::` 19 pass, new path test was red first |
| e4e150f0 | Docs name the `sfe` paths for settings, tabs, actions, providers, themes, `style.css`, folder views, letter bookmarks (portal, udiskie, install-source really still use `strata`) | review |
| 92a3e3ca | Preview Open With chevron: GTK 4.24 `MenuButton` frees a create-popup callback on every dispose without clearing it, so a window or tab with a preview could crash with "double free or corruption" on close. Now one popover, refilled on show; a stale lookup adds nothing | `preview::tests::open_with` (mutation: guard removed → red) |
| 3c56ad08 | Split view dropped every per-tab key in both halves, and after leaving split (reparenting unrealized the tab, which ran close-tab teardown). Escape no longer cancelled an inline rename, so a later click away committed the name. Split now marks moving tabs (`TAB_MOVING`); the two one-shot unrealize teardowns skip them | `tabs::tests::split` (red: "a dispatcher claims Escape") |
| 8ac2b243 | Docs: fresh installs select SFE Graphite, not Tokyo Night | review |
| c64c08f3 | Tests expect SFE window titles and sentence-case VISUAL/UNSET text (rename fallout) | the 5 tests pass |
| 2b284d3d | README shows SFE screenshots (columns, split, bulk rename; private Xvfb, throwaway home, metadata stripped); Strata media removed | links checked |

Validation run on 2026-12-07 (host, `./scripts/test-headless.py -- ui::window:: ui::preview::`, 1,405 tests built): 482 passed, 6 failed. Five were rename fallout, fixed in c64c08f3 and rerun green. `keyboard_dispatch::icon_motion::tenxer_icons_move_spatially_open_explicitly_and_peek` failed once under full load (`h` landed elsewhere) and passed 4 of 4 alone: timing-flaky (`pump(30)`). Re-driven with real X input on a private Xvfb, debug build from 3c56ad08: rename + Escape + click away left the file named as before in the new half, the clicked half and after leaving split; Up moved the cursor in each; closing a tab, then the window, each after using the preview's Open With menu, exited without a crash. `target/release/sfe` (Dec 2) has none of these fixes. Not run: fmt/clippy (pre-push), CodeScene (no `CS_ACCESS_TOKEN`), the other suites below, QA container.

## Done (2026-12-07, later)

Scoped tests with `./scripts/test-headless.py` on the host; each new regression test was red without its fix (mutation checked).

| Commit | What | Proof |
|---|---|---|
| (pushed) | Entering split no longer stops the active preview | `tabs::tests::split::moving_tabs_in_and_out_of_split_keeps_their_previews` |
| (pushed) | Bulk rename: one Ctrl+Z undoes the whole batch, one redo repeats it | `app::browser::tests::undo::batch` |
| bd675c6b | Markdown preview joins a paragraph's lines (CommonMark soft breaks); release notes keep them | `strata-preview` markdown tests |
| 24775274 | Split view and its direction come back with the saved tabs; no F3 conflicts found in the app | `split_view_and_its_direction_return_with_the_saved_tabs`, `tabs_session` |
| ed353086 | Batch undo test holds the shared main context (flaked in parallel runs) | `app::browser::` 417 pass |
| 8f8ea987 | Settings → General → File transfers → Verify copies (off by default): each local copy is read back and compared before it is kept; mismatch fails the item and keeps what was there. Not covered: `sftp://` and other GIO copies, and the publish fallback that copies an already checked stage | `local_operations::tests::verify`, `verifying_copies_applies_before_settings_and_follows_changes_across_windows`, `i18n::` |
| (packaging) | `scripts/package-deb.sh` builds `sfe_<ver>_<arch>.deb` (desktop entry, icon; portal backend and FileManager1 service as opt-in templates; README.Debian with the udiskie hook); `sfe --version` says `sfe` | package built and inspected; `tests::version_line` |

Not run: QA container (pinned image unavailable), CodeScene (no token). Host-only failures unchanged: `file_providers` (9), `trusted_command` trust-root test, the umask-dependent merge read-only test.

## Done (2026-12-07, evening): look and Theme page

Owner's picks are in `git show 9c07c1e2:docs/superpowers/research/2026-12-07-theme-settings.md` (Owner's choices). Host checks only: format and clippy (`-D warnings`) pass with cargo on the host, because the pinned image is unavailable. Tests are scoped with `-j 1`.

| Commit | What | Proof |
|---|---|---|
| 3e970d96 | Optional theme colors for folder and file icons, selection, drop target and button frames | `ui::theme::tests::components` |
| c8f899da | New default look: SFE Tide, JetBrains Mono, file icons in theme colors | `ui::theme::`, `ui::preferences::`, fresh-profile screenshot |
| b8883473 | Drag card (names, count, "+ Move to Design") and "+ Move here" on the target; only the innermost target's decision shows | `drag_card::`, `ui::browser::clipboard::`, real drag on Xvfb |
| 10f52b89 | Folder-and-prompt logo (About, app icon); spaced header buttons | `assets::`, `composition::tabs`, screenshots |
| b62a81be | Editor: Interface parts (unset until chosen) and readability warning; catalog test shares the floors | `editor::tests`, `readability::tests` |
| 19395960 | Import/Export theme (untrusted file: non-blocking open, regular file, 64 KiB, validated, never replaces) | `ui::theme::transfer`, `settings::theme::transfer` |
| 1232b05f | Custom CSS row: Edit, Import (whole file shown, written only on Apply), Remove; `style.css.bak` kept | `ui::theme::custom_css`, `settings::theme::custom_css` |
| bbe02301 | "Try an accent" swatches from bundled themes open the editor with only the accent changed | `accent_quick_tweak…`, `every_accent_swatch…`; `ui::settings::` 174 pass |

## Done (2026-12-23): 0.6 on `feat/16-find-browse-tidy` (issue #16)

The owner paused the 0.5.1 release: 0.6.0 is the next release and includes the 0.5.1 changes. Tests are scoped `./scripts/test-headless.py` runs on the host.

| What | Where |
|---|---|
| Type to jump (default changed from filtering to jumping) | `strata-fs app::type_ahead`, `ui/browser/type_to_jump.rs` |
| Rarer menu actions under More; one toolbar in split view; brighter SFE Tide | `context_menu/item_options.rs`, `composition/tabs/split.rs`, themes |
| Undo history, Ctrl+Alt+Z | `ui/browser/undo_history.rs` |
| Notifications after operations of 10 s or more | `ui/browser/progress/notify.rs` |
| Search filters, saved searches, plain-language search | `docs/search.md` |
| Disk usage; folder compare | `docs/disk-usage.md`, `docs/compare-folders.md` |
| Rules watched all the time; suggestions from moves | `ui/projects/watcher.rs`, `services::habits` |
| Shelf, touchpad swipes, welcome page | `docs/shelf.md`, `ui/browser/swipe.rs`, `ui/welcome.rs` |
| Folders open in place in List view | `app/navigation/tree.rs` (order, no GTK), `app/browser/tree.rs` (listing, watching), `ui/browser/tree_view.rs` |

Not verified: the QA container (pinned image unavailable, so changed scenarios are unproven), CodeScene (no token). `scripts/icon_packs.py` fails since the folder-style icons, which have no pack mappings; the `ellipsis` entries were added with its own functions.

The owner checked swipes and notifications on a real laptop. 0.6.0 came out on 2026-12-24; 0.6.1 (issue #20) gives the split view button and the shelf's list their theme colors. A new button or popover needs its own color rule in `src/style.css`, or GTK's white default shows: look at it in a dark theme.

Tree view, when changing it: a column with open folders keeps one flat entry list; every change goes through `ColumnState::settle_tree`, which restores the order and reports one splice. A reload closes the folders and opens them again after the listing is published.

## Next step

1. Theme slice 5: font downloads and font files from disk; icon packs (Phosphor, Tabler, Material Symbols, Iconoir, Material Icon Theme, Seti, Papirus download-only, installed, custom); header effects (off by default, follow Reduce motion); palettes Zenbones, Kanso, Nightfox, Mellow, Kanagawa Lotus. Downloads: pinned SHA-256, HTTPS, user data dir, never executed.
2. Owner tries the `.deb` on the real desktop. A package built on Kali needs glibc 2.43; build on the oldest target release for wider installs.
3. Decide on renaming internal `strata-*` names (portal and FileManager1 bus names still say Strata).
4. Before pushing: `./scripts/quality.sh fmt` and `clippy`, and `scripts/code-health.sh --changed` with a token.

## Known

- Automatic font rendering may clip the top pixel row of some glyphs (GNOME/gtk#8395); watch for it.
- On Xvfb, `xdotool key F3` arrives as Alt+F3; verify F-key shortcuts with a temporary letter binding.
- Never run the container (`docker`) and host builds on the same checkout: `test-headless.py` drops `CARGO_TARGET_DIR`, so container build scripts land in host `target/` with `/workspace` paths. Fix: `cargo clean -p <crate>`.
- `file_providers` tests (9) fail on this host on unmodified upstream code too.

- `trusted_command::tests::installed_target_outside_trust_roots_needs_an_owned_unwritable_chain` fails on the host before any SFE change (host environment; upstream runs it in its container).
- Internal identifiers are still Strata-named (crates `strata-*`, `@strata_*` tokens, `STRATA_*` env, `io.github.lgse.Strata` app files, binary `strata`). With upstream merges gone, the reason to keep them is weaker; the owner has not yet decided whether to rename now or at packaging.
- Machine: about 3 GB free RAM. Build and test with `-j 1`: on 2026-12-07 a 2-job build plus Firefox ran the machine out of memory and ended the desktop session. Screenshot scripts must kill their private session's daemons. Run cargo as `env -u LD_PRELOAD cargo …`: the owner's `undo` shell tool otherwise copies every build binary and fills /home.
