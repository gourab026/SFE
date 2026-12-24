# SFE visual identity: Graphite and Copper

> **Status:** Superseded as the default look on 2026-12-07. The owner chose a terminal-style default instead: the bundled theme `sfe-tide` (navy `#101622`, teal accent `#83e6ce`, amber folder outlines, grey file outlines, framed header buttons), JetBrains Mono as the interface font (since replaced by Source Sans 3, with Source Code Pro for code and data; JetBrains Mono stays selectable), and theme-colored file icons. Graphite stays a bundled theme and everything below still describes it; the "never monospace" and "true black" rules no longer apply to the default.

Architecture, phases and install plan live in `docs/design/architecture.md`. This document covers only how SFE looks, moves and reads.

## 1. Requirements: what and why

SFE is a fork of Strata. Out of the box Strata looks like a developer tool: Tokyo Night blue, JetBrains Mono on every label, a bright blue focus frame around the whole window and an always-on bar of keyboard hints. The owner's top rule (P0) is that **nobody can tell the interface was built with AI**. The second rule is that functionality comes first: no visual change may slow the app down or remove a capability.

The owner's reference image sets the direction: true black, a short ladder of greys, one copper accent, heavy geometric sans type, and numbers shown as rings and bars instead of sentences. "Less text, more visual."

In scope: a default theme, interface typeface, motion rules, text reduction, and a list of interface tells to remove. Out of scope for now: new widgets (disk rings, size bars, big folder title), which are listed as later work in section 3.4, and the retro theme family (phase 7).

## 2. User experience

A user opens SFE for the first time. The window is black, not navy. File names are set in a calm sans; only code previews use a monospace face. The selected row is a copper-tinted bar with a thin copper ring, the one warm thing on screen. There is no hint bar at the bottom; pressing F1 shows every shortcut, and the status area shows only counts and progress.

Entering a folder slides the new column in from the right over 180 ms, so the user sees where they went. Moving the selection with arrow keys is instant: nothing animates on keyboard travel. Copy progress fills at a constant rate. If the desktop has animations turned off, SFE has none.

A user who prefers Strata's look picks any bundled theme in Settings; nothing is removed. Existing custom themes and `style.css` keep working.

Failure cases: if the bundled sans cannot load, text falls back to the system sans, never to monospace. If a custom theme fails to parse, Graphite stays applied (existing Strata behaviour).

## 3. Technical design and choices

### 3.1 Theme tokens (bundled theme `sfe-graphite`, the new default)

| Token | Value | Use | Contrast |
|---|---|---|---|
| background | `#000000` | window | |
| surface | `#1a1a1a` | panes, sidebar | |
| muted | `#292929` | hover, inactive chips | |
| border | `#3a3a3a` | pane dividers only | decorative |
| text | `#ececec` | names | 17.8:1 on bg |
| dim_text | `#9a9a9a` | sizes, dates | 6.2:1 on surface |
| accent | `#c8946a` | icons, focus line, links | 7.9:1 on bg, 6.6:1 on surface |
| highlight | `#75543d` | hover and secondary highlights (reference copper) | text 5.8:1 on it |
| danger | `#d0675c` | delete, errors | 4.8:1 on surface |

The reference copper `#75543d` fails as a text colour (2.6:1 on surface), so it is used only as a fill. The accent is a lighter tint of the same hue. Row selection is shared by every theme (`alpha(@strata_accent, 0.22)` plus an accent ring in `src/style.css`), so Graphite selection reads as tinted copper, not a solid bar; changing that rule would restyle all 96 themes. Choice cost: Lucide icons tinted with the accent read slightly warmer than in the reference.

### 3.2 Type

- **Red Hat Text** (OFL) for all interface text; **Red Hat Display** Bold for the few large headings (settings page titles, empty-folder state). Both are bundled like Strata bundles JetBrains Mono today (`src/assets.rs`, `src/ui/theme/font.rs` `DEFAULT_FAMILIES`).
- JetBrains Mono stays for code preview, the path entry and file sizes in columns.
- Why Red Hat: open licence, Linux heritage, geometric shapes close to the reference, and it is not one of the default families generated interfaces reach for. Cost: about 300 KB per weight in the binary; ship variable fonts to keep it to two files.
- Scale (px): 11 / 13 / 15 / 20 / 28. Body 13. No letter-spaced uppercase anywhere.

### 3.3 Motion

| Interaction | Duration | Easing | Properties |
|---|---|---|---|
| Enter folder (column appears) | 180 ms | ease-out-quart `cubic-bezier(.165,.84,.44,1)` | opacity, 12 px translate |
| Popover / menu open | 180 ms | ease-out-quart | opacity, scale .96 to 1 |
| Popover close | 120 ms | ease-out-quad | opacity |
| Hover colour | 120 ms | ease | background-color |
| Progress fill | live | linear | width |
| Keyboard selection move | 0 | none | none |

All motion is user-triggered. GTK's `gtk-enable-animations` setting turns every one off.

### 3.4 Later visual work (not this session)

Ordered by value: disk usage rings for devices in the sidebar; proportional size bars in list view; large folder title in Red Hat Display above the active column; copy progress as a copper pill. Each needs new widgets and its strings in all 13 languages.

### 3.5 Text reduction without i18n churn

Every new or changed string costs 13 catalog edits (AGENTS.md). So text is reduced by **hiding**, not rewording: the hint bar gets a preference (one new label, translated once), and existing strings are reused elsewhere.

## 4. Acceptance and proof

Invariants (the P0 list of tells we remove):

- **INV-1** Interface text uses a sans family; monospace appears only in code preview, path entry and size columns.
- **INV-2** No always-visible shortcut hint bar by default; F1 still opens the full reference.
- **INV-3** One accent hue. No gradients, glows, drop shadows on panes or coloured window frames.
- **INV-4** No uppercase letter-spaced labels, no emoji, no arrow glyphs appended to button text.
- **INV-5** Every animation answers a user action and is off when `gtk-enable-animations` is false; keyboard selection never animates.
- **INV-6** Every colour comes from an `@strata_*` token (repository rule), so all 95 other themes still work.

| ID | Done when | How to check |
|---|---|---|
| AC-1 | Fresh profile starts with `sfe-graphite` | Start with empty config dir; theme name in Settings → Theme |
| AC-2 | INV-1 holds | Manual screenshot review of browser, sidebar, settings, dialogs |
| AC-3 | INV-2 holds and F1 works | Fresh profile screenshot; press F1 |
| AC-4 | INV-3, INV-4 hold | Side-by-side screenshot against stock Strata, reviewed by the owner (AGENTS.md bans layout tests) |
| AC-5 | INV-5 holds | Toggle `gtk-enable-animations`; enter folder; observe |
| AC-6 | Other themes unaffected | Switch to Tokyo Night and a custom theme; existing theme tests pass via `./scripts/test-headless.py theme::` |
| AC-7 | P0 verdict | Owner shows the screenshot to someone who does not know its origin; they do not call it AI-made |

## 5. Open questions

1. Should the hint bar preference default to hidden only in SFE, or be offered upstream with default shown? Recommended: hidden in SFE, offered upstream as an option. Not blocking.
2. Keep JetBrains Mono for size columns, or use Red Hat Mono for a single family? Recommended: Red Hat Mono later, after a screenshot comparison. Not blocking.
