# Settings controls: one premium button and icon system

> **Status:** Implemented

## 1. Requirements: what and why

The Settings window works, but its controls look assembled rather than designed. A review of every page on 2026-12-08 found:

- **Three button heights** for the same job: 26 px outline buttons (Download, Add, Install), 34 px filled buttons (Home directory, Reset) and 36 px borderless ones (New action…, Import…).
- **No primary button.** The button that starts something (Download, Install, New action…) looks the same as Reset or Refresh, so nothing tells the eye where to act.
- **Stretched controls.** Below a dialog width of 1250 px, which covers most laptop windows, rows stack and every dropdown, segmented control and button is stretched across the full 850 px row. They read as form fields, not controls.
- **Seven icon sizes** (12, 14, 15, 16, 18, 20 and 40 px) and **six corner radii** (5 to 14 px).
- **Harsh hover.** A hovered outline button turns its border to full text colour.
- **Duplicate rules.** `.settings-navigation` is defined twice in `src/style.css`, and the second block silently overrides the first.

The owner chose to **refine the terminal look**, not replace it. The Tide palette and framed buttons stay; the default interface face later changed from JetBrains Mono to Source Sans 3, with Source Code Pro for code. The premium feel comes from consistency, one clear primary action per row, calm states and precise icon sizes. The new button system applies to the shared button classes, so dialogs that use them (Cancel and Confirm, Retry, the colour chooser) match Settings.

Constraints:

- No measurable slowdown.
- Colours come only from `@strata_*` tokens, so all bundled, custom and Omarchy themes, light and dark, keep working.
- Icons come from the chosen interface icon pack, with geometry unchanged.
- No new user-facing strings.
- Tooltips stay on icon-only buttons only.

Out of scope: the browser window, context menus, page structure, settings wording, and new settings.

## 2. User experience

A user opens Settings. Every row has the same shape: title and description on the left, and the control on the right, centred vertically. Every button is 30 px tall with 6 px corners. Buttons come in four kinds:

| Kind | Used for | Look |
|---|---|---|
| Primary | The one action that starts something in its row: Download (text recognition models), Install, New action…, Restart now, Check now | Filled with the accent colour, text in a contrasting colour |
| Secondary | Everything else with a label: Reset, Import…, Refresh, Open folder, Add, Turn off type-to-search, Home directory | Faint fill and a hairline border, both derived from the text colour so they read in every theme |
| Danger | Removing something: the trash buttons, and confirmations that replace or remove files | Trash: a quiet 30 × 30 icon that shows a danger tint and border only on hover or focus. Labelled: danger outline |
| Quiet | Close and chip-remove buttons | No frame until hovered |

A row never has more than one primary button. Long lists of downloadable items (fonts, icon packs) keep **Download** secondary, because a column of filled buttons is loud and every row would compete. While a download runs, its button turns into a secondary **Cancel**, as it does today, and turns back into a primary **Download** if the download stops before finishing.

**States are the same for every kind:**

- Hover adds a light tint, about 10% of the kind's colour, and brings the border halfway to the accent.
- Pressing deepens the tint and shrinks the button to 98%.
- Keyboard focus shows a 2 px accent ring outside the button.
- Disabled buttons keep their own style at 45% opacity, so the layout never shifts.

**Narrow windows.** When the dialog is narrower than 1250 px, a row's control still moves under its text. It keeps its natural width and lines up with the text's left edge. Dropdowns are at least 220 px wide. Segmented controls are only as wide as their labels.

**Icons** use three sizes:

- 18 px in the navigation and at the start of rows;
- 16 px inside buttons and inline with text, 6 px before the label;
- 14 px for status marks inside text, such as requirement checks and the keycap remove cross.

The About logo stays at 40 px.

With animations turned off in the desktop, buttons still change colour on hover and press, but nothing scales or fades.

Nothing new can fail: this changes how controls look, not what they do.

## 3. Technical design and choices

### 3.1 One button block in `src/style.css`

The selector group that starts at `.action-dialog-cancel, .retry-button, .settings-action-button` (around line 1211) becomes the single definition of the system:

- `.settings-action-button` is the base and secondary style.
- The `.primary` modifier makes it primary. `.action-dialog-confirm` joins the primary selectors, and `.action-dialog-cancel` and `.retry-button` stay secondary.
- `.danger` and `.settings-action-icon-button` stay, and are normalized to 30 px.

The later per-page overrides of padding and height (for example `.settings-action-button { min-width: 0; padding: 0 8px; }` near line 7502) are deleted. The two `.settings-navigation` blocks merge into one, and the overridden properties go.

Choice: plain CSS values with a short comment naming the scale (30 px height, 6 px radius, 16 px icon), because the GTK baseline is 4.12 (`gtk4` feature `v4_12`), which has no CSS custom properties. Cost: changing the scale later means editing one block, not one token.

Transitions are limited to `background-color`, `border-color` and `color` at 120 ms, plus the existing press transform. No new `box-shadow` blur or `filter` goes on any button or row: the focus ring uses `outline`, which is drawn without blur.

### 3.2 A derived `@strata_on_accent` colour

A filled primary button needs text that reads on the accent colour, and no token provides it. `src/ui/theme/generated_css.rs` already writes nine `@define-color strata_*` lines from the theme. It gains a tenth, `strata_on_accent`: whichever of the theme's background or text colour has the higher WCAG contrast against its accent. In 28 of the 109 bundled themes, such as Solarized Light and Darcula, neither reaches 4.5:1. There, the one nearer the better pole, black or white, moves toward that pole until it reaches 4.5:1. The better pole always does, so every primary button meets WCAG AA. The cost is a slightly tinted black or white label in those themes instead of a pure theme colour.

It is computed in Rust when the theme CSS is generated, so bundled, custom and Omarchy themes get it with no change to theme files. Cost: one more generated line per theme change.

A second derived colour, `strata_control`, fills Settings fields, dropdowns and spin buttons. Light themes fill them with the page background, so they read as wells with a border instead of grey blocks; Solarized Light's grey fill held its text at about 2:1. Dark themes keep their muted colour, so they look as before. A theme counts as light when its background is lighter than its text.

### 3.3 Rust changes

These are class changes only, with no new widgets:

- **Primary class.** Add `primary` to the start buttons listed in section 2:
  - `RowActions` in `src/ui/settings/theme/downloads.rs` marks Download as primary only on a standalone row (text recognition). Font and icon-pack lists keep it secondary.
  - Download lists read as a table: 8 px row padding, a hairline between rows, and a status ("In use", "Installed") shown as a soft accent badge in place of the button.
  - Integration Install, `settings-actions-create-button` (New action…), Language Restart now, and Check now in `update_status.rs`.
- **Default directory row.** The Home directory chooser and Reset (`general.rs`) drop `form-control` and use `settings-action-button`. The chooser keeps its `settings-choice` class.
- **No stretching.** In `src/ui/settings/responsive.rs`, `apply_compact_content` sets stacked actions to `halign(Start)` instead of `Fill`. Stacked `settings-option` rows put a fixed-size control at the start, and button groups stop expanding their buttons. Controls that expand, such as entries and sliders, still fill their row. A CSS rule gives `.settings-option dropdown.form-control` a 220 px minimum width.
- **Icon sizes.** New `pub const` sizes in `src/assets.rs`, `STATUS_ICON_PX = 14` and `NAV_ICON_PX = 18`, beside the existing `CHROME_ICON_PX = 16`. Every `primary_icon` and `danger_icon` call under `src/ui/settings` uses one of them or the 40 px logo. That replaces the 12, 15 and 20 px calls. The integration logo tile keeps 20 px, because supplied artwork is drawn at that size and the fallback icon matches it.

Fewer distinct sizes also means fewer textures in the icon cache, which keys on name, colour and pixel size.

### 3.4 Performance

The change is CSS rules and class names on existing widgets. The rule count goes down, because duplicate blocks are removed. No layout property animates. No widget is added, and the `WrapRow` reflow logic is unchanged.

### 3.4 Readable text

Side by side with a GTK 3 file manager, SFE's text read thinner and smaller. GTK 4 draws text with grey antialiasing only, so the coloured subpixel look of GTK 3 is out of reach. Three causes are in SFE's control:

- **Size.** The default was a fixed 13 px, while desktops commonly use 11 pt, about 15 px. With no size chosen, SFE now uses the desktop's interface font size, read once at startup from `gtk-font-name` before SFE replaces it. A chosen size is stored as `interface_text_size`. The old `text_size` key is read once, where 13, the old default, reads as unset, and the next save drops it; so existing settings follow the desktop too. Ctrl+0 and the Appearance size button return to the desktop size, and choosing the desktop size stores nothing. Cost: a user who deliberately chose 13 px before this change follows the desktop until they choose a size again.
- **Hinting.** SFE forced GTK's automatic font rendering, which ignores the desktop's hinting. Monospace interface faces, such as JetBrains Mono, now use manual rendering, which follows the desktop's hinting and keeps whole-pixel advances. Proportional faces keep automatic rendering, because manual rendering squeezes their spacing.
- **Contrast.** Setting descriptions move a third of the way from the dim text colour toward the main text colour.

## 4. Acceptance and proof

Invariants:

- **INV-1** Every colour in the changed rules is an `@strata_*` token or a mix or alpha of one.
- **INV-2** A Settings row has at most one `.primary` button.
- **INV-3** No new or changed user-facing strings.
- **INV-4** No `box-shadow` with blur, `filter`, or transitions on size or spacing properties in the button block.
- **INV-5** No layout tests are added (repository rule). Layout is checked with screenshots.

| ID | Done when | How to check |
|---|---|---|
| AC-1 | All Settings buttons share one height and radius, and their kinds follow section 2 | Screenshots of every Settings page on a private Xvfb display at window widths 1200 and 1600, in SFE Tide and one light theme |
| AC-2 | Stacked rows never stretch controls | Same screenshots at 1200 px: General, Integrations and Keyboard |
| AC-3 | Only 14, 16, 18 and 40 px icon sizes in Settings, plus the 20 px logo tile | `grep -rnE '(primary\|danger)_icon\([^)]*, *(12\|15\|20)\)' src/ui/settings src/ui/settings.rs` prints nothing |
| AC-4 | `strata_on_accent` reaches at least 4.5:1 against the accent for every bundled theme, and is the theme's own background or text colour whenever one of them does | New unit test in `src/ui/theme` over the bundled catalog; `./scripts/test-headless.py ui::theme::` |
| AC-5 | Existing behaviour is unchanged | `./scripts/test-headless.py settings:: integrations i18n::` passes with a nonzero test count |
| AC-6 | Focus is visible on every button | Tab through General, Integrations and the duplicates dialog on Xvfb; each focused button shows the ring |
| AC-7 | Animations off removes motion | Run with `gtk-enable-animations=false` in a private `settings.ini`; pressing a button does not scale |
| AC-8 | INV-1 and INV-4 hold | Review the CSS diff: no hex colours, no blur shadows, no `filter`, no transitions on size properties |
| AC-9 | No slowdown | Compare scrolling the General page with the GTK inspector frame meter, before and after; no new dropped frames |
| AC-10 | Light themes fill Settings fields with the page background; dark themes keep the muted fill | Unit test over Solarized Light and SFE Tide; screenshots of General and Keyboard in Solarized Light |
| AC-11 | Unset text size follows the desktop font; the old 13 px default migrates to unset; font names convert at 96 DPI | `./scripts/test-headless.py preferences::` (text size tests) |

## 5. Open questions

- **Lower the 1250 px stacking breakpoint?** Most laptop windows stack today. Recommended: keep the breakpoint and only stop stretching, because the breakpoint also protects translated labels. Not blocking.
- **Primary in the theme library?** The theme cards' Apply is a whole-card click, not a button, so it stays as it is. Not blocking.
