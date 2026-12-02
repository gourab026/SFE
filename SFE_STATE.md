# SFE state

SFE (Smart File Explorer) started as a fork of Strata (MIT). On 2026-12-02 the owner chose a fresh history: github.com/gourab026/SFE `main` is one root commit, "SFE 0.1.0" (a4560274). Strata's 1,284-commit history survives only in the local branch `strata-history-backup`. The `upstream` remote and Strata's `.github` workflows, issue templates, FUNDING and dependabot files are gone. Upstream Strata fixes can no longer be merged; copy them by hand. Work happens on feature branches off `main` (now `feat/phase2`). GitHub Actions is off on the repo by the owner's choice.

- Architecture spec: `docs/superpowers/specs/2026-12-02-linux-explorer-design.md`
- Visual spec: `docs/sfe-visual/design.md`
- Current plan: `docs/superpowers/plans/2026-12-02-sfe-phase0-and-look.md`

## Done (2026-12-02)

All verified on the host (Kali, GTK 4.24.1, Rust 1.99.1) with `./scripts/test-headless.py`:

| Task | Proof |
|---|---|
| Identity: `strata_core::product` (app ID `app.sfe.Sfe`, dirs `sfe`, window title, About, QA titles, nav history, providers, paths shown in Settings) | `product::`, `ui::search`, `ui::browser::peek`, `letter_bookmarks`, `ui::window::tests::preferences`, `navigation_history` pass |
| Updater off unless `STRATA_UPDATER=enabled`; default features `[]` (no UnRAR) | `build_info::` pass |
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
| a4560274 | Fresh history: GitHub `main` is one root commit (owner's choice) |
| 439bd208 | Command `sfe`; desktop entry and icon `app.sfe.Sfe`; install, Nix, D-Bus and QA scripts follow |
| 511c4675 | Split button in the header; while split only one sidebar and one set of window buttons |
| 44c50895 | Bulk rename: 2+ items → dialog (find/replace, numbers, live preview, clash checks); sequential renames, one undo step each; planner `strata-fs app::bulk_rename` has 4 passing unit tests |
| 71abd738 | Split: F1 hint shown once (bottom-left half) |
| ca1639bc | Setting "Thumbnails on network drives", off by default (GVfs locations only) |

## Next step

1. Owner tries on the real desktop: split (button or F3), bulk rename (select files, F2), network thumbnails setting, text sharpness.
2. Run the skipped suites before trusting a release: `./scripts/test-headless.py` for `keys::`, `i18n::`, `ui::theme::`, `ui::settings::`, `ui::window::`, `ui::preferences::`, then QA in the container. Expect fixes where tests match old names (Strata, capitals, manual font mode, Website link, binary `strata`).
3. Bulk rename v2: one undo step for the whole batch (needs undo-engine tests, `undo/group.rs`).
4. Verify-after-copy: opt-in only, and only with tests; not to ship untested.
5. Split view: remember split and direction in the session; F3 conflicts possible on some desktops.
6. End: screenshots for the GitHub README (owner asked), then decide on renaming internal `strata-*` names.

## Known

- Automatic font rendering may clip the top pixel row of some glyphs (GNOME/gtk#8395); watch for it.
- On Xvfb, `xdotool key F3` arrives as Alt+F3; verify F-key shortcuts with a temporary letter binding.
- Never run the container (`docker`) and host builds on the same checkout: `test-headless.py` drops `CARGO_TARGET_DIR`, so container build scripts land in host `target/` with `/workspace` paths. Fix: `cargo clean -p <crate>`.
- `file_providers` tests (9) fail on this host on unmodified upstream code too.

- `trusted_command::tests::installed_target_outside_trust_roots_needs_an_owned_unwritable_chain` fails on the host before any SFE change (host environment; upstream runs it in its container).
- Internal identifiers are still Strata-named (crates `strata-*`, `@strata_*` tokens, `STRATA_*` env, `io.github.lgse.Strata` app files, binary `strata`). With upstream merges gone, the reason to keep them is weaker; the owner has not yet decided whether to rename now or at packaging.
- No SFE desktop file, D-Bus service or icon yet; packaging phase.
- Machine: about 3 GB free RAM. Builds use 2 jobs (untracked `.cargo/config.toml`). Run cargo as `env -u LD_PRELOAD cargo …`: the owner's `undo` shell tool otherwise copies every build binary and fills /home.
