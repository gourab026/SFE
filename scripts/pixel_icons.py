#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Import the Pixelarticons that the pixel themes draw instead of Lucide.

Usage: scripts/pixel_icons.py <path-to-halfmage/pixelarticons-checkout>

Copies one upstream `svg/*.svg` file for every Strata interface icon it maps into
`data/icons/pixelarticons/` and refreshes their entries in `data/strata.gresource.xml`.
A Strata icon mapped to None has no counterpart and keeps Lucide in those themes.
"""

from __future__ import annotations

import re
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LUCIDE_DIR = REPO / "data/icons/scalable/actions"
ICON_DIR = REPO / "data/icons/pixelarticons"
GRESOURCE = REPO / "data/strata.gresource.xml"
PREFIX = "strata-px-"
SIZE_LIMIT = 64 * 1024
# Icons GTK looks up by name itself; a second icon-theme folder replaces them.
NAMED = ("minus-symbolic", "plus-symbolic")
NAMED_DIR = "icons/pixel-theme/scalable/actions"

# Strata name -> upstream name; unlisted names match.
RENAMED: dict[str, str | None] = {
    "app-window": "app-windows",
    "audio-lines": "audio-waveform",
    "baby": None,
    "bike": None,
    "bot": "robot",
    "building-2": "building",
    "caret": None,
    "check-on-primary": None,
    "chevron-down-symbolic": "chevron-down",
    "circle-check": "checkbox-on",
    "circle-x": "letter-x-circle",
    "clipboard-paste": "clipboard-note",
    "code-xml": "code",
    "cog": "settings-cog-2",
    "columns": "text-colums",
    "columns-2": "layout",
    "cookie": None,
    "copy-plus": "files",
    "disc": "save",
    "dumbbell": None,
    "eject": "arrow-bar-up",
    "ellipsis": "more-horizontal",
    "file-archive": "archive",
    "file-code": "braces-content",
    "file-plus": "file",
    "file-spreadsheet": "grid-3x3",
    "file-terminal": "terminal",
    "file-type": "text-start-t",
    "film": "clapperboard",
    "flask-conical": "test-tube",
    "folder-archive": "folder",
    "folder-input": "login",
    "folder-lock": "lock",
    "folder-open": "folder",
    "folder-output": "logout",
    "funnel": "filter",
    "gamepad-2": "gamepad",
    "gem": "diamond-gem",
    "graduation-cap": "teach",
    "grid-2x2": "grid-2x2-2",
    "hammer": None,
    "handshake": None,
    "hard-drive": "server",
    "headphones": "headphone",
    "house": "home",
    "icons": "grid-2x2-2",
    "info": "circle-info",
    "key-round": "key",
    "landmark": "university",
    "layers": None,
    "list": "bulletlist",
    "list-checks": "list-box",
    "lock-open": "unlock",
    "maximize": "square",
    "message-circle": "message",
    "minimize": "copy",
    "minus-symbolic": "minus",
    "mountain": None,
    "music-2": "music",
    "network": "algorithm",
    "newspaper": "article",
    "notebook-pen": "notebook",
    "package-open": "upload",
    "package-plus": "archive",
    "paintbrush": "brush",
    "palette": "colors-swatch",
    "panel-left-symbolic": "menu",
    "paw-print": None,
    "pen-tool": "pen-square",
    "pin": "bookmark",
    "plane": None,
    "plus-symbolic": "plus",
    "puzzle": None,
    "rocket": None,
    "route": "directions",
    "rows-2": "server",
    "scale": "sort-horizontal",
    "scan-attention-symbolic": None,
    "scan-clean-symbolic": None,
    "scan-problem-symbolic": None,
    "scan-running-symbolic": None,
    "scan-waiting-symbolic": None,
    "send-horizontal": "send",
    "sentrint": None,
    "settings": "settings-cog",
    "settings-active": None,
    "shredder": "eraser",
    "skip-back": "arrow-bar-left",
    "skip-forward": "arrow-bar-right",
    "sprout": None,
    "stethoscope": "tools",
    "tag": "label",
    "tag-dot": "label-solid",
    "triangle-alert": "warning-diamond",
    "undo-2": "undo",
    "unplug": "plug",
    "utensils": None,
    "wrench": "tools",
    "x": "close",
}


def mapped_icons() -> dict[str, str]:
    names = sorted(path.stem.removeprefix("strata-") for path in LUCIDE_DIR.glob("*.svg"))
    unknown = sorted(set(RENAMED) - set(names))
    if unknown:
        raise SystemExit(f"these names are not Strata icons: {', '.join(unknown)}")
    return {name: icon for name in names if (icon := RENAMED.get(name, name)) is not None}


def checked_source(upstream: Path, icon: str) -> Path:
    source = upstream / "svg" / f"{icon}.svg"
    text = source.read_text()
    if source.stat().st_size > SIZE_LIMIT or 'viewBox="0 0 24 24"' not in text:
        raise SystemExit(f"{source} is not a 24-unit icon")
    if re.search(r"<(script|image|use|foreignObject|style)\b", text):
        raise SystemExit(f"{source} has more than plain shapes")
    return source


def update_gresource(names: list[str]) -> None:
    text = GRESOURCE.read_text()
    text = re.sub(r"    <file[^>]*>icons/pixelarticons/[^<]+</file>\n", "", text)
    entries = "".join(f"    <file>icons/pixelarticons/{PREFIX}{name}.svg</file>\n" for name in names)
    entries += "".join(
        f'    <file alias="{NAMED_DIR}/strata-{name}.svg">'
        f"icons/pixelarticons/{PREFIX}{name}.svg</file>\n"
        for name in NAMED
    )
    # The icons belong to the first group; the second overrides GTK's own theme.
    marker = "  </gresource>\n"
    GRESOURCE.write_text(text.replace(marker, entries + marker, 1))


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    icons = {name: checked_source(Path(sys.argv[1]), icon) for name, icon in mapped_icons().items()}
    if ICON_DIR.exists():
        shutil.rmtree(ICON_DIR)
    ICON_DIR.mkdir(parents=True)
    for name, source in icons.items():
        shutil.copyfile(source, ICON_DIR / f"{PREFIX}{name}.svg")
    update_gresource(sorted(icons))
    print(f"{len(icons)} icons from {len(set(icons.values()))} drawings")
    return 0


if __name__ == "__main__":
    sys.exit(main())
