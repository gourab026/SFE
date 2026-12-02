# SFE Phase 0 + Graphite Look Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn the Strata checkout into SFE that builds, runs side by side with Strata, never self-updates to Strata, ships no UnRAR, and starts with the Graphite and Copper look.

**Architecture:** Smallest possible edits to upstream files. One product-identity module in `strata-core` holds every name that differs from Strata. Look changes go through the existing theme catalog, font module, preference system and `src/style.css`.

**Tech Stack:** Rust 1.99.1 (`cargo +1.99.1`), GTK 4 via gtk4-rs 0.11, existing Strata test scripts.

**Spec:** `docs/superpowers/specs/2026-12-02-linux-explorer-design.md` (phase 0) and `docs/sfe-visual/design.md` (look).

## Global Constraints

- Keep package name `strata`, crate names `strata-*`, `@strata_*` CSS tokens, `STRATA_*` env vars, gresource paths `/io/github/lgse/Strata/...` and `strata-` asset names. Renaming them makes every upstream merge conflict.
- New user-facing strings go into all 13 catalogs under `data/locales/` in the same change (AGENTS.md).
- Tests live in adjacent `tests.rs` modules, never inline; no layout tests (AGENTS.md).
- Every colour via `@strata_*` tokens (AGENTS.md Theming).
- Work on branch `feat/sfe-phase0`; never commit to `main`. No push (no remote yet). Owner override of issue-first workflow recorded in commit bodies.
- Builds: `CARGO_BUILD_JOBS=4`, debug profile while iterating (machine has about 3 GB free RAM).
- Targeted tests: `./scripts/test-headless.py <filter>`; must select at least one test.

## Review Focus

1. A user who already runs Strata: SFE must not read or write `~/.config/strata`, `~/.local/state/strata`, `~/.local/share/strata` or Strata's runtime dir. Pinned in Task 2.
2. Strata and SFE open at the same time: SFE must not hand its window to the running Strata through the shared D-Bus app name. Pinned in Task 2.
3. Plain `cargo build` with no env vars must produce a build with no updater and no UnRAR. Pinned in Task 3.
4. Red Hat Text missing on disk or failing to register: interface text falls back to a sans family, not monospace. Pinned in Task 5.
5. Existing users of a saved Strata theme are unaffected; only fresh profiles get `sfe-graphite`. Pinned in Task 4.

---

### Task 1: Branch, baseline build and baseline tests

**Files:** none changed except committing `docs/superpowers/` and `docs/sfe-visual/`.

- [ ] **Step 1:** `git switch -c feat/sfe-phase0`; commit the two design docs and this plan: `docs: add SFE design, visual design and phase 0 plan`.
- [ ] **Step 2:** Baseline build: `CARGO_BUILD_JOBS=4 cargo +1.99.1 build` (with default features, unchanged code). Expected: finishes, `target/debug/strata` exists. Record wall time.
- [ ] **Step 3:** Baseline tests: `./scripts/test-headless.py storage::` and `./scripts/test-headless.py theme::`. Expected: pass, nonzero count. Record counts in the resume file (Task 8).

### Task 2: Product identity

**Files:**
- Create: `crates/strata-core/src/product.rs`, `crates/strata-core/src/product/tests.rs`
- Modify: `crates/strata-core/src/lib.rs` (add `pub mod product;`), `crates/strata-core/src/storage.rs:170-176`, `crates/strata-fs/src/services/letter_bookmarks.rs:25`, `crates/strata-fs/src/adapters/local_jobs.rs:77`, `crates/strata-desktop/src/services/update_check.rs:269`, `src/main.rs:37,546`, `src/portal.rs:37,212`, `src/ui/window/launch.rs:93`, `src/ui/settings/about.rs:28`, `src/assets.rs:294`, `src/qa/targets/lookup.rs` (title match)
- Create: `data/app.sfe.Sfe.desktop` (copy of `data/io.github.lgse.Strata.desktop` with Name=SFE, Exec=sfe, Icon kept as `io.github.lgse.Strata`)

**Interfaces:**
- Produces (in `strata_core::product`):
  - `pub const APPLICATION_ID: &str = "app.sfe.Sfe";` (provisional until the Flathub ID in phase 6)
  - `pub const CHOOSER_APPLICATION_ID: &str = "app.sfe.Sfe.FileChooser";`
  - `pub const DISPLAY_NAME: &str = "SFE";`
  - `pub const DIR_NAME: &str = "sfe";`
  - `pub const ICON_NAME: &str = "io.github.lgse.Strata";` (bundled icon keeps its resource name until branding art exists)

- [ ] **Step 1: Failing tests** in `product/tests.rs`:
  - `config_and_state_dirs_use_sfe_name`: `storage::config_directory().ends_with("sfe")` and `storage::state_directory().ends_with("sfe")`; neither path contains a component equal to `"strata"`.
  - `application_ids_differ_from_strata`: `APPLICATION_ID != "io.github.lgse.Strata"` and `CHOOSER_APPLICATION_ID.starts_with(APPLICATION_ID)`.
- [ ] **Step 2:** `./scripts/test-headless.py product::` fails (module missing).
- [ ] **Step 3:** Add the constants; replace the literal `"strata"` dir joins in the four files with `product::DIR_NAME` (letter bookmarks becomes `format!("{}/letter-bookmarks.json", DIR_NAME)`); replace `APPLICATION_ID`, `CHOOSER_APPLICATION_ID`, the two `set_application_name("Strata")`, window title and About label with the product constants; `set_default_icon_name` uses `ICON_NAME`; QA lookup matches `DISPLAY_NAME`.
- [ ] **Step 4:** `./scripts/test-headless.py product::` and `./scripts/test-headless.py storage::` pass; fix any test that asserted the old literal names by referencing the constants instead.
- [ ] **Step 5:** Commit `feat(identity): give SFE its own app ID, names and data directories`.

### Task 3: Updater off and no UnRAR by default

**Files:**
- Modify: `crates/strata-desktop/build.rs:87-96` (unset `STRATA_UPDATER` now means disabled; only `enabled` turns it on), `Cargo.toml:91` and `crates/{strata-core,strata-fs,strata-preview}/Cargo.toml:15` (`default = []`)
- Test: `crates/strata-desktop/src/services/update_check/tests.rs` (or the existing tests module for update checks)

- [ ] **Step 1: Failing test** `sfe_builds_without_updater_by_default`: `assert!(cfg!(strata_updater_disabled))` in the default test build.
- [ ] **Step 2:** `./scripts/test-headless.py sfe_builds_without_updater_by_default` fails.
- [ ] **Step 3:** Change `configure_updater` so `None` emits `strata_updater_disabled`; set the four `default` feature lists to `[]`.
- [ ] **Step 4:** The test passes; `./scripts/test-headless.py update_` passes (tests that need the updater compiled in are expected to be cfg-gated upstream; if some fail, gate them with `#[cfg(not(strata_updater_disabled))]` and list them in the commit body).
- [ ] **Step 5:** Commit `build: compile out the updater and UnRAR by default`.

### Task 4: `sfe-graphite` theme as the fresh-profile default

**Files:**
- Modify: `data/themes/catalog.toml` (new `[[themes]]` entry), `src/ui/preferences/defaults.rs:12`
- Test: existing default-preferences tests under `src/ui/preferences/` and theme catalog tests

**Values (from `docs/sfe-visual/design.md` §3.1):** `id = "sfe-graphite"`, `name = "SFE Graphite"`, background `#000000`, surface `#1a1a1a`, text `#ececec`, accent `#c8946a`, danger `#d0675c`, muted `#292929`, highlight `#75543d`, border `#3a3a3a`, dim_text `#9a9a9a`. Syntax: keyword `#c8946a`, string `#a9b98a`, constant `#d6a77a`, type `#d9c39a`, preprocessor `#9a9a9a`.

- [ ] **Step 1: Failing test** (extend the existing defaults test): fresh `Preferences::default().theme == "sfe-graphite"`; catalog lookup of `"sfe-graphite"` returns the accent `#c8946a`.
- [ ] **Step 2:** `./scripts/test-headless.py preferences::` fails on the theme assertion.
- [ ] **Step 3:** Add the catalog entry (alphabetical position per catalog order) and change the default.
- [ ] **Step 4:** `./scripts/test-headless.py preferences::` and `./scripts/test-headless.py theme::` pass, including contrast-floor tests.
- [ ] **Step 5:** Commit `feat(theme): add SFE Graphite and make it the default`.

### Task 5: Red Hat interface typeface

**Files:**
- Create: `data/fonts/RedHatText[wght].ttf`, `data/fonts/RedHatDisplay[wght].ttf` (from https://github.com/RedHatOfficial/RedHatFont, OFL 1.1, record revision)
- Modify: `src/assets.rs:237-285` (embed and write both fonts beside JetBrains Mono), `src/ui/theme/font.rs:4` (`DEFAULT_FAMILIES = ["Red Hat Text", "JetBrains Mono", "JetBrainsMono Nerd Font"]`), `src/ui/theme/font.rs` stylesheet fallback generic `monospace` becomes `sans-serif`, `THIRD_PARTY_LICENSES.md`, `src/ui/theme/tests/live.rs:340-355` expectations
- Keep explicit `font-family: "JetBrains Mono"` rules in `src/style.css` for code and size cells.

- [ ] **Step 1: Failing test** in the font tests: `stylesheet(None)` lists `"Red Hat Text"` first and ends with `sans-serif`.
- [ ] **Step 2:** `./scripts/test-headless.py theme::` fails.
- [ ] **Step 3:** Implement; update the live-font expectations to the new first family.
- [ ] **Step 4:** `./scripts/test-headless.py theme::` and `./scripts/test-headless.py assets::` pass.
- [ ] **Step 5:** Commit `feat(theme): use Red Hat Text for interface text`.

### Task 6: Remove interface tells and add motion (CSS only)

**Files:** Modify `src/style.css`.

- [ ] **Step 1:** Remove `text-transform: uppercase` and letter-spacing from `.transfer-progress-caption` (line ~1428) and any other uppercase label rule found by `grep -n 'text-transform' src/style.css`.
- [ ] **Step 2:** Replace the coloured whole-window frame (if styled with accent border) with no frame; focus stays a 1 px `@strata_accent` line on the focused control only.
- [ ] **Step 3:** Add transitions from the motion table in `docs/sfe-visual/design.md` §3.3 to popovers and hover states (`transition: background-color 120ms ease;`, popover `opacity` 180 ms `cubic-bezier(.165,.84,.44,1)`). No transitions on row selection.
- [ ] **Step 4:** Build, launch on a private Xvfb display (never the desktop) and take screenshots of columns view, sidebar and settings with `scripts/qa-drive.sh` if it can capture, else the visual baseline scenario; compare with `docs/assets/strata-columns.png`.
- [ ] **Step 5:** Commit `style: remove uppercase labels and window frame, add user-triggered motion`.

### Task 7 (stretch): Hide the shortcut bar by default

**Files:** `src/ui/preferences.rs` (field `show_shortcut_bar: bool`, default `false`), `src/ui/preferences/appearance_settings.rs` (getter/setter following `interface_font`), `src/ui/shortcut_footer.rs` (bind via `PreferenceManager::bind_preference`, hide the stack when false; F1 unaffected), settings page toggle reusing the existing toggle builder, 13 catalogs key `settings.appearance.shortcut_bar` (English "Shortcut bar"), saved-preferences fixture per `docs/preferences.md`.

- [ ] Tests per `docs/preferences.md`: startup before Settings opens hides the bar; toggling in one window updates a second window; F1 still opens the reference with the bar hidden.
- [ ] Commit `feat(ui): make the shortcut bar optional and hidden by default`.

### Task 8: Resume pointer

- [ ] Write `SFE_STATE.md` at repo root with: done tasks, test counts, exact next step, commands. Add memory `sfe-resume.md` in the owner's memory directory and its `MEMORY.md` line.
- [ ] Commit `docs: add SFE resume state`.
