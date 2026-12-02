# SFE (Smart File Explorer): Design

Date: 2026-12-02
Status: draft, awaiting approval
Name: **SFE, Smart File Explorer** (decided 2026-12-02). Crate prefix `sfe-`, binaries `sfe` (GUI) and `sfe-tui` (TUI, separate binary so it never links GTK), config dir `~/.config/sfe/`. Flathub app ID (reverse-DNS, e.g. `io.github.<owner>.Sfe`) is set in phase 6. All names come from one constant.

---

## 1. Intent

A Linux file manager in Rust with two front ends that share one engine:

- a **GTK4 GUI**, built on a fork of [Strata](https://github.com/lgse/strata) (MIT)
- a **terminal UI (TUI)**, built with Ratatui

It must fix the problems Linux users complain about most (freezes on network drives, missing dual-pane, lost keyboard navigation, weak bulk rename …), install on as many distros as practical, and be easy to customise with themes, config files and plugins. Themes with strong character (8-bit, 1-bit, green-phosphor "wasteland terminal" style) are a later phase; this design only builds the **engine hooks** that make them possible.

**Audience (assumed, not confirmed):** public release. That is why packaging, plugin sandboxing and signed releases are in scope.

## 2. Goals, non-goals, anti-goals

### Goals
1. One engine, two front ends: GUI and TUI behave the same, read the same config, use the same themes, keymap and plugins.
2. Never freeze: the UI thread never does file I/O; a hung mount never stalls the rest.
3. Secure by default: risky file parsing is sandboxed, plugins are sandboxed, releases are signed.
4. Easy to customise: plain TOML config files, live reload, drop-in themes and plugins.
5. Wide install reach with an honest, tested support matrix (§9).
6. Fix the complaint list (§10).

### Non-goals (v1)
- Our own MTP (Android phone) stack: we rely on GVfs `mtp` (§10).
- Native cloud-drive clients (Google Drive, OneDrive): use GVfs/rclone mounts.
- Windows/macOS.
- A fully static, GLib-free TUI build: the shared core needs GLib (§6.4). Revisit later.
- Designing the actual retro themes: phase 7.

### Anti-goals (failure even if it "works")
- GUI and TUI drifting into two different products.
- Any blocking I/O on the UI thread, even "just this once".
- Plugins able to read or write files the user didn't grant.
- Copying another product's trademarks or art (e.g. naming a theme "Pip-Boy" or using Fallout artwork). Themes may be *inspired by* a style, but names and art are original.
- A permanent hard fork that can no longer take Strata's fixes.

## 3. Constraints

- Rust edition 2024; Strata pins toolchain **1.99.1** via `mise.toml`.
- Strata's floor: GTK **4.12+**, glibc **2.39+**, 64-bit Linux, Wayland primary (X11 supported). Source: Strata README.
- `unsafe_code = "deny"` workspace lint (keep it).
- `cargo deny` enforces that no crate under `crates/` depends on `gtk4`, `gdk4`, `sourceview5` or `gstreamer` (Strata `docs/workspace.md`). The TUI must obey the same rule.
- Strata moves fast (about 1,263 commits; latest checked: `53fbf40`, 2026-11-27, release v1.2.2). Our changes must be easy to rebase.
- Strata's default `rar` feature embeds **non-free UnRAR**. Public/Flathub builds use `--no-default-features`.

## 4. Approaches considered

| | A. Fork Strata, share one engine (**chosen**) | B. Fork Strata GUI, TUI on Yazi crates | C. Upstream-first |
|---|---|---|---|
| How | TUI is a second front end over Strata's GTK-free crates | GUI = Strata, TUI = Yazi (MIT) | Propose TUI/features to Strata as PRs |
| Same behaviour/config/plugins | Yes | No (two engines) | Yes |
| Speed to TUI | Medium | Fast | Slow (their review) |
| Long-term cost | Rebasing on Strata | Every fix twice | Lowest, if accepted |

**Picked: A**, by the user on 2026-12-02. Reason: one engine means one config, one theme system, one plugin API; bugs are fixed once.
We still send generic fixes upstream (C-style) to keep the fork thin.

## 5. What Strata already gives us (verified against source)

Verified by reading the cloned source at `53fbf40` unless marked *(README only)*.

| Area | What exists | Where |
|---|---|---|
| Workspace split for a second UI | `strata-core`, `strata-fs`, `strata-preview`, `strata-desktop` hold all non-GTK code; root crate is "the GTK interface" | `docs/workspace.md` |
| Controller | `app::Browser`, `BrowserEvent` live in **`strata-fs`** (not the GTK crate) | `crates/strata-fs/src/app/browser.rs` |
| Events | `OperationEvent`, `DirectoryEvent` | `strata-fs/src/services/{operations,file_source}.rs` |
| No UI-thread I/O | Main thread asserted I/O-free; per-mount lanes so a hung mount can't stall others | `docs/architecture.md` |
| Preview sandbox | bubblewrap supervisor + Landlock + seccomp; fails closed; **already handles Ubuntu 24.04 AppArmor `unpriv_bwrap`** by falling back to one-shot sandboxes | `docs/preview-sandbox.md` |
| Themes | 9 semantic colour tokens, 95 bundled themes, custom TOML themes, user `style.css`, live reload, Base16 mapping, contrast floors | `docs/themes.md` |
| Custom actions | Scripts in `~/.config/strata/actions/`; imported actions start **disabled**; **not sandboxed** | `docs/custom-actions.md` |
| Keymap | Remappable per mode; Yazi-style "10xer mode" | `docs/keymap.md` |
| Signed updates | Ed25519-signed manifest, SHA-256, provenance attestations | `docs/signed-updates.md` |
| Admin access | polkit for unreadable folders | `docs/administrator-access.md` |
| Perf budgets | first batch < 100 ms; 100k-entry dir scrollable while loading; UI batch ≤ 16.7 ms; peak < 150 MiB @100k | `docs/performance-baseline.md` |
| Packaging today | AUR, Fedora COPR, Nix flake, tarballs. **No Flatpak/AppImage/deb**: upstream says each needs its own design | `docs/packaging.md` |
| Preferences + keymap | serde-based preferences with persistence/migrations and keymap overrides, **but inside the GTK crate** (few GTK refs) | `src/ui/preferences.rs` (491 lines + submodules), `src/ui/keys.rs` |
| Panes | **No dual-pane.** `pane_count` means Miller-column depth | `src/ui/browser.rs:536` |
| Session restore | Tabs restored on launch, **GTK crate only** | `src/ui/window/composition/tabs.rs`, `src/ui/window/launch.rs` |

Code size (lines of Rust): GTK UI `src/ui` ≈ 242k; `strata-fs` ≈ 172k; `strata-preview` ≈ 31k; `strata-desktop` ≈ 13k; `strata-core` ≈ 8k.

**Consequence:** the "extract the controller" step we feared is already done upstream. The TUI can depend on `strata-fs` directly.
**Catch:** `strata-core` and `strata-fs` depend on `glib`/`gio`, and `strata-fs` has ~271 GLib main-loop calls (`idle_add`, `timeout_add`, `MainContext` …). The TUI therefore **runs a headless GLib main loop**. This is fine (GLib needs no display) and keeps behaviour identical.
**Second catch:** preferences, keymap and session (tabs) state live in the GTK crate. They must move to a GTK-free crate before the TUI can share them (§6.5). This is the one real extraction job, and it follows Strata's own extraction pattern, so it is an upstream candidate.

## 6. Architecture

### 6.1 Workspace layout

```
sfe/                                  (fork of lgse/strata)
├── Cargo.toml                        workspace, members = ["crates/*"]
├── src/                              GTK app (Strata's root crate, renamed binary `sfe`)
├── crates/
│   ├── strata-core/                  upstream, unchanged where possible
│   ├── strata-fs/                    upstream: listing, ops, trash, search, jobs, app::Browser
│   ├── strata-preview/               upstream: sandbox launcher + helper
│   ├── strata-desktop/               upstream: portal, D-Bus, updater, integrations
│   ├── strata-qa/, strata-test-support/
│   │
│   ├── strata-prefs/                 EXTRACTED  preferences schema + persistence + keymap overrides + session
│   │                                 state, moved out of src/ui (GTK-free; upstream candidate)
│   ├── sfe-tui/                       NEW  binary `sfe-tui` (Ratatui front end)
│   ├── sfe-theme/                     NEW  theme model extensions + terminal palette downsampling
│   └── sfe-plugin-host/               NEW  WASM plugin runtime (wasmtime, component model)
└── docs/
```

Where code goes (decision rule):
- **Generic file-manager features** both front ends need (dual-pane state, session restore, verify-after-copy, bulk rename, type-to-jump) go into `strata-fs` / `strata-prefs` as small, well-tested changes, each an **upstream-candidate PR**. Putting them in a wrapper crate would force large edits in the 242k-line GTK UI anyway.
- **Things only we want** (TUI, plugin host, retro theme hooks) go in `sfe-*` crates.
- Edits to `src/` (GTK UI) are limited to wiring new shared features into widgets.

`deny.toml` is extended so `strata-prefs`, `sfe-tui`, `sfe-theme` and `sfe-plugin-host` may not depend on GTK/GStreamer.

### 6.2 Layers

```
  ┌──────────── GTK GUI (src/) ────────────┐   ┌──────── sfe-tui ────────┐
  │ widgets render state, emit intents     │   │ ratatui widgets, same  │
  └───────────────┬────────────────────────┘   └───────────┬────────────┘
                  │  intents ↓        ↑ BrowserEvent / OperationEvent
  ┌───────────────┴────────────────────────────────────────┴────────────┐
  │ strata-fs: app::Browser controller, services, adapters, jobs        │
  │ strata-prefs · sfe-theme · sfe-plugin-host                            │
  ├─────────────────────────────────────────────────────────────────────┤
  │ strata-preview (sandboxed helper process)   strata-core (model, i18n)│
  ├─────────────────────────────────────────────────────────────────────┤
  │ GLib/GIO (GVfs: smb, sftp, mtp, trash)  ·  rustix syscalls  ·  D-Bus │
  └─────────────────────────────────────────────────────────────────────┘
```

### 6.3 Threading model (inherited)

- UI thread: GLib main context. Draws state, never touches the filesystem.
- Workers: copy engine, work queue, monitors, mount watcher, search, settings writer.
- Per-mount lanes bound concurrent work per mount.
- Stale work is cancelled by generation IDs; results stream in bounded batches.

### 6.4 TUI design (`sfe-tui`)

| Part | Design |
|---|---|
| Libraries | `ratatui` 0.30, `crossterm` backend, `ratatui-image` 7, `syntect` for code preview |
| Main loop | `glib::MainLoop` with no display. Same `app::Browser` as GUI |
| Input | stdin fd watched by a GLib unix-fd source; on readable, drain `crossterm::event::poll(0)`/`read` |
| Render | dirty flag + coalesced redraw, max ~60 fps; idle = no redraw, ~0% CPU |
| Resize | crossterm `Resize` event → mark dirty |
| Terminal setup | alternate screen + raw mode; restored on exit, panic and SIGTERM (panic hook) |
| Image protocol | `Picker::from_query_stdio()` **before** input reading starts (it reads replies from stdin). Kitty/Sixel/iTerm2, falls back to half-blocks |
| Thumbnails | Reuse `strata-preview` sandboxed thumbnailer output (PNG) → ratatui-image |
| Views | Miller columns (default), dual-pane, list, tree |
| Clipboard | OSC 52 (write); works over SSH |
| Open file | suspend TUI → run `$EDITOR`/opener → resume |
| Shell integration | `--cwd-file <path>` + shell function, so quitting can `cd` the shell |
| Mouse | click, scroll, double-click via crossterm |
| No desktop session (SSH, container, TTY) | Start anyway. If no D-Bus session bus / GVfs is present, run **local-only** (local + already-mounted paths), show one status-line notice; remote URIs, trash-over-GVfs and portals are disabled. GLib itself is the only hard runtime dependency |
| Security | **every filename is sanitised before drawing**: control chars and escape sequences are shown as `\x1b`-style text, never sent raw to the terminal (prevents terminal-escape injection from hostile filenames) |

Screen sketch:

```
 ~/Projects/sfe                                     [main] 2.1G free
┌ parent ──────┬ current ─────────────┬ preview ──────────────────┐
│ Desktop      │ ▸ crates/            │ [package]                 │
│▸Projects     │   docs/              │ name = "sfe"               │
│ Music        │   src/               │ edition = "2024"          │
│              │ ▶ Cargo.toml   2 KB  │                           │
└──────────────┴──────────────────────┴───────────────────────────┘
 NORMAL  4 items · 1 selected     copy 41% ████░░░░  /:search  ?:help
```

### 6.5 Config system (`strata-prefs`)

**One store, not two.** Strata's existing preferences schema, persistence (versioned, migrations, salvage of bad files, background writer) and keymap overrides are moved from `src/ui/` into the GTK-free `strata-prefs` crate. Both front ends read and write it. There is no second config system, so GUI and TUI cannot drift. TUI-only keys are added to the same schema under a `tui` section.

Existing Strata users: on first start, if `~/.config/strata/` exists and ours doesn't, offer a one-time import (copy, never move).

Location: XDG (`$XDG_CONFIG_HOME/<app-id>/`); `<app-id>` comes from one constant so a rename is a single change. Below it is shown as `sfe`.

```
~/.config/sfe/
├── config.toml        general settings (views, hidden files, previews, remote thumbnails …)
├── keymap.toml        [common], [gui], [tui] sections; later sections override earlier
├── themes/*.toml      theme files (§6.6)
├── style.css          optional GUI CSS override (inherited from Strata)
├── actions/           custom actions (inherited; scripts, trusted, disabled on import)
└── plugins/<id>/      WASM plugins (§6.7)
```

- Layering: built-in defaults → `/etc/sfe/` (admin) → user files. Later wins.
- Versioned schema with explicit migrations (Strata already does this for its settings; we follow the same pattern).
- Validation errors are logged and shown once; the bad key falls back to its default. A bad config never stops the app starting.
- Live reload via GIO file monitor; both front ends apply changes without restart.
- `sfe --print-default-config` writes a commented default file.
- GUI settings pages write the same files, so GUI and hand edits never fight.

### 6.6 Theme engine (`sfe-theme`): hooks only

Strata today: 9 semantic colour tokens → GTK CSS. We extend the model, not the themes:

| Hook | Why | GUI | TUI |
|---|---|---|---|
| Colour tokens (existing 9) | base | GTK CSS vars | downsampled: truecolor → 256 → 16 → mono, by `COLORTERM`/`TERM` |
| `font.family`, `font.size`, `font.hinting`, `font.antialias=false` | pixel fonts | app CSS + fontconfig | ignored (terminal controls font) |
| `palette.limit = "1bit" \| "16" \| "full"` | 1-bit / 8-bit looks | thumbnails and icons quantised (1-bit: Atkinson dither) | mono → reverse/bold styling |
| `icons.set` | pixel icon packs | icon theme override | glyph set (Nerd Font / ASCII) |
| `effects` (scanlines, glow) | CRT style | optional CSS overlay, off by default | none |
| `border.style` | chunky retro frames | CSS | ratatui border set (plain/thick/double/ascii) |

**Spike needed (phase 0):** confirm GTK4 honours app-level pixel fonts with antialiasing off, at integer scale, on Wayland + fractional scaling.

### 6.7 Plugin system (`sfe-plugin-host`)

Two tiers.

| Tier | What | Trust | Status |
|---|---|---|---|
| 1. Custom actions | Bash/Python/command scripts | Trusted; runs as user; disabled on import | Exists (Strata) |
| 2. WASM plugins | `.wasm` components + `plugin.toml` | **Sandboxed**; only declared, user-approved capabilities | New |

WASM plugin design:
- Runtime: `wasmtime` with the component model; plugin API defined in a WIT world (`sfe:plugin`).
- Plugins can: add commands, context-menu items, columns (e.g. git status), previewers (return text/image), status-bar items, rename transforms.
- Capabilities in `plugin.toml` (e.g. `read-selection`, `read-file-bytes`, `run-command:<name>`, `network:none`). The user approves them on install. No ambient filesystem or network access; file bytes come only through host calls.
- Limits: fuel or epoch interruption (CPU), memory cap, call timeout. A misbehaving plugin is disabled, not crashed into the app.
- Runs on a worker thread, never on the UI thread.
- Same plugin works in GUI and TUI (UI contributions are declarative: labels, items, text/image results).
- Hot reload on file change during development (`sfe plugin dev <dir>`).
- Registry/store: later phase; v1 installs from a folder or URL with hash check.

Why WASM over Lua (mlua): sandboxing is built in and capability-based, and plugins can be written in Rust/Go/JS/C. The cost: harder for beginners than a Lua file. See Open questions.

### 6.8 Security

Inherited and kept: preview sandbox (bwrap + Landlock + seccomp, fail closed), trusted helper paths, no UI-thread I/O, polkit admin, signed updates, `unsafe_code = deny`, dropped web links never fetched.

Added:
1. CI: `cargo deny` (licences, bans, advisories) and `cargo audit` on every PR.
2. Fuzzing (`cargo-fuzz`) for every parser **we** add and for the plugin host's host-call boundary.
3. TUI filename sanitising (§6.4).
4. WASM capability sandbox (§6.7).
5. Public builds: `--no-default-features` (no UnRAR), updater compiled out for distro and Flatpak packages (the package manager updates).
6. Release artefacts signed (reuse Strata's Ed25519 flow) + SHA-256 sums.

### 6.9 Performance budgets (acceptance criteria)

Inherited (GUI): first batch < 100 ms; 100k-entry folder scrollable while loading; UI batch ≤ 16.7 ms; peak < 150 MiB at 100k.

New (TUI):
- start to first frame < 100 ms on a local folder (release build).
- 100k-entry folder: scrolling stays at ≥ 30 fps while loading.
- idle CPU ≈ 0 (no redraw without a change).
- peak memory < 100 MiB at 100k entries (no thumbnails).

Measured with Strata's performance fixtures plus a TUI harness; regressions > 10% fail CI's perf job (runs nightly, not per-PR, to avoid noise).

### 6.10 Stability and testing

- Upstream test suite + `--qa` scenarios must stay green on every merge.
- Controller tests in `strata-fs` cover both front ends.
- TUI: snapshot tests with Ratatui `TestBackend` + `insta`; key-sequence scenario tests.
- Hung-mount fixture (FUSE that blocks) proves no UI freeze in both front ends.
- Config: property tests that any TOML input either loads or falls back, never panics.
- Plugin host: tests for limits (infinite loop, memory bomb, bad capability).
- Distro matrix CI (§9) runs smoke tests in containers.

## 7. Upstream sync policy

- Remote `upstream` = lgse/strata. Merge upstream into our `main` every 2 weeks (or on each upstream release).
- Our changes live in `sfe-*` crates. Edits inside `strata-*`/`src/` are small and tagged `[upstream-candidate]`.
- Generic fixes go upstream as PRs following their `CONTRIBUTING.md` (issue first, Conventional Commits).
- If an upstream merge breaks the TUI, fix it before any other work.
- Keep `LICENSE` (MIT) and `THIRD_PARTY_LICENSES.md`; add our own copyright line; new name and branding (no Strata logo).

## 8. Phases

| Phase | Scope | Done when |
|---|---|---|
Order decided 2026-12-02: **GUI complaint fixes first, TUI after.** Every fix is built in the shared crates (`strata-fs` / `strata-prefs`) with its state GTK-free, so the TUI later gets it by wiring widgets, not by re-implementing.

| Phase | Scope | Done when |
|---|---|---|
| 0. Fork & spikes | Fork as SFE, rename (binary, app ID, config dir, branding), public builds `--no-default-features`, CI (deny/audit/tests/QA), upstream sync script; verify every **Has?** row in §10; spikes: Flatpak preview sandbox, TUI glibc floor, GTK pixel fonts | Fork builds and passes upstream tests + QA; spike notes written; §10 has no "Has?" left |
| 1. Shared prefs | Extract `strata-prefs` (preferences, keymap overrides, session state) out of `src/ui`; GUI behaviour unchanged | All upstream tests + QA green; `cargo deny` proves `strata-prefs` is GTK-free |
| 2. GUI complaint fixes | §10 "Add" rows, each with GTK-free state + GUI wiring: dual-pane, type-to-jump, tree view + Backspace, "Open terminal here", remote thumbnails off, verify-after-copy, pinned network + recents, session restore for panes, bulk rename, permissions dialog | Each fix has a unit test in the shared crate and a QA scenario in the GUI |
| 3. TUI browse (read-only) | `sfe-tui`: Miller columns, keymap/theme from `strata-prefs`, text preview, local-only fallback | Snapshot tests pass; §6.9 budgets met |
| 4. TUI parity | file ops + progress + undo, search, images, all phase-2 features, mouse, clipboard, cwd-file | Same controller tests pass for both; works in Kitty, foot, WezTerm, Alacritty, xterm |
| 5. Plugins | `sfe-plugin-host` (WASM only), WIT API, 3 sample plugins (git column, image-info previewer, rename transform) | Limits tests pass; plugin works in GUI and TUI |
| 6. Theme engine hooks + packaging | §6.6 hooks; Flatpak (Flathub), .deb, AppImage, TUI tarballs, signing | Test theme using every hook renders in both; §9 matrix green |
| 7. Themes | 8-bit, 1-bit, green-phosphor, more (original names/art) | User picks the set |

The detailed implementation plan (next step) covers **phases 0–2** step by step; later phases are outlined there and planned in detail when reached.

## 9. Distribution and support matrix

| Channel | Front end | Reach | Notes |
|---|---|---|---|
| **Flatpak (Flathub)** | GUI | Any distro with Flatpak | Primary GUI route to older distros. **Risk:** bubblewrap cannot nest inside Flatpak's sandbox; previews need `flatpak-spawn --sandbox` or a Landlock+seccomp-only mode. Phase 0 spike. Strata already detects a Flatpak sandbox at start |
| AUR, COPR, Nix | GUI + TUI | Arch, Fedora, NixOS | Inherited from Strata; renamed |
| `.deb` | GUI + TUI | Debian 13+, Ubuntu 24.04+ | Native floor = glibc 2.39 / GTK 4.12 |
| AppImage | GUI | Most glibc distros | Lower priority; bundles GTK; same sandbox question as Flatpak |
| TUI tarball (x86_64, aarch64) | TUI | Target glibc ≥ 2.31 (Debian 11 / Ubuntu 20.04) | Needs GLib/GIO runtime libs. Floor to be confirmed by phase-0 spike (built in an old-distro container) |

CI matrix: smoke-test install + launch (TUI: render one frame headless; GUI: `--qa` scenario under a headless Wayland compositor) in containers for Debian 11/12/13, Ubuntu 22.04/24.04, Fedora latest, Arch, openSUSE Tumbleweed, Alpine (TUI tarball expected to fail: musl, documented).

"All Linux versions" therefore means: **every distro with Flatpak for the GUI; every glibc distro from ~2021 for the TUI**, verified by CI, not promised blindly.

## 10. Complaint → feature map

Status key: **Has** = verified in Strata source/docs; **Has?** = README/summary only, verify in phase 0; **Add** = we build it; **Non-goal**.

| # | Complaint | Status | Plan |
|---|---|---|---|
| 1 | No split / dual pane | Add (verified absent) | Dual-pane view in shared state; GUI + TUI |
| 2 | Type-ahead find removed | Has? (Ctrl+F filter, Ctrl+K fuzzy) | Add "type to jump" as a setting, default on |
| 3 | No compact/tree view, no Backspace→parent | Has? (list/icons/columns; Alt+Up) | Add tree view; ship Backspace binding in default keymap |
| 4 | No "Open terminal here" | Has? (via custom action) | Ship as a built-in default action |
| 5 | Freeze on network shares / big copies | Has (no UI I/O, per-mount lanes) | Keep; hung-mount test in CI |
| 6 | Hang when share disconnects | Has (mount lanes) | Same test, disconnect case |
| 7 | Thumbnails hang on remote | Has? (bounded thumbnailer) | Setting `previews.remote_thumbnails = false` by default |
| 8 | Copy corruption on CIFS | Add | Optional verify-after-copy (BLAKE3), on by default for network targets |
| 9 | Slow big folders / transfers | Has (budgets) | Keep budgets; add TUI budgets |
| 10 | MTP unreliable | Non-goal (own stack) | Use GVfs `mtp`; clear error + retry UI |
| 11 | Tabs/panes not restored | Has (GUI tabs, verified) | Move session state into `strata-prefs` so the TUI restores too; extend to panes |
| 12 | Column resize bugs | Has? | Test GTK column view resize in QA |
| 13 | Too few features | n/a | Covered by plugins |
| 14 | Can't pin network drives / no recents | Has? | Pinned + recent locations incl. remote URIs |
| 15 | Cloud integration removed | Non-goal (native) | Works through GVfs/rclone mounts |
| 16 | Permission friction | Has (polkit admin) | Add simple permissions/ownership dialog |
| 17 | Weak bulk rename | Has? (rename templates in actions) | Built-in bulk rename with preview + undo |

## 11. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Upstream churn breaks our crates | Sync pain | `sfe-*` isolation, bi-weekly merges, upstream PRs |
| Flatpak blocks bubblewrap previews | No previews on main GUI channel | Phase-0 spike; Landlock+seccomp-only fallback or `flatpak-spawn --sandbox` |
| TUI glibc floor higher than hoped | Smaller reach | Build in old-distro container; document real floor |
| GLib loop + crossterm input interplay | Input lag | Spike at the start of phase 3; fallback: crossterm reader thread → `async-channel` → GLib |
| Extracting prefs from a 242k-line GTK UI touches many files | Rebase pain, regressions | Keep old paths re-exported (Strata's own pattern in `docs/workspace.md`); offer upstream early |
| GTK ignores pixel-font settings | Weaker retro look | Phase-0 spike; fallback: bundle font + CSS |
| WASM plugin API too hard for users | Few plugins | Good templates, `sfe plugin new`; reconsider Lua tier |
| Upstream refuses/doesn't need our PRs | Larger fork | Acceptable; isolation keeps cost bounded |

## 12. Left to the builder

- Exact crate versions (pin at phase-0 time; check crates.io).
- Internal module layout of `sfe-*` crates.
- Snapshot test tooling details.
- Exact default keymap for TUI (start from Strata's 10xer/Yazi-style keys).

## 13. Decisions (owner, 2026-12-02)

1. Approach A: fork Strata, one shared engine.
2. Name: **SFE, Smart File Explorer**.
3. Build order: **GUI complaint fixes first**, TUI after.
4. Plugins: **WASM only** (plus Strata's existing script actions).
5. Install: **Flatpak** is the main GUI route for older distros.
6. Themes: designed later (phase 7); only engine hooks now.

## 14. Calls made by the designer (check these)

1. One config store: Strata's preferences move to GTK-free `strata-prefs`; no second config system (§6.5).
2. Generic features go into `strata-fs`/`strata-prefs` as upstream candidates; only TUI, plugin host and theme hooks are `sfe-*` crates (§6.1).
3. TUI with no D-Bus session/GVfs runs local-only with a notice (§6.4).
4. Separate binaries `sfe` and `sfe-tui`, so the TUI never links GTK.
5. One-time import from `~/.config/strata/` (copy, never move).
6. Verify-after-copy on by default only for network targets.
7. Audience assumed public (not confirmed).

## Sources

- Strata repo and docs (read from source at `53fbf40`): https://github.com/lgse/strata
- Ratatui: https://github.com/ratatui/ratatui · ratatui-image: https://github.com/ratatui/ratatui-image
- gtk-rs: https://gtk-rs.org
- wasm-link (wasmtime limits example): https://docs.rs/crate/wasm-link/0.4.1
- Yazi crates (cd-on-exit pattern): https://docs.rs/yazi-fs
- Complaint sources: see research message of 2026-12-02 (GNOME bugzilla/Launchpad, KDE bugs 423082/492532/423187/501118/505069, Arch wiki MTP, COSMIC issues).
