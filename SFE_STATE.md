# SFE state

SFE (Smart File Explorer) is a fork of Strata (MIT). Branch `feat/sfe-phase0`, no remote yet.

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

## Next step

1. Owner reviews `~/Desktop/sfe-vs-strata.png` (P0: does not look AI-made).
2. Task 7 in the plan (optional shortcut bar).
3. `./scripts/quality.sh fmt` and `clippy`, then a full `./scripts/qa.sh` run in the container before any push.

## Known

- Footer label "F1 Shortcuts" renders squashed ("F1Shortcuts") at 0.85em with Red Hat Text in the GTK GPU renderer; the font itself renders correctly in pango-view. Investigate before hiding the bar.
- Selection shows a copper outline over a dark fill, not the solid copper bar from the visual spec.
- Never run the container (`docker`) and host builds on the same checkout: `test-headless.py` drops `CARGO_TARGET_DIR`, so container build scripts land in host `target/` with `/workspace` paths. Fix: `cargo clean -p <crate>`.
- `file_providers` tests (9) fail on this host on unmodified upstream code too.

- `trusted_command::tests::installed_target_outside_trust_roots_needs_an_owned_unwritable_chain` fails on the host before any SFE change (host environment; upstream runs it in its container).
- 56 other uppercase labels (settings, preview details, diagnostics) still need a 13-language sentence-case pass.
- No SFE desktop file, D-Bus service or icon yet; packaging phase.
- Machine: about 3 GB free RAM; use `CARGO_BUILD_JOBS=4`.
