# Research: a richer Settings -> Theme page for SFE

Date: 2026-12-07. Scope: gaps only (fonts, icon packs, extra palettes, effects, layered customisation, user demand). Nothing was downloaded or run; pages were read only.

"Verified" means I read the licence text or the repository's licence statement in this pass and the link is given. "Unverified" means I could not read it, or the page did not say. Where a fact comes from my own background knowledge and not from a page I read, it is marked "not checked".

## Summary

1. Users most often ask for coloured/labelled folders and files, background images or transparency, compact density, and shareable themes. Tracker evidence exists for each (section 1). I found no Reddit thread I could cite directly; r/unixporn evidence is weak and second-hand.
2. KDE closed "background image" as INTENTIONAL, citing readability. Treat backgrounds as opt-in and keep text contrast checks (section 1, section 7).
3. Fonts: all the good UI/mono candidates are SIL OFL 1.1 (Inter, IBM Plex, JetBrains Mono, Geist, Recursive, Iosevka, Monaspace, Lexend, Atkinson Hyperlegible Next, Noto). Pixel fonts: Departure Mono, Press Start 2P, Pixelify Sans, Silkscreen, VT323, Monocraft are OFL; Cozette is MIT; Spleen is BSD-2-Clause.
4. A user-chosen font file can be loaded at runtime with `pango_font_map_add_font_file()` (Pango 1.56+) or `FcConfigAppFontAddFile()` (fontconfig).
5. Icons: Lucide (ISC), Phosphor, Tabler, Iconoir, Fluent, Bootstrap, Heroicons (all MIT) and Material Symbols (Apache-2.0) are safe for an MIT app, including bundling.
6. **Remix Icon is no longer Apache-2.0.** Since 25 January 2026 it uses its own "Remix Icon License v1.0" with restrictions; Backstage and Debian-side contributors have already objected. Do not bundle it.
7. File-type sets: Catppuccin (MIT, already used), Material Icon Theme (MIT code; icon sourcing needs a closer look), Seti (MIT) are fine. **vscode-icons icons are CC BY-SA** and **Papirus is GPL-3.0**; both should be download-on-request only, never bundled.
8. GTK facts: `GskGLShader` and `gtk_snapshot_push_gl_shader` are deprecated since GTK 4.16 (replacement: `GtkGLArea`). GTK CSS has no `backdrop-filter` (not documented; my searches found no GTK issue for it). GTK 4.22 added `gtk-interface-reduced-motion` and `@media (prefers-reduced-motion)`.
9. A cheap particle/glitch design is feasible with one tick callback driving a small `GtkSnapshot` widget, capped frame rate, paused when unfocused or reduced-motion is on, and never placed over the scrolling file list (section 5).
10. WCAG: flashes must stay at or under 3 per second (SC 2.3.1, Level A); interaction-triggered motion must be switchable (SC 2.3.3, AAA); auto-moving content over 5 s needs a pause control (SC 2.2.2, Level A).
11. Layered customisation (presets -> accent -> per-component tokens -> raw CSS) matches how yazi flavors, Zed `theme_overrides`, VS Code `workbench.colorCustomizations` and libadwaita named colours work (section 6).
12. Zen palettes (Rose Pine, Kanagawa, Everforest, Nord, Zenbones, Gruvbox Material, Solarized, Oxocarbon, Mellow, Nightfox, Kanso) are all MIT-licensed upstream as far as I could read (Zenbones verified from its LICENSE file).
13. Licences I could not verify are listed at the end of the summary of section 7 and in "Unverified items".

---

## Owner's choices (2026-12-07)

- Fonts offered for download: all four groups. UI (Inter, IBM Plex Sans, Geist, Lexend, Atkinson Hyperlegible Next), monospace (JetBrains Mono, Iosevka, Monaspace, Recursive, IBM Plex Mono), pixel/retro (Departure Mono, Press Start 2P, Pixelify Sans, Silkscreen, VT323, Monocraft, Cozette, Spleen) and Noto including CJK. Any font file can also be loaded from disk.
- Interface icon packs beside Lucide: Phosphor, Tabler, Material Symbols, Iconoir, and user-supplied custom packs.
- File-type and folder icons beside Catppuccin: Material Icon Theme (after its icon sources are checked), Seti, Papirus (download on request only, GPL-3.0), any icon theme already installed, and user-supplied custom sets.
- Nothing is downloaded until the user picks it. Remix Icon, and bundling of GPL or CC BY-SA sets, are excluded.
- Build order: the layered Theme page first (presets, accent and quick tweaks, per-component colours, raw CSS, contrast check, export/import); fonts, icons and effects plug into it afterwards.
- These choices override AGENTS.md's "Lucide only for interface icons" rule for user-selected packs; Lucide stays the bundled default.

## 1. What users want from file-manager and desktop theming

Evidence is thin on volume: I could read individual issues, not vote counts. "Frequency" below is a rough judgement from how many separate trackers and forums raise it.

| Request | Evidence | Rough frequency |
|---|---|---|
| Folder colours | Nautilus issue "An option to change Folder colors" ([Nautilus #817](https://gitlab.gnome.org/GNOME/nautilus/-/issues/817); search snippet only, page itself blocked); Xfce bug 13470 cross-references it ([Xfce bug 13470](https://bugzilla.xfce.org/show_bug.cgi?id=13470)); a GNOME developer comment says coloured folders in the icon theme are "not happening" ([GNOME Discourse](https://discourse.gnome.org/t/accent-colors-in-nautilus-adwaita-icon-theme/22785), secondhand snippet); third-party Folder Color extension for Nemo/Nautilus ([Folder Color README](https://bazaar.launchpad.net/~costales/folder-color/trunk/view/head:/README)) | High, long-running, recurs in 4+ projects |
| Colour labels / tags on files and folders | Dolphin wishlist "Mac OSX like color tags" (June 2025), closed as a duplicate of the still-confirmed bug 37300 ([Dolphin bug 505997](https://bugs.kde.org/show_bug.cgi?id=505997)); Nautilus tags/colour tab ([Nautilus #1868](https://gitlab.gnome.org/GNOME/nautilus/-/issues/1868)); GNOME Discourse request ([thread](https://discourse.gnome.org/t/support-for-color-labels-in-nautilus/17429)) | High |
| Per-folder background / colour | Dolphin bug 208256 (per-folder image, closed as duplicate) and bug 148822 (background image, RESOLVED INTENTIONAL; a commenter argues it lowers contrast and readability) ([208256](https://bugs.kde.org/show_bug.cgi?id=208256), [148822](https://bugs.kde.org/show_bug.cgi?id=148822)); Linux Mint blueprint "Coloured & customizable background in Nemo for each folder" ([blueprint](https://blueprints.launchpad.net/linuxmint/+spec/nemo-coloured-background-per-folder)) | Medium, mostly rejected upstream |
| Background image, transparency, backdrop material | Files (Windows) shipped custom backgrounds with opacity in 3.4 and Acrylic/Mica Alt choices ([Neowin: Files 3.4](https://www.neowin.net/amp/files-34-is-out-with-custom-backgrounds-shortcut-remapping-listary-integration-and-more), [Files docs: custom themes](https://7787a12e.files-website-cml.pages.dev/docs/configuring/custom-themes)); KDE discussion ([Custom File Background Image](https://discuss.kde.org/t/custom-file-background-image/47406)) | Medium-high; a headline feature where shipped |
| Theme packs: import, export, double-click to apply | Files issue "Support for theme packs" ([Files #15297](https://www.GitHub.com/files-community/Files/issues/15297)); community theme repos for Files ([example](https://www.github.com/merwie/Custom-themes)); yazi flavors are a first-class shareable unit ([yazi flavors overview](https://yazi-rs.github.io/docs/flavors/overview), [yazi-rs/flavors](https://github.com/yazi-rs/flavors)) | Medium; strong in terminal/Windows ecosystems |
| Icon packs / custom icons | yazi custom icons in `theme.toml` and icon-colouring generators ([yazi FAQ](https://yazi-rs.github.io/docs/faq)); Papirus folder-colour tooling ([Papirus README](https://github.com/PapirusDevelopmentTeam/papirus-icon-theme)); Dolphin note that changing a folder icon is easier in recent versions (same bug 505997) | High |
| Density / compact rows, spacing | Thunar request for smaller minimum sizes and row spacing ([Xfce bug 5380](https://bugzilla.xfce.org/show_bug.cgi?id=5380)); Thunar forum workarounds via GTK CSS and hidden settings ([Thunar hidden settings](https://docs.xfce.org/xfce/thunar/hidden-settings)) | Medium; old but persistent |
| Transparency, blur, rounded corners (rice culture) | Guides say blur and rounded corners are normally the compositor's job ([ricing guide](https://draco.is-a.dev/guides/ricing-guide.html)); GTK blur support is being worked on via a Wayland protocol per a secondary forum post ([Lemmy thread](https://lemmy.world/post/49703453)) | Medium; mostly solved outside the app |
| Accent from wallpaper | Not found as a file-manager issue in this pass. libadwaita exposes system accent colours as `--accent-bg-color` ([libadwaita CSS variables](https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html)); SFE already has Matugen | Unknown (no direct evidence) |
| Fonts | Not found as a distinct tracker theme; user-level font settings are normally system-wide | Low-medium (inferred) |

Caveats and gaps:

- I could not read r/unixporn or r/linux threads directly. Search returned mirrors and guides only, none specific to file-manager theming. Treat Reddit demand as unproven.
- Nautilus #817 and the GNOME Discourse quote came through search snippets; the issue page returned HTTP 406 to my fetch tool.
- Thunar's tracker moved to GitLab; I found only old Bugzilla requests, not a current GitLab issue.
- Pattern: maintainers of mainstream managers often decline per-folder backgrounds (readability, maintenance) but accept colour/tag labels and icon choice. That supports shipping colour labels and density before backgrounds.

---

## 2. Free fonts

All entries below are free to bundle or download. For an MIT app, OFL 1.1 fonts may be bundled with the OFL text; do not sell the font by itself and respect Reserved Font Names if modified ([OFL summary in Nerd Fonts licence](https://raw.githubusercontent.com/ryanoasis/nerd-fonts/master/LICENSE)). "Not checked" = from my background knowledge, not a page read in this pass.

### 2.1 UI and monospace candidates

| Name | Licence (verified link) | Variable? | Scripts | Official source |
|---|---|---|---|---|
| Inter | OFL 1.1, (c) 2016 The Inter Project Authors ([LICENSE](https://raw.githubusercontent.com/rsms/inter/master/LICENSE.txt)) | Not checked in this pass (Inter publishes a variable build) | Latin, Greek, Cyrillic (not checked) | [github.com/rsms/inter](https://github.com/rsms/inter) |
| IBM Plex (Sans, Mono, Serif) | OFL 1.1 ([LICENSE](https://raw.githubusercontent.com/IBM/plex/master/LICENSE.txt)) | Static (not checked) | Latin, Cyrillic, Greek in most families; Plex Sans has extra CJK/Arabic/Hebrew/Thai/Devanagari families (not checked) | [github.com/IBM/plex](https://github.com/IBM/plex) |
| JetBrains Mono | OFL 1.1, (c) 2020 JetBrains Mono Project Authors ([OFL.txt](https://raw.githubusercontent.com/JetBrains/JetBrainsMono/master/OFL.txt)) | Variable build offered (not checked) | Latin, Cyrillic, Greek (not checked) | [github.com/JetBrains/JetBrainsMono](https://github.com/JetBrains/JetBrainsMono) |
| Atkinson Hyperlegible Next | OFL 1.1 per repo README ([repo](https://github.com/googlefonts/atkinson-hyperlegible-next)); repo is archived, v2.001 dated 2024-11-20 | Not stated on the page | Not stated on the page | [repo](https://github.com/googlefonts/atkinson-hyperlegible-next); Google Fonts hosting not checked |
| Geist and Geist Mono (Vercel) | OFL 1.1 ([repo README](https://github.com/vercel/geist-font)) | Yes (README tags variable fonts; Geist Pixel uses an `ELSH` axis) | Not stated on the page | [github.com/vercel/geist-font](https://github.com/vercel/geist-font); Geist Mono is on Google Fonts per README |
| Recursive | OFL 1.1 ([repo README](https://github.com/arrowtype/recursive)) | Yes (axes: Monospace, Casual, Weight, Slant, Cursive) | Not stated on the page | [github.com/arrowtype/recursive](https://github.com/arrowtype/recursive) |
| Iosevka | OFL 1.1 ([repo](https://github.com/be5invis/Iosevka)) | Static: 9 weights, 2 widths, 3 slopes per README | Latin, Greek, some Cyrillic, IPA; 248 languages mostly Latin | Prebuilt packages on GitHub Releases ([repo](https://github.com/be5invis/Iosevka)) |
| Monaspace (five families) | OFL 1.1 ([repo](https://github.com/githubnext/monaspace)) | Yes, one variable file per family (weight, italic, width) | >220 languages; Cyrillic/Greek/Vietnamese mentioned | [github.com/githubnext/monaspace](https://github.com/githubnext/monaspace) |
| Lexend | OFL 1.1 ([repo](https://github.com/googlefonts/lexend)) | Yes (weight axis Thin-Black, since March 2021) | Latin and Arabic per README | [repo](https://github.com/googlefonts/lexend) |
| Noto Sans / Noto Sans Mono and script families | OFL for fonts; Apache-2.0 for tooling ([notofonts](https://github.com/notofonts/notofonts.github.io)) | Build tries to produce variable TTFs; per-family availability varies | 150+ script repos; CJK is separate ([noto-cjk](https://github.com/notofonts/noto-cjk), licence not verified here) | [notofonts.github.io](https://notofonts.github.io/) |

Notes: Noto is the safe fallback for scripts nobody else covers (relevant to SFE's 13 languages, including Japanese, Korean, Chinese). CJK fonts are large; offer them as optional downloads, not bundled.

### 2.2 Pixel and retro fonts

| Name | Licence (verified link) | Format | Scripts | Source |
|---|---|---|---|---|
| Departure Mono | OFL (font), MIT (site), by Helena Zhang ([repo](https://github.com/rektdeckard/departure-mono)) | Not stated on the page | Not stated | [repo](https://github.com/rektdeckard/departure-mono) |
| Cozette | MIT ([repo](https://github.com/slavfox/Cozette)) | Bitmap (.bdf, .otb, .psf, .fnt) and vector .ttf; 6x13 px cell | Not stated | [repo](https://github.com/slavfox/Cozette) |
| Spleen | BSD 2-Clause ([repo](https://github.com/fcambus/spleen)) | Bitmap sizes 5x8 to 32x64; no OpenType for 5x8 | ASCII; Latin-1, Latin Extended-A, box drawing, braille, CP437 on larger sizes | [repo](https://github.com/fcambus/spleen) |
| Press Start 2P | OFL 1.1, (c) 2012 Press Start 2P Project Authors, Reserved Font Name ([OFL.txt](https://github.com/google/fonts/blob/main/ofl/pressstart2p/OFL.txt)) | TTF | Latin and Cyrillic/Greek (not checked) | Google Fonts |
| Pixelify Sans | OFL 1.1, (c) 2021 Pixelify Sans Project Authors ([OFL.txt](https://github.com/google/fonts/blob/main/ofl/pixelifysans/OFL.txt)) | Variable weight (not checked) | Latin, Cyrillic (not checked) | Google Fonts |
| Silkscreen | OFL 1.1 ([OFL.txt](https://github.com/google/fonts/blob/main/ofl/silkscreen/OFL.txt)) | TTF | Latin (not checked) | Google Fonts |
| VT323 | OFL 1.1 ([OFL.txt](https://github.com/google/fonts/blob/main/ofl/vt323/OFL.txt)) | TTF | Latin, Vietnamese (not checked) | Google Fonts |
| Monocraft | OFL 1.1 ([repo](https://github.com/IdreesInc/Monocraft)) | `.ttc` from Releases | Not stated | [repo](https://github.com/IdreesInc/Monocraft) |
| Geist Pixel | OFL 1.1 ([repo](https://github.com/vercel/geist-font)) | Variable (`ELSH` axis) | Not stated | [repo](https://github.com/vercel/geist-font) |
| Terminus, GNU Unifont | **Unverified** (my fetch of the Terminus repo failed; Unifont not fetched) | - | - | - |

Practical notes for "pixel" mode:

- Real bitmap fonts (Cozette, Spleen) only look right at their native pixel size. Pixel-style outline fonts (Press Start 2P, Silkscreen, Pixelify Sans) need hinting off and anti-alias off or they blur, which is the reason for the planned font hinting/antialias hooks.
- Pixel fonts usually have poor Latin Extended and no CJK. Always set a fallback chain (pixel font, then Noto/system) so file names in any script still render.
- Press Start 2P has a Reserved Font Name: do not ship a modified copy under the same name.

### 2.3 Loading a font from a user-chosen file at runtime

| API | Facts | Link |
|---|---|---|
| `pango_font_map_add_font_file(fontmap, filename, error)` | Since Pango 1.56. Loads a file with one or more fonts into the `PangoFontMap`; added fonts take precedence over existing fonts with the same name. Filename is in the platform encoding. The page does not say which backends support it. | [docs.gtk.org/Pango](https://docs.gtk.org/Pango/method.FontMap.add_font_file.html) |
| `FcConfigAppFontAddFile(config, file)` | Registers one font file in fontconfig's application font set; `NULL` config means the current configuration. Returns FcFalse if no fonts were found. | [fontconfig docs](https://www.freedesktop.org/software/fontconfig/fontconfig-devel/fcconfigappfontaddfile.html) |
| `PangoFc` variant of add_font_file | Page returned HTTP 404; not verified. | - |

Design notes (my reasoning, untested):

- Prefer `pango_font_map_add_font_file` on the font map GTK uses, then set the CSS `font-family`. Fall back to `FcConfigAppFontAddFile` plus a font-map update if the Pango call is unavailable or the runtime Pango is older than 1.56.
- Copy chosen files into `~/.config/sfe/fonts/` (or store the path) and re-add them at startup, since nothing persists across runs.
- After adding, force a style/layout refresh; verify live-change behaviour in a spike before promising "instant".
- Validate the file (extension, size cap, loads without error) and show the family name read from the file, not the filename.

---

## 3. Free icon packs

### 3a. Interface and symbol icons

| Set | Licence (verified link) | Count | SVG | Fit for SFE |
|---|---|---|---|---|
| Lucide | ISC, (c) 2026 Lucide Icons and Contributors; MIT for Feather-derived icons ([LICENSE](https://raw.githubusercontent.com/lucide-icons/lucide/main/LICENSE)) | Not checked | Yes | Already bundled; keep both notices |
| Phosphor Core | MIT, (c) 2023 Phosphor Icons ([LICENSE](https://raw.githubusercontent.com/phosphor-icons/core/main/LICENSE)) | Not verified | Yes (not checked) | Good; six weights suit a "weight" setting |
| Tabler Icons | MIT, (c) 2020-2026 Paweł Kuna ([LICENSE](https://raw.githubusercontent.com/tabler/tabler-icons/main/LICENSE)) | Not verified | Yes (not checked) | Good; large set |
| Material Symbols | Apache-2.0 ([google/material-design-icons](https://github.com/google/material-design-icons)) | Not verified | SVGs under `symbols`; variable fonts with axes Fill, Weight (100-700), Grade, Optical Size | Fine; attribution appreciated but not required per README. Third-party logos not included |
| Remix Icon | **Remix Icon License v1.0** (January 2026), not Apache-2.0 ([License file](https://raw.githubusercontent.com/Remix-Design/RemixIcon/master/License)) | 3200+ per [README](https://github.com/Remix-Design/RemixIcon) | Yes | **Do not bundle** (see below) |
| Iconoir | MIT, (c) 2021 Luca Burgio ([LICENSE](https://raw.githubusercontent.com/iconoir-icons/iconoir/main/LICENSE)) | Not verified | Yes (not checked) | Good |
| Fluent UI System Icons | MIT, Microsoft 2020 ([LICENSE](https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/LICENSE)) | Not verified | Yes (not checked) | Licence fine; style is Microsoft-branded, check design fit |
| Bootstrap Icons | MIT, (c) 2019-2024 The Bootstrap Authors ([LICENSE](https://raw.githubusercontent.com/twbs/icons/main/LICENSE)) | Not verified | Yes (not checked) | Good, but fewer file-manager icons |
| Heroicons | MIT, Tailwind Labs ([LICENSE](https://raw.githubusercontent.com/tailwindlabs/heroicons/master/LICENSE)) | Not verified | Yes (not checked) | Small set; gaps likely |

**Remix Icon licence change.** The repository README says: "Effective January 2026, we have updated our license agreement" ([README](https://github.com/Remix-Design/RemixIcon)). The notice in [issue #1069](https://github.com/Remix-Design/RemixIcon/issues/1069) says it moved from Apache-2.0 plus extra terms to "Remix Icon License v1.0" (posted 2026-01-25). Terms I read in the [licence file](https://raw.githubusercontent.com/Remix-Design/RemixIcon/master/License):

- Commercial and non-commercial use is allowed; attribution is appreciated, not required (2.1, 2.4).
- You may not sell or distribute the icons as their own product, icon pack or icon font (3.1), or use them to build a competing library (3.2), or as a logo or trademark (3.3).
- Combining with MIT/BSD/Apache projects does not lift those restrictions (9). Rights end on breach (10).
- Reactions in the issue: Backstage said it conflicts with CNCF's approved-licence policy and stayed on 4.8.0; a Debian-side contributor said it is not DFSG-free; owncloud/client began replacing it with Font Awesome (all in [issue #1069](https://github.com/Remix-Design/RemixIcon/issues/1069)).
- Effect for SFE: a bundled copy inside an MIT-licensed repo is a redistribution of icons under extra restrictions, and distro packagers may strip it. A download-on-request flow (user-initiated, files fetched from upstream) reduces the redistribution problem but still needs the user to accept the terms. Recommended: skip Remix.

### 3b. File-type and folder icon sets

| Set | Licence (verified link) | SVG | Notes |
|---|---|---|---|
| Catppuccin VSCode Icons | MIT, (c) 2023 Catppuccin and thang-nm ([LICENSE](https://raw.githubusercontent.com/catppuccin/vscode-icons/main/LICENSE)); README says MIT, Catppuccin Org ([repo](https://github.com/catppuccin/vscode-icons)) | Yes; four flavours (Latte, Frappe, Macchiato, Mocha) | Already bundled; "monochrome" option exists upstream |
| Material Icon Theme (VS Code) | Code MIT, (c) 2025 Material Extensions ([LICENSE](https://raw.githubusercontent.com/material-extensions/vscode-material-icon-theme/main/LICENSE)). README names two icon sources: Pictogrammers MDI and Material Symbols, and states no separate icon licence ([repo](https://github.com/material-extensions/vscode-material-icon-theme)) | Yes | **Icon licence status unverified**: some file-type icons depict third-party brands. Check each icon source's licence before bundling; download-on-demand is the safer route |
| vscode-icons | Code MIT ([LICENSE](https://raw.githubusercontent.com/vscode-icons/vscode-icons/master/LICENSE)); **icons CC BY-SA**; branded icons under their own copyright ([README](https://github.com/vscode-icons/vscode-icons)) | Yes (not checked) | Share-alike plus attribution: flag. Download-on-demand only |
| Papirus | **GPL-3.0** ([LICENSE](https://raw.githubusercontent.com/PapirusDevelopmentTeam/papirus-icon-theme/master/LICENSE)) | Yes (not checked) | Freedesktop theme; installs to `/usr/share/icons` or `~/.local/share/icons` ([README](https://github.com/PapirusDevelopmentTeam/papirus-icon-theme)); supports folder colours via papirus-folders. Do not bundle in an MIT repo |
| Seti UI | MIT, (c) 2014 Jesse Weed ([LICENSE](https://raw.githubusercontent.com/jesseweed/seti-ui/master/LICENSE.md)) | Yes (not checked) | Small set; also included in Nerd Fonts |
| Nerd Fonts glyphs | Repo: OFL 1.1 for fonts, patched fonts, SVGs and glyph fonts; MIT for scripts; "other licenses also apply to some components" ([LICENSE](https://raw.githubusercontent.com/ryanoasis/nerd-fonts/master/LICENSE)). Sources include Font Awesome, Devicons, Octicons, Material Design Icons, Codicons, Seti-UI and more ([README](https://github.com/ryanoasis/nerd-fonts)) | Glyphs in fonts; SVGs also exist | Per-source licences differ; use the project's licence audit before shipping. Needs a Nerd Font installed on the user's system or loaded from file |
| Adwaita icon theme | **Unverified** (COPYING returned HTTP 406). Commonly cited as LGPL-3.0-or-later / CC BY-SA 3.0 (not checked) | Yes | Usually already on the user's machine, so no bundling needed |
| Freedesktop icon themes in general (Breeze, Tela, Numix, etc.) | Vary per theme; check each repo | Yes | Use the user's installed themes, do not redistribute |

### Does downloading at the user's request change the licence analysis?

My reading (not legal advice; confirm with counsel before shipping):

- **GPL-3.0 (Papirus).** The GPL covers distribution. If SFE does not include the icons in its repository or release artifacts and the user installs them (or SFE downloads them from the official source on request into the user's own directory), SFE is not distributing them. Even then, icons loaded as data files by a separate program are generally treated as separate works, but this is a legal judgement; keep them in a separate directory, do not copy icons into SFE's own assets, and show the licence in the download dialog.
- **CC BY-SA (vscode-icons).** Share-alike binds adaptations of the icons. Rendering them unchanged is lower risk than recolouring or merging them. SFE's own "tint with accent" feature could count as adaptation, so do that at render time only and never write modified files back or redistribute them. Show attribution.
- **Remix Icon.** Download on request avoids shipping the files, but the licence terms still apply to the user; still not worth it given the DFSG and policy objections.
- **Attribution-required sets in MIT/ISC/Apache.** Bundling is fine; keep notices in `THIRD_PARTY_LICENSES.md`, as the project already does for Lucide and Catppuccin.
- **Brand logos in icon themes.** Trademarks are separate from copyright; vscode-icons says branded icons keep their own copyright ([README](https://github.com/vscode-icons/vscode-icons)).

### Using a freedesktop icon theme (e.g. Papirus) through GtkIconTheme

- Themes are directories with an `index.theme`; search paths include `$HOME/.icons`, `$XDG_DATA_DIRS/icons` and `/usr/share/pixmaps`; `Inherits` chains to parents and `hicolor` is the final fallback ([Icon Theme Specification](http://specifications.freedesktop.org/icon-theme/latest/)). `~/.local/share/icons` is not named in the text I read; GTK normally also searches it (not checked).
- `gtk_icon_theme_add_search_path(theme, path)` appends a directory (listed under API 4.0; not deprecated on the page) ([docs](https://docs.gtk.org/gtk4/method.IconTheme.add_search_path.html)). Use it to expose a downloaded theme directory such as `~/.config/sfe/icon-themes/`.
- `gtk_icon_theme_set_theme_name()` cannot be called on the icon theme returned by `gtk_icon_theme_get_for_display()` ([docs](https://docs.gtk.org/gtk4/method.IconTheme.set_theme_name.html)). For the display theme, set `gtk-icon-theme-name` on `GtkSettings` ([Settings docs](https://docs.gtk.org/gtk4/class.Settings.html)). That changes the theme for the whole process, which also affects dialogs and icons SFE does not own. A private `GtkIconTheme::new()` with `set_theme_name` and explicit paintables for file-type icons is the safer way to apply a pack only to file entries (design suggestion, untested).
- Since SFE tints Lucide icons through `assets::primary_icon`, a downloaded theme should be exempt from tinting by default, otherwise colours break.

---

## 4. "Zen" colour palettes

SFE status was checked against `data/themes/catalog.toml` after this research: seven of these eleven are already bundled.

| Palette | Licence (verified link) | Variants | Palette source | SFE status |
|---|---|---|---|---|
| Rose Pine | MIT ([repo](https://github.com/rose-pine/rose-pine-theme)) | Main, Moon, Dawn (repo page did not confirm; check the site) | [rosepinetheme.com/palette](https://rosepinetheme.com/palette), [palette tool](https://github.com/rose-pine/palette) | Has Rosé Pine, Moon and Dawn |
| Kanagawa | MIT ([repo](https://github.com/rebelot/kanagawa.nvim)) | wave, dragon (dark), lotus (light) | `lua/kanagawa/colors.lua`, mapping in `themes.lua` | Has Kanagawa (wave) and Dragon; Lotus missing |
| Everforest | MIT ([repo](https://github.com/sainnhe/everforest)) | Dark and Light, each hard/medium/soft | `palette.md` in repo root | Has dark and light, hard/medium/soft |
| Nord | MIT, (c) 2016-present Sven Greb ([repo](https://github.com/nordtheme/nord)) | 16 colours (nord0-nord15); dark and bright | [nordtheme.com colours](https://www.nordtheme.com/docs/colors-and-palettes) | Has Nord and Nord Light |
| Zenbones / Zenwritten family | MIT, (c) 2022 Michael Chris Lopez ([LICENSE](https://raw.githubusercontent.com/zenbones-theme/zenbones.nvim/main/LICENSE)) | Light and dark via `background`; family includes zenwritten, neobones, rosebones, forestbones, nordbones, tokyobones, seoulbones, duckbones, zenburned, kanagawabones | `zenbones.json` and `lua/` in [repo](https://github.com/zenbones-theme/zenbones.nvim) (probable, not confirmed) | Missing |
| Gruvbox Material | MIT, sainnhe ([repo](https://github.com/sainnhe/gruvbox-material)) | Palettes material/mix/original; hard/medium/soft; dark/light (18 combos) | Location not stated; see repo `colors`/`autoload` | Has Dark and Light, medium only |
| Solarized | MIT ([repo](https://github.com/altercation/solarized)) | Dark and light; 16 colours with hex table | "The Values" table in the README | Has Dark and Light |
| Oxocarbon | MIT ([repo](https://github.com/nyoom-engineering/oxocarbon)) | Dark and light ports (varies) | Palette image in README; hex not given in text | Has Dark and Light |
| Mellow | MIT ([repo](https://github.com/mellow-theme/mellow.nvim)) | Single dark theme (as far as the README shows) | Palette is images only; hex values must be taken from source | Missing |
| Nightfox / Dawnfox family | MIT ([repo](https://github.com/EdenEast/nightfox.nvim)) | nightfox, dayfox, dawnfox, duskfox, nordfox, terafox, carbonfox | `require('nightfox.palette').load()`; docs in `usage.md` | Missing |
| Kanso | MIT ([repo](https://github.com/webhooked/kanso.nvim)) | zen, ink, mist (dark), pearl (light) | `lua/kanso/colors.lua` | Missing |

Licence note: these are MIT-licensed colour schemes. Colour values themselves are generally not copyrightable, but copying a repository's code or mapping tables requires the MIT notice; list the upstream in `THIRD_PARTY_LICENSES.md` anyway, and prefer re-deriving the nine tokens from the documented palette over copying theme code.

Mapping tip: SFE's nine tokens (background, surface, text, accent, danger, muted, highlight, border, dim_text) map neatly onto palettes that define base/surface/overlay/text/accent/red tiers (Rose Pine, Kanagawa, Everforest). Low-contrast "zen" palettes are exactly where the Contrast setting and a contrast check matter: WCAG asks for 4.5:1 for body text and 3:1 for large text ([SC 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)). A warning in the theme editor when `text`/`background` or `dim_text`/`background` fall below 4.5:1 would be cheap and useful.

---

## 5. Glitch and particle effects in GTK4

### 5.1 What GTK 4 offers

| Feature | Status | Source |
|---|---|---|
| CSS `transition-*` and `animation-*` properties | Listed in the CSS property table with no notes | [CSS properties](https://docs.gtk.org/gtk4/css-properties.html) |
| `@keyframes` | The properties page I read does not mention it. GTK source contains a CSS animation implementation (`gtkcssanimation.c`, GTK 4.20.3) and `@keyframes` parsing dates from 2012 commits | [GTK 4.20.3 source](https://sources.debian.org/src/gtk4/4.20.3%2Bds-2/gtk/gtkcssanimation.c), [2012 commit](https://mail.gnome.org/archives/commits-list/2012-October/msg01966.html). Test on target versions; official docs are silent |
| CSS `filter` | Listed (CSS Filter Effects Level 1). A 2021 doc commit says only `drop-shadow` was supported under `filter` at that time (secondary snippet) ([commit](https://lists.gnome.org/archives/commits-list/2021-February/msg02748.html)). `-gtk-icon-filter` takes a filter list | [CSS properties](https://docs.gtk.org/gtk4/css-properties.html). Verify supported functions on 4.2x |
| `box-shadow`, `opacity`, `background-blend-mode` | Listed; blend mode "only affects multiple backgrounds" | same page |
| `backdrop-filter` | Not in the property list. I found no GTK issue for it; a draft MR adds Wayland `ext-background-effect` plumbing per a secondary post | [Lemmy post](https://lemmy.world/post/49703453) (verify the MR on GNOME GitLab) |
| `gtk_widget_add_tick_callback` | Runs before each frame at the display rate or slower; does not itself redraw, so call `queue_draw`; removed when the widget is destroyed | [docs](https://docs.gtk.org/gtk4/method.Widget.add_tick_callback.html) |
| `GtkSnapshot` | `append_texture`, `append_color`, `append_linear_gradient`, `push_blur`, `push_opacity`, `push_repeat`, `push_clip`, `append_node` | [append_texture](https://docs.gtk.org/gtk4/method.Snapshot.append_texture.html), [push_blur](https://docs.gtk.org/gtk4/method.Snapshot.push_blur.html) |
| `GtkDrawingArea` | Cairo draw function, no input; for more control subclass `GtkWidget` and implement `snapshot` | [docs](https://docs.gtk.org/gtk4/class.DrawingArea.html) |
| `GskGLShader` / `gtk_snapshot_push_gl_shader` | **Deprecated since GTK 4.16**: "the new rendering infrastructure introduced in 4.14 did not support it"; use `GtkGLArea` for OpenGL | [GLShader](https://docs.gtk.org/gsk4/class.GLShader.html), [push_gl_shader](https://docs.gtk.org/gtk4/method.Snapshot.push_gl_shader.html) |
| `gtk-enable-animations` | `GtkSettings` property, default TRUE | [docs](https://docs.gtk.org/gtk4/property.Settings.gtk-enable-animations.html) |
| `gtk-interface-reduced-motion` | Since 4.22, marked unstable; paired with `GtkCssProvider:prefers-reduced-motion` and CSS `@media (prefers-reduced-motion: reduce)` | [Settings](https://docs.gtk.org/gtk4/property.Settings.gtk-interface-reduced-motion.html), [CssProvider](https://docs.gtk.org/gtk4/property.CssProvider.prefers-reduced-motion.html); GTK 4.22 released 2026-03-06 per [Phoronix](https://phoronix.com/news/gtk-4.22-released) |
| libadwaita `AdwTimedAnimation` | Time-based interpolation with duration, easing, repeat, alternate, reverse. `Adw.Animation:follow-enable-animations-setting` (since 1.3) skips the animation when animations are globally off | [TimedAnimation](https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/class.TimedAnimation.html) |
| `AdwSpringAnimation` | Not fetched. Not needed for effects | - |

Because `GskGLShader` is deprecated, shader-based glitch (chromatic aberration, scanline warp) is a dead end; build effects from snapshot nodes. `GtkGLArea` works but adds a GL context and is heavy for a decorative layer.

Whether SFE depends on libadwaita is not known from this research; if not, use `add_tick_callback` plus `gdk_frame_clock_get_frame_time` for timing and check both settings yourself.

### 5.2 Low-CPU design (proposal; untested)

**Particle layer**

- One custom widget (subclass of `GtkWidget` with `snapshot`) placed in a `GtkOverlay` underneath content or over the header only. Set `can-target=false` and `can-focus=false`; mark it hidden from accessibility.
- Pre-allocate N particles (e.g. 24-48). Per frame: update positions from a delta time, then in `snapshot` emit `append_color` rects (or one pre-rendered small `GdkTexture` via `append_texture` for soft dots). No allocation in the loop, no CSS changes.
- Drive from a single tick callback. Cap at about 30 fps by skipping ticks (compare `frame_time`), and call `queue_draw` only on the layer widget so the file list is not re-snapshotted.
- Stop the callback when the window is inactive, minimised, the layer is not mapped, or reduced motion applies. Use `remove_tick_callback`; callbacks otherwise run every frame.
- Keep it out of the hot path: do not put the layer over the list/grid, do not blur (`push_blur` is costly), and avoid per-frame CSS reloads, which restyle the widget tree. Offer "header only" and "static" options.

**Glitch effect**

- One-shot, short (150-300 ms) and rate-limited (for example at most one per second per trigger). Trigger on navigation, focus of a specific control, or hover of a chosen element; not on every hover in the list.
- Implement in the widget's `snapshot`: draw the child's render node two or three times with small x offsets and a colour tint, plus a few thin horizontal slices shifted. Use `push_opacity`/`push_clip` to bound the cost (the specific colour-matrix API is not checked here).
- CSS-only fallback: short `transition` on `opacity`/`transform`-free properties or a `@keyframes` rule toggled by a style class (test `@keyframes` first, see 5.1).
- Animate with a timed animation object or the same tick source, not with timers; end by removing the callback so there is no idle cost.

**Rules for the file list**

- Effects live in separate overlay/header widgets. Scrolling a list view should never invalidate those widgets.
- Disable all effects automatically while a large operation or heavy scroll is running if frame times exceed a budget (e.g. skip ticks when `frame_time` delta is over 24 ms).
- Provide an "Effects: off / subtle / full" setting with off as the default for new users.

### 5.3 Accessibility limits

| Rule | What it says | Link |
|---|---|---|
| WCAG 2.3.1 Three Flashes or Below Threshold (Level A) | Nothing may flash more than three times in any one second unless below the general and red flash thresholds. A general flash is a luminance swing of at least 10% of maximum where the darker state is below 0.80; the area threshold is about 341x256 px on a 1024x768 screen. Fine patterns such as checkerboards with squares under 0.1 degrees are exempt | [Understanding 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html) |
| WCAG 2.3.2 Three Flashes (AAA) | No more than three flashes per second at all, regardless of size | [Understanding 2.3.2](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes.html) |
| WCAG 2.3.3 Animation from Interactions (AAA) | Motion animation triggered by interaction can be disabled unless essential. Changes only in colour, blur or opacity are not counted as motion. Honouring `prefers-reduced-motion` is a sufficient technique | [Understanding 2.3.3](https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html) |
| WCAG 2.2.2 Pause, Stop, Hide (Level A) | Moving or blinking content that starts automatically, lasts over five seconds and is shown with other content needs a pause/stop/hide mechanism | [Understanding 2.2.2](https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html) |
| GTK reduced motion | `gtk-interface-reduced-motion` (4.22+) and `@media (prefers-reduced-motion: reduce)`; also `gtk-enable-animations` | see 5.1 |

Implications for SFE:

- A glitch is a flash risk. Cap luminance swing and frequency far below the limit: no more than one glitch event per second, no full-screen flash, no red-saturated flashes. Aim at the stricter AAA reading (three or fewer per second) as a hard ceiling.
- Particles are continuous auto-moving content. Keep them slow, low-contrast and small, and provide the pause control that SC 2.2.2 expects (a visible toggle in the Theme page and a keyboard-reachable command satisfies it).
- Effects must obey SFE's own Reduce motion setting, the GTK reduced-motion setting where available, and `gtk-enable-animations`. Any one of the three turns decorative effects off.
- Photosensitivity: the WCAG pages above are the main guidance. I did not locate a separate Epilepsy-specific standard in this pass (for example Harding/ITU-R BT.1702); not checked.

---

## 6. Per-component customisation patterns

| App | What it exposes | Layering and sharing |
|---|---|---|
| VS Code | `workbench.colorCustomizations`: a JSON map of colour keys to hex values with optional alpha. Keys are grouped by area (Activity Bar, Side Bar, Editor, Panel, Status Bar, Terminal). Some keys fall back to others (for example `terminal.border` to `panel.border`). Syntax colours are separate in `editor.tokenColorCustomizations` | User overrides sit on top of the active theme ([theme colour reference](https://code.visualstudio.com/api/references/theme-color)) |
| KDE | INI colour schemes with sets (View, Window, Button, Selection, Tooltip, Complementary, Header) and per-set roles (for example `BackgroundNormal`, `ForegroundNormal`); stored in `kdeglobals`; schemes are `.colors` files you can import. No formal key list found in this pass | [KDE theming docs](https://develop.kde.org/docs/plasma/#colors), [format examples](https://lxr.kde.org/source/frameworks/kcolorscheme/autotests/kcolorschemetest.colors) |
| libadwaita | A small set of named colours and CSS variables: accent (`--accent-bg-color`, `--accent-fg-color`, `--accent-color`), window, view, header bar, sidebar, card. Each background has a foreground partner; overriding the header bar or sidebar also needs the `*-backdrop-color` variable | [CSS variables](https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html) |
| Files (Windows) | Appearance settings: backdrop material (Mica Alt or Acrylic), background image with opacity and scaling; custom themes are files | [Files docs](https://7787a12e.files-website-cml.pages.dev/docs/configuring/custom-themes); theme packs requested in [#15297](https://www.GitHub.com/files-community/Files/issues/15297) |
| Obsidian Style Settings plugin | Theme/snippet authors declare settings in a `/* @settings */` YAML comment; the plugin renders a UI. Types: heading, class-toggle, class-select, variable-text, variable-number, variable-number-slider, variable-select, variable-color, variable-themed-color (separate light/dark), color-gradient | [plugin](https://github.com/mgmeyers/obsidian-style-settings) (GPL-3.0; pattern is reusable, code is not for an MIT repo) |
| Zed | Theme family JSON (`name`, `author`, `themes[]` with `appearance` and `style` keys, schema v0.2.0). User `theme_overrides` in `settings.json` are keyed by theme name. A theme builder exports JSON; local themes go in `~/.config/zed/themes` | [theme extensions](https://zed.dev/docs/extensions/themes), [themes](https://zed.dev/docs/themes) |
| yazi | A flavor is a directory (`flavor.toml`, `tmtheme.xml`, `README.md`, `preview.png`, `LICENSE`); the user's `theme.toml` is merged on top and "always takes precedence over the flavor" | [flavors](https://yazi-rs.github.io/docs/flavors/overview) |
| kitty | Theme files pulled in with `include`; user overrides must come after the include (page truncated; colour keys not read) | [kitty conf](https://sw.kovidgoyal.net/kitty/conf/) |
| Alacritty | Not researched | - |

### A simple-to-advanced layering for SFE

| Layer | What the user sees | Stored as | Example |
|---|---|---|---|
| 1. Preset | A theme gallery with search and light/dark filter | Theme id | "Kanagawa Wave" |
| 2. Quick tweaks | Accent colour (including from wallpaper), contrast, glow, density, corner radius, font family/size, icon pack | A small `[tweaks]` table layered over the preset | accent = "#7e9cd8", density = "compact" |
| 3. Per-component tokens | Colour overrides for named regions: sidebar, toolbar, list, selection, status bar, preview pane, dialogs. Each shows its inherited value and a reset button | `[overrides.sidebar]` etc., with fallback chain like VS Code | `sidebar.background = "#16161d"` |
| 4. Raw CSS | The existing user `style.css` | File | arbitrary GTK CSS |

Rules that keep it from overwhelming users:

- Each layer is optional and only shows the diff from the layer below; "Reset" removes just that layer.
- Per-component tokens fall back to the nine base tokens, so a theme defining nine colours stays complete, as in VS Code's inherited keys.
- Keep the token list short and named by role (not by widget class), like libadwaita and KDE.
- Show a live contrast warning next to text-on-background pairs.
- Advanced layers sit behind an "Advanced" disclosure; presets and accent stay visible.

### Export, import and share formats

- **SFE theme file (TOML):** extend the existing custom-theme TOML with optional sections (`[tweaks]`, `[overrides]`, `[font]`, `[icons]`, `[effects]`) and a `[meta]` block (name, author, licence, version, appearance, `min_sfe_version`). Unknown keys ignored, so older SFE builds still load the colours.
- **Theme bundle:** a directory or zip following the yazi flavor idea: `theme.toml`, optional `style.css`, `preview.png`, `LICENSE`. This also carries the licence of the palette, which matters for redistribution.
- **Import safety:** theme files must be data only. Raw CSS in an imported bundle should be shown and require confirmation, because CSS can hide UI elements or misleadingly restyle controls. Cap sizes. Never auto-download fonts or icons referenced by a theme; show a prompt with the licence.
- **Sharing:** a Git-hosted "sfe-themes" index file listing name, author, licence and URL would be enough; no server needed. Files' theme-pack request shows the demand for a double-click open flow ([#15297](https://www.GitHub.com/files-community/Files/issues/15297)).

---

## 7. Recommendations for SFE

Priority: Must / Should / Later. Risk is the main one.

| # | Priority | Feature | Reason | Main risk |
|---|---|---|---|---|
| 1 | Must | Accessibility guardrails for every effect: obey Reduce motion, `gtk-enable-animations`, and `gtk-interface-reduced-motion` (4.22+); flash ceiling; pause control | Required before any glitch or particle work; WCAG 2.3.1 and 2.2.2 | Accessibility; the 4.22 API is marked unstable |
| 2 | Must | Layered Theme page: presets, accent, quick tweaks, then Advanced (per-component tokens, raw CSS) | Matches yazi, Zed and VS Code patterns; avoids overwhelming users | Maintenance of the token list; keep it small |
| 3 | Must | Live contrast check on the theme editor and presets | "Zen" low-contrast palettes need a safety net (SC 1.4.3) | Low (cheap) |
| 4 | Must | Theme export/import as a TOML bundle with a `[meta]` licence field; imported CSS needs confirmation | Sharing is a repeatedly-requested feature; imported CSS is a safety issue | Security (imported CSS), maintenance |
| 5 | Must | Font: family and size, plus load a font file from disk via `pango_font_map_add_font_file` (fallback `FcConfigAppFontAddFile`) | Enables pixel fonts and user fonts without bundling | Pango 1.56 requirement; live refresh behaviour untested |
| 6 | Should | Bundle only a small curated font set (for example Inter, JetBrains Mono, Atkinson Hyperlegible Next, plus one or two pixel fonts), all OFL, with notices; everything else on download or file pick | Keeps package size small; all verified OFL or MIT | Size; Reserved Font Names (Press Start 2P) |
| 7 | Should | Add the missing zen palettes: Zenbones/Zenwritten, Kanso (zen, ink, mist, pearl), the Nightfox family, Mellow and Kanagawa Lotus (Rosé Pine, Kanagawa, Everforest, Nord, Gruvbox Material, Solarized and Oxocarbon are already bundled) | All MIT upstream; cheap data-only addition | Duplicates with the existing 96; translations of theme names if localised (13 languages) |
| 8 | Should | Density and corner-radius settings | Recurring request (Thunar bug 5380); low cost | Layout regressions; do not add layout tests per project rules |
| 9 | Should | Folder and file colour labels (accent-tinted, not icon swaps) | Most-requested item; Nautilus and Dolphin trackers both show it unmet | Storage (xattr vs database) and sync across tools |
| 10 | Should | Optional icon-pack download for file-type icons: Material Icon Theme (after checking icon sources) and a user-installed freedesktop theme via search path | Users want icon packs; keeps legal risk off the repo | Licence (see 3b); tint pipeline must skip downloaded packs |
| 11 | Should | Subtle particle layer on header only, glitch on navigation, both default Off | Delivers the "effects" hook within the 5.2 budget | Performance, accessibility (flash/auto-motion) |
| 12 | Later | Background image with opacity and a required readability scrim | Files ships it; KDE refused it for readability reasons | Contrast failures; image memory; keep opt-in |
| 13 | Later | Per-folder themes or per-folder colour | Requested, mostly declined upstream | Storage, UI complexity, conflicts with presets |
| 14 | Later | Backdrop blur/transparency | GTK has no `backdrop-filter`; depends on compositor and the Wayland protocol work | Compositor-specific; uncertain GTK support |
| 15 | Later | Shader-based glitch | `GskGLShader` deprecated since 4.16 | Dead end; use snapshot nodes |
| Avoid | - | Bundling Remix Icon, vscode-icons, Papirus | Custom restrictive licence, CC BY-SA, GPL-3.0 respectively | Licence incompatibility with an MIT distribution; redistribution risk |

### Unverified items

- Terminus and GNU Unifont licences (fetch failed or not attempted).
- Adwaita icon theme licence (COPYING returned HTTP 406).
- Noto CJK licence (repo not fetched).
- Material Icon Theme: separate licence for icons not stated; brand icons need checking.
- Variable-font status, script coverage and release dates for Inter, IBM Plex, JetBrains Mono, Press Start 2P, Pixelify Sans, Silkscreen, VT323, Atkinson Hyperlegible Next (not stated on pages read).
- Icon counts for every set except Remix Icon.
- `@keyframes` support in GTK 4.2x (no official docs read; source existence only).
- Which `filter()` functions GTK supports today.
- Nautilus #817 status (page not readable); Reddit demand.
- Libadwaita accent colour "since" version; KDE colour key list.

---

## Sources

Fonts
- Inter licence: https://raw.githubusercontent.com/rsms/inter/master/LICENSE.txt
- IBM Plex licence: https://raw.githubusercontent.com/IBM/plex/master/LICENSE.txt
- JetBrains Mono licence: https://raw.githubusercontent.com/JetBrains/JetBrainsMono/master/OFL.txt
- Atkinson Hyperlegible Next: https://github.com/googlefonts/atkinson-hyperlegible-next
- Geist: https://github.com/vercel/geist-font
- Recursive: https://github.com/arrowtype/recursive
- Iosevka: https://github.com/be5invis/Iosevka
- Monaspace: https://github.com/githubnext/monaspace
- Lexend: https://github.com/googlefonts/lexend
- Noto: https://github.com/notofonts/notofonts.github.io
- Departure Mono: https://github.com/rektdeckard/departure-mono
- Cozette: https://github.com/slavfox/Cozette
- Spleen: https://github.com/fcambus/spleen
- Monocraft: https://github.com/IdreesInc/Monocraft
- Press Start 2P OFL: https://github.com/google/fonts/blob/main/ofl/pressstart2p/OFL.txt
- Pixelify Sans OFL: https://github.com/google/fonts/blob/main/ofl/pixelifysans/OFL.txt
- Silkscreen OFL: https://github.com/google/fonts/blob/main/ofl/silkscreen/OFL.txt
- VT323 OFL: https://github.com/google/fonts/blob/main/ofl/vt323/OFL.txt
- Pango add_font_file: https://docs.gtk.org/Pango/method.FontMap.add_font_file.html
- FcConfigAppFontAddFile: https://www.freedesktop.org/software/fontconfig/fontconfig-devel/fcconfigappfontaddfile.html

Icons
- Lucide: https://raw.githubusercontent.com/lucide-icons/lucide/main/LICENSE
- Phosphor: https://raw.githubusercontent.com/phosphor-icons/core/main/LICENSE
- Tabler: https://raw.githubusercontent.com/tabler/tabler-icons/main/LICENSE
- Material Symbols: https://github.com/google/material-design-icons
- Remix Icon licence, README, issue: https://raw.githubusercontent.com/Remix-Design/RemixIcon/master/License, https://github.com/Remix-Design/RemixIcon, https://github.com/Remix-Design/RemixIcon/issues/1069
- Iconoir: https://raw.githubusercontent.com/iconoir-icons/iconoir/main/LICENSE
- Fluent UI System Icons: https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/LICENSE
- Bootstrap Icons: https://raw.githubusercontent.com/twbs/icons/main/LICENSE
- Heroicons: https://raw.githubusercontent.com/tailwindlabs/heroicons/master/LICENSE
- Catppuccin VSCode Icons: https://raw.githubusercontent.com/catppuccin/vscode-icons/main/LICENSE, https://github.com/catppuccin/vscode-icons
- Material Icon Theme: https://raw.githubusercontent.com/material-extensions/vscode-material-icon-theme/main/LICENSE, https://github.com/material-extensions/vscode-material-icon-theme
- vscode-icons: https://raw.githubusercontent.com/vscode-icons/vscode-icons/master/LICENSE, https://github.com/vscode-icons/vscode-icons
- Papirus: https://raw.githubusercontent.com/PapirusDevelopmentTeam/papirus-icon-theme/master/LICENSE, https://github.com/PapirusDevelopmentTeam/papirus-icon-theme
- Seti UI: https://raw.githubusercontent.com/jesseweed/seti-ui/master/LICENSE.md
- Nerd Fonts: https://raw.githubusercontent.com/ryanoasis/nerd-fonts/master/LICENSE, https://github.com/ryanoasis/nerd-fonts
- Icon Theme Specification: http://specifications.freedesktop.org/icon-theme/latest/
- GtkIconTheme add_search_path / set_theme_name: https://docs.gtk.org/gtk4/method.IconTheme.add_search_path.html, https://docs.gtk.org/gtk4/method.IconTheme.set_theme_name.html

Palettes
- Rose Pine: https://github.com/rose-pine/rose-pine-theme
- Kanagawa: https://github.com/rebelot/kanagawa.nvim
- Everforest: https://github.com/sainnhe/everforest
- Nord: https://github.com/nordtheme/nord
- Zenbones: https://github.com/zenbones-theme/zenbones.nvim, https://raw.githubusercontent.com/zenbones-theme/zenbones.nvim/main/LICENSE
- Gruvbox Material: https://github.com/sainnhe/gruvbox-material
- Solarized: https://github.com/altercation/solarized
- Oxocarbon: https://github.com/nyoom-engineering/oxocarbon
- Mellow: https://github.com/mellow-theme/mellow.nvim
- Nightfox: https://github.com/EdenEast/nightfox.nvim
- Kanso: https://github.com/webhooked/kanso.nvim

GTK, libadwaita, WCAG
- GTK CSS properties: https://docs.gtk.org/gtk4/css-properties.html
- GtkSnapshot: https://docs.gtk.org/gtk4/method.Snapshot.append_texture.html, https://docs.gtk.org/gtk4/method.Snapshot.push_blur.html, https://docs.gtk.org/gtk4/method.Snapshot.push_gl_shader.html
- GskGLShader: https://docs.gtk.org/gsk4/class.GLShader.html
- Tick callback: https://docs.gtk.org/gtk4/method.Widget.add_tick_callback.html
- GtkDrawingArea: https://docs.gtk.org/gtk4/class.DrawingArea.html
- GtkSettings: https://docs.gtk.org/gtk4/class.Settings.html, https://docs.gtk.org/gtk4/property.Settings.gtk-enable-animations.html, https://docs.gtk.org/gtk4/property.Settings.gtk-interface-reduced-motion.html
- GtkCssProvider prefers-reduced-motion: https://docs.gtk.org/gtk4/property.CssProvider.prefers-reduced-motion.html
- GTK 4.22 release: https://phoronix.com/news/gtk-4.22-released
- GTK animation source: https://sources.debian.org/src/gtk4/4.20.3%2Bds-2/gtk/gtkcssanimation.c
- libadwaita TimedAnimation: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/class.TimedAnimation.html
- libadwaita CSS variables: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html
- WCAG 2.3.1: https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html
- WCAG 2.3.2: https://www.w3.org/WAI/WCAG22/Understanding/three-flashes.html
- WCAG 2.3.3: https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html
- WCAG 2.2.2: https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html
- WCAG 1.4.3: https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html

User demand and patterns
- Nautilus issues: https://gitlab.gnome.org/GNOME/nautilus/-/issues/817, https://gitlab.gnome.org/GNOME/nautilus/-/issues/1868
- GNOME Discourse: https://discourse.gnome.org/t/support-for-color-labels-in-nautilus/17429, https://discourse.gnome.org/t/accent-colors-in-nautilus-adwaita-icon-theme/22785
- Dolphin bugs: https://bugs.kde.org/show_bug.cgi?id=505997, https://bugs.kde.org/show_bug.cgi?id=208256, https://bugs.kde.org/show_bug.cgi?id=148822
- KDE forum: https://discuss.kde.org/t/custom-file-background-image/47406
- Xfce/Thunar: https://bugzilla.xfce.org/show_bug.cgi?id=5380, https://bugzilla.xfce.org/show_bug.cgi?id=13470, https://docs.xfce.org/xfce/thunar/hidden-settings
- Nemo / Folder Color: https://blueprints.launchpad.net/linuxmint/+spec/nemo-coloured-background-per-folder, https://bazaar.launchpad.net/~costales/folder-color/trunk/view/head:/README
- Files: https://www.GitHub.com/files-community/Files/issues/15297, https://www.neowin.net/amp/files-34-is-out-with-custom-backgrounds-shortcut-remapping-listary-integration-and-more, https://7787a12e.files-website-cml.pages.dev/docs/configuring/custom-themes
- yazi: https://yazi-rs.github.io/docs/flavors/overview, https://yazi-rs.github.io/docs/faq, https://github.com/yazi-rs/flavors
- VS Code: https://code.visualstudio.com/api/references/theme-color
- KDE theming: https://develop.kde.org/docs/plasma/#colors, https://lxr.kde.org/source/frameworks/kcolorscheme/autotests/kcolorschemetest.colors
- Obsidian Style Settings: https://github.com/mgmeyers/obsidian-style-settings
- Zed: https://zed.dev/docs/extensions/themes, https://zed.dev/docs/themes
- kitty: https://sw.kovidgoyal.net/kitty/conf/
- Ricing guide and blur discussion: https://draco.is-a.dev/guides/ricing-guide.html, https://lemmy.world/post/49703453
