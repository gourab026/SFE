# Third-party notices

Strata includes or derives assets from the following projects.

## MathJax

- Projects: <https://github.com/mathjax/MathJax-src>, <https://github.com/mathjax/MathJax-fonts>
- Version: MathJax and MathJax TeX SVG font data 4.1.3
- Copyright: 2017–2026 The MathJax Consortium
- License: Apache License 2.0
- Included asset: `data/math-renderer.js` (bundled/minified base and AMS renderer with TeX SVG glyph data)
- Full license: [`data/licenses/MathJax-Apache-2.0.txt`](data/licenses/MathJax-Apache-2.0.txt)

The bundle adds Strata's bounded offline rendering entry point. Build inputs and
regeneration instructions are in [`packaging/math-renderer/`](packaging/math-renderer/README.md).

## JetBrains Mono

- Project: <https://github.com/JetBrains/JetBrainsMono>
- Version: 2.304
- Copyright: JetBrains s.r.o.
- License: SIL Open Font License 1.1
- Included asset: `data/fonts/JetBrainsMono[wght].ttf`
- Full license: [`data/licenses/JetBrainsMono-OFL-1.1.txt`](data/licenses/JetBrainsMono-OFL-1.1.txt)

The font is distributed unmodified. Strata materializes the embedded font in its private cache at runtime so it is available without changing the user's system font installation.

## Red Hat Text and Red Hat Display

- Project: <https://github.com/RedHatOfficial/RedHatFont>
- Revision: 6bb1048a6402b0076ea04f42951ec66263cd1437 (2026-04-28)
- Copyright: The Red Hat Project Authors
- License: SIL Open Font License 1.1
- Included assets: `data/fonts/RedHatText[wght].ttf`, `data/fonts/RedHatDisplay[wght].ttf` (upstream `RedHatText-VF.ttf`, `RedHatDisplay-VF.ttf`)
- Full license: [`data/licenses/RedHatFont-OFL-1.1.txt`](data/licenses/RedHatFont-OFL-1.1.txt)

The fonts are distributed unmodified and materialized in SFE's private cache at runtime, like JetBrains Mono.

## Source Sans 3

- Project: <https://github.com/adobe-fonts/source-sans>
- Revision: 272b22b02e097e8eff1372111f88b5ab6063499f, as built by <https://github.com/google/fonts> at 914ec116571b1162d886aa402e715552221f0b77
- Copyright: Adobe
- License: SIL Open Font License 1.1
- Included asset: `data/fonts/SourceSans3[wght].ttf`
- Full license: [`data/licenses/SourceSans3-OFL-1.1.txt`](data/licenses/SourceSans3-OFL-1.1.txt)

The font is distributed unmodified and materialized in SFE's private cache at runtime, like JetBrains Mono.

## Source Code Pro

- Project: <https://github.com/adobe-fonts/source-code-pro>
- Revision: 803b7e23ec97ae58b6232ea76519a76d428ba268, as built by <https://github.com/google/fonts> at bd62bd8b4715f007af6905b0c9fd030f8410b289
- Copyright: Adobe Systems Incorporated
- License: SIL Open Font License 1.1
- Included asset: `data/fonts/SourceCodePro[wght].ttf`
- Full license: [`data/licenses/SourceCodePro-OFL-1.1.txt`](data/licenses/SourceCodePro-OFL-1.1.txt)

The font is distributed unmodified and materialized in SFE's private cache at runtime, like JetBrains Mono.

## Cozette

- Project: <https://github.com/slavfox/Cozette>
- Version: 1.30.0
- Copyright: 2020 Ines
- License: MIT
- Included asset: `data/fonts/CozetteVector.ttf`, the font of the 8-bit themes
- Full license: [`data/licenses/Cozette-MIT.txt`](data/licenses/Cozette-MIT.txt)

The font is distributed unmodified and materialized in SFE's private cache at runtime, like JetBrains Mono.

## Lucide

- Project: <https://github.com/lucide-icons/lucide>
- Version: 1.35.0
- Copyright: Lucide Contributors and Feather Icons contributors
- License: ISC
- Included assets: curated and namespaced SVG icons under `data/icons/scalable/actions/`
- Full license: [`data/licenses/Lucide-ISC.txt`](data/licenses/Lucide-ISC.txt)

The SVGs retain Lucide geometry. The table sort caret uses the Lucide triangle with a filled foreground, rotated by GTK for descending order. The `-symbolic` chevron-down, plus, and minus icons outline Lucide's 2px round strokes as filled paths, because older GTK releases recolor only the fill of symbolic icons. Their foreground color was changed from `currentColor` to GTK's symbolic foreground color so GTK can recolor them according to the active theme.

## Catppuccin VSCode Icons

- Project: <https://github.com/catppuccin/vscode-icons>
- Revision: `b6915da9f6889b683a110aa747de96c2820a537d` (v1.26.0)
- Copyright: 2023 Catppuccin, 2023 thang-nm
- License: MIT
- Included assets: file-type icons under `data/icons/catppuccin/strata-ctp-*.svg`, copied from the upstream `icons/css-variables/` set, and the filename and extension associations in `src/ui/browser/entry/catppuccin.rs`, both generated from upstream by `scripts/catppuccin_icons.py`
- Full license: [`data/licenses/Catppuccin-VSCode-Icons-MIT.txt`](data/licenses/Catppuccin-VSCode-Icons-MIT.txt)

The SVG geometry is unchanged. Each `var(--vscode-ctp-*)` color is resolved at render time to the Catppuccin Mocha or Latte palette depending on the active theme's background, and strokes are scaled with the same weight factor as the Lucide icons.

## Tabler Icons

- Project: <https://github.com/tabler/tabler-icons>
- Revision: `61253b1946364dd4bb187b423eb43ff5b52ed8fd`
- Copyright: 2020-2026 Paweł Kuna
- License: MIT
- Included assets: none in packages. `data/icons/packs.toml`, generated by `scripts/icon_packs.py`, pins the outline icons SFE downloads when the Tabler icon pack is chosen; `src/ui/theme/icon_pack/tabler-x.svg` is a test fixture
- Full license: [`data/licenses/Tabler-Icons-MIT.txt`](data/licenses/Tabler-Icons-MIT.txt)

Downloaded icons are unmodified; at render time `currentColor` becomes the accent and strokes are scaled like the Lucide icons.

## Phosphor Icons and Iconoir

| Pack | Project | Revision | Copyright | Licence |
| --- | --- | --- | --- | --- |
| Phosphor | <https://github.com/phosphor-icons/core> | `2b75f3ad12b420c9504ef05df8d2564a28f8500e` | 2023 Phosphor Icons | MIT, [`data/licenses/Phosphor-MIT.txt`](data/licenses/Phosphor-MIT.txt) |
| Iconoir | <https://github.com/iconoir-icons/iconoir> | `39834e3f193bc0cca2c36bebb6a650471977433d` | 2021 Luca Burgio | MIT, [`data/licenses/Iconoir-MIT.txt`](data/licenses/Iconoir-MIT.txt) |

No icons from either pack are in the source tree or packages. `data/icons/packs.toml` pins the regular-weight icons SFE downloads when one of these packs is chosen, and they are used unmodified apart from drawing `currentColor` in the accent.

## Pixelarticons

- Project: <https://github.com/halfmage/pixelarticons>
- Revision: `c9ecc2da61afde85dbe539025e3d931c6152ad75`
- Copyright: 2019 Gerrit Halfmann
- License: MIT
- Included assets: the icons of the pixel themes, `data/icons/pixelarticons/strata-px-*.svg`, copied and renamed from the free upstream `svg/` set by `scripts/pixel_icons.py`
- Full license: [`data/licenses/Pixelarticons-MIT.txt`](data/licenses/Pixelarticons-MIT.txt)

The SVG files are unchanged. At render time each drawing is read from its 24-unit grid and painted in the theme's color on whole screen pixels.

## IBM Carbon icons

- Project: <https://github.com/carbon-design-system/carbon>
- Version: `@carbon/icons` 11.94.0
- Copyright: IBM Corp.
- License: Apache License 2.0
- Included assets: `strata-scan-attention-symbolic.svg` (upstream `warning--alt--filled`), `strata-scan-clean-symbolic.svg` (`checkmark--filled`), `strata-scan-problem-symbolic.svg` (`warning--filled`), `strata-scan-running-symbolic.svg` (`in-progress`) and `strata-scan-waiting-symbolic.svg` (`circle-dash`) under `data/icons/scalable/actions/`
- Full license: [`data/licenses/Carbon-Icons-Apache-2.0.txt`](data/licenses/Carbon-Icons-Apache-2.0.txt)

The visible geometry is unchanged. The invisible inner paths were removed, and the foreground color was set to GTK's symbolic foreground color so GTK can recolor the icons according to the active theme.

## Sentrint logo

`data/icons/scalable/actions/strata-sentrint.svg` is the logo of the Sentrint service, taken from its website and used only to name that service. It is not covered by SFE's license.

## Tinted Theming schemes

- Project: <https://github.com/tinted-theming/schemes>
- Revision: `fdca32a0d14ec80ad83a78a9ccb85592ca6cb9e1`
- Copyright: Tinted Theming and the scheme authors identified by the upstream files
- License: MIT
- Derived asset: `data/themes/catalog.toml`
- Full license: [`data/licenses/Tinted-Theming-MIT.txt`](data/licenses/Tinted-Theming-MIT.txt)

The bundled catalog contains curated Base16 palettes derived from this project, with a few foreground values adjusted for readability (noted in the catalog), alongside Strata's original themes. The Base16 mapping to Strata's semantic UI tokens is documented in the catalog.

## Editor color schemes

Seven bundled palettes in `data/themes/catalog.toml` take their hex values from
these MIT-licensed Neovim color schemes. Where a comment color was too faint for
interface text, it was moved toward the text color; each case is noted in the catalog.

| Themes | Project | Revision | Copyright | License |
| --- | --- | --- | --- | --- |
| Zenbones Dark, Zenbones Light | <https://github.com/zenbones-theme/zenbones.nvim> | `8304d8df9b823ff11e103afa62f38c39f534abe6` | Michael Chris Lopez | [`Zenbones-MIT.txt`](data/licenses/Zenbones-MIT.txt) |
| Kanso Zen, Ink, Mist, Pearl | <https://github.com/webhooked/kanso.nvim> | `1afbbb449aa0254823dbe1932e3cbb51886ff9fe` | Webhooked | [`Kanso-MIT.txt`](data/licenses/Kanso-MIT.txt) |
| Nightfox, Dayfox, Terafox | <https://github.com/EdenEast/nightfox.nvim> | `4dacd3f0185a2227bdf3b6c0975a8f0bf87cac9a` | James Simpson | [`Nightfox-MIT.txt`](data/licenses/Nightfox-MIT.txt) |
| Mellow, Mellow Light | <https://github.com/mellow-theme/mellow.nvim> | `6273b7f0ddf6ac2b75021b3bc0bd8b3305cfeef1` | Rohit K Viswanath | [`Mellow-MIT.txt`](data/licenses/Mellow-MIT.txt) |
| Kanagawa Lotus | <https://github.com/rebelot/kanagawa.nvim> | `bb85e4bfc8d89b0e62c8fa53ccdd13d12e2f77b3` | Tommaso Laurenzi | [`Kanagawa-MIT.txt`](data/licenses/Kanagawa-MIT.txt) |

## GTK and GStreamer media-runtime patch kit

- Projects: <https://gitlab.gnome.org/GNOME/gtk> and <https://gitlab.freedesktop.org/gstreamer/gstreamer>
- Source versions: GTK 4.22.4 and gst-plugins-bad 1.28.6
- License of the patched source files: LGPL-2.0-or-later (GTK's project license is LGPL-2.1-or-later)
- Included material: source-context patches under `packaging/media-runtime/patches/`
- Full licenses: [GTK](packaging/media-runtime/licenses/GTK-COPYING) and [GStreamer](packaging/media-runtime/licenses/GSTREAMER-COPYING)

The experimental patch kit preserves upstream source notices and identifies pinned
source archives. It does not bundle toolkit binaries or alter Strata's release
artifacts. See its [build and redistribution requirements](packaging/media-runtime/README.md).

## AppImage runtime

- Project: <https://github.com/AppImage/type2-runtime>
- Version: release `20251108`, added unchanged to the front of SFE's AppImage only
- Copyright: probonopd
- License: MIT, with statically linked musl, libfuse (LGPL-2.1), squashfuse, zstd and zlib
- Full license and notices: [`packaging/appimage/RUNTIME-LICENSE`](packaging/appimage/RUNTIME-LICENSE), also shipped inside the AppImage

## UnRAR

- Project: <https://www.rarlab.com/rar_add.htm>
- Bundled source: UnRAR 7.01 (2024-05-12), statically linked by `unrar_sys` 0.5.8 only with the default-enabled `rar` Cargo feature
- Copyright: Alexander Roshal
- License: custom UnRAR license; **not** MIT or Apache-2.0
- Full license: [`data/licenses/UnRAR.txt`](data/licenses/UnRAR.txt), also shipped as `UnRAR.txt` in release archives

UnRAR permits RAR extraction but prohibits using its source to develop a
RAR-compatible archiver or recreate the proprietary RAR compression algorithm.
The wrapper crates' permissive metadata does not cover this native implementation.
The pinned crate archive has SHA-256
`8b77675b883cfbe6bf41e6b7a5cd6008e0a83ba497de3d96e41a064bbeead765`.
Strata does not modify its vendored source. Builds using `--no-default-features`
without `--features rar` exclude both wrapper crates and this native implementation.
The source distribution retains this notice for builds that enable RAR support.

## Rust dependencies

Rust dependency licenses are declared in each package's metadata and are validated in CI with `cargo-deny`. To review the current dependency graph locally, run:

```bash
cargo deny check licenses
```

### arrayref

The bundled icon renderer uses `arrayref` 0.3.9 through `resvg` / `tiny-skia`.
Its BSD-2-Clause license requires the following notice in binary distributions.
This document is included in release archives and installed license materials.

Source: <https://github.com/droundy/arrayref>

```text
Copyright (c) 2015 David Roundy <roundyd@physics.oregonstate.edu>
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the
   distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### kamadak-exif

RAW photo metadata uses `kamadak-exif` 0.6.2 under the BSD-2-Clause license.

Source: <https://github.com/kamadak/exif-rs>

```text
Copyright (c) 2016-2023 KAMADA Ken'ichi.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```

### mutate_once

`kamadak-exif` depends on `mutate_once` 0.1.2 under the BSD-2-Clause license.

Source: <https://github.com/kamadak/mutate_once-rs>

```text
Copyright (c) 2019 KAMADA Ken'ichi.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```
