# SFE state

SFE (Smart File Explorer) is a fork of Strata (MIT). Branch `feat/sfe-phase0`, pushed to github.com/gourab026/SFE (PR #1 into `main`). GitHub Actions is turned off on that repo by the owner's choice: Strata's workflows would fail there.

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

## Next step

1. Owner tries split view (F3), the preview Open With menu, and text sharpness on the real desktop.
2. Run the skipped suites before any merge: `./scripts/test-headless.py` for `keys::`, `i18n::`, `ui::theme::`, `ui::settings::`, `ui::window::`, then QA in the container. Expect fixes where tests match old names (Strata, capitals, manual font mode, Website link).
3. Split view polish: hide the second half's sidebar and window buttons; remember split and direction in the session.
4. Remaining phase 2: Backspace to parent in default mode, bulk rename, remote thumbnails off, verify-after-copy (opt-in; needs tests, not to ship untested).

## Known

- Automatic font rendering may clip the top pixel row of some glyphs (GNOME/gtk#8395); watch for it.
- On Xvfb, `xdotool key F3` arrives as Alt+F3; verify F-key shortcuts with a temporary letter binding.
- Never run the container (`docker`) and host builds on the same checkout: `test-headless.py` drops `CARGO_TARGET_DIR`, so container build scripts land in host `target/` with `/workspace` paths. Fix: `cargo clean -p <crate>`.
- `file_providers` tests (9) fail on this host on unmodified upstream code too.

- `trusted_command::tests::installed_target_outside_trust_roots_needs_an_owned_unwritable_chain` fails on the host before any SFE change (host environment; upstream runs it in its container).
- Internal identifiers stay Strata-named on purpose (crates `strata-*`, `@strata_*` tokens, `STRATA_*` env, `io.github.lgse.Strata` app files, binary `strata`) to keep upstream merges cheap; rename at packaging.
- No SFE desktop file, D-Bus service or icon yet; packaging phase.
- Machine: about 3 GB free RAM; use `CARGO_BUILD_JOBS=4`.
