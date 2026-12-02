# SFE state

SFE (Smart File Explorer) is a fork of Strata (MIT). Branch `feat/sfe-phase0`, no remote yet.

- Architecture spec: `docs/superpowers/specs/2026-12-02-linux-explorer-design.md`
- Visual spec: `docs/sfe-visual/design.md`
- Current plan: `docs/superpowers/plans/2026-12-02-sfe-phase0-and-look.md`

## Done (2026-12-02)

| Task | Commit | Verified |
|---|---|---|
| 1 Branch + docs | `d47a54ec` | yes |
| 2 Product identity (`strata_core::product`, app ID `app.sfe.Sfe`, dirs `sfe`, titles, QA titles) | `14fa6112` | strata-core tests only |
| 3 Updater off unless `STRATA_UPDATER=enabled`; default features `[]` (no UnRAR) | see log | no |
| 4 `sfe-graphite` theme, fresh-profile default | see log | no |
| 5 Red Hat Text/Display bundled; interface stack falls back to sans | see log | no |
| 6 Sidebar headings sentence case (`sidebar.pinned`, `sidebar.devices`), caption tracking removed | see log | no |

"Verified: no" means written test-first but not yet compiled: GTK development files were missing on the host.

## Next step

1. Build and run targeted tests (host after `apt-get install` from the plan, or in the pinned container):
   - `./scripts/test-headless.py product::`
   - `./scripts/test-headless.py build_info::`
   - `./scripts/test-headless.py preferences::`
   - `./scripts/test-headless.py theme::`
   - `./scripts/test-headless.py sidebar`
2. Fix whatever fails, then Task 7 (optional shortcut bar) in the plan.
3. Screenshots of columns view, sidebar, settings on a private Xvfb display; compare with `docs/assets/strata-columns.png` for the owner's P0 review.

## Known

- `trusted_command::tests::installed_target_outside_trust_roots_needs_an_owned_unwritable_chain` fails on the host before any SFE change (host environment; upstream runs it in its container).
- 56 other uppercase labels (settings, preview details, diagnostics) still need a 13-language sentence-case pass.
- No SFE desktop file, D-Bus service or icon yet; packaging phase.
- Machine: about 3 GB free RAM; use `CARGO_BUILD_JOBS=4`.
