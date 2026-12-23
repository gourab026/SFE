#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Write data/icons/packs.toml: interface icon packs SFE can download on request.

Usage: scripts/icon_packs.py

Each pack maps Strata's interface icon names to the pack's own icons at a pinned
upstream revision. The script downloads every mapped icon once, over HTTPS, and records
its URL, size and SHA-256 so SFE can verify the download. An icon a pack does not map
keeps SFE's bundled Lucide icon.
"""

from __future__ import annotations

import hashlib
import sys
import urllib.parse
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ICON_DIR = REPO / "data/icons/scalable/actions"
CATALOG = REPO / "data/icons/packs.toml"
SIZE_LIMIT = 64 * 1024
# Icons GTK recolors itself or that carry SFE's own artwork are never replaced.
KEPT = {"caret", "check-on-primary", "settings-active"}

PACKS = [
    {
        "id": "tabler",
        "name": "Tabler",
        "license": "MIT",
        "source": "https://github.com/tabler/tabler-icons",
        "revision": "61253b1946364dd4bb187b423eb43ff5b52ed8fd",
        "url": "https://raw.githubusercontent.com/tabler/tabler-icons/{revision}/icons/outline/{icon}.svg",
        # Strata name -> the pack's name, or None to keep Lucide; unlisted names match.
        "renamed": {
            "arrow-down-wide-narrow": "sort-descending",
            "arrow-up-narrow-wide": "sort-ascending",
            "audio-lines": "waveform",
            "clipboard-paste": "clipboard-text",
            "code-xml": "code",
            "cog": "settings",
            "eject": "player-eject",
            "ellipsis": "dots",
            "file-archive": "file-zip",
            "file-terminal": "terminal-2",
            "file-type": "file-typography",
            "folder-archive": "archive",
            "folder-input": "folder-down",
            "folder-output": "folder-up",
            "funnel": "filter",
            "hard-drive": "server",
            "house": "home",
            "image": "photo",
            "info": "info-circle",
            "key-round": "key",
            "list-checks": "list-check",
            "monitor": "device-desktop",
            "music-2": "music",
            "package-open": "package-export",
            "package-plus": "package-import",
            "panel-right-close": "layout-sidebar-right-collapse",
            "pause": "player-pause",
            "play": "player-play",
            "send-horizontal": "send",
            "skip-back": "player-skip-back",
            "skip-forward": "player-skip-forward",
            "sliders-horizontal": "adjustments-horizontal",
            "smartphone": "device-mobile",
            "triangle-alert": "alert-triangle",
            "undo-2": "arrow-back-up",
            "unplug": "plug-connected-x",
            "volume-x": "volume-off",
            "wrap-text": "text-wrap",
        },
    },
    {
        "id": "phosphor",
        "name": "Phosphor",
        "license": "MIT",
        "source": "https://github.com/phosphor-icons/core",
        "revision": "2b75f3ad12b420c9504ef05df8d2564a28f8500e",
        "url": "https://raw.githubusercontent.com/phosphor-icons/core/{revision}/assets/regular/{icon}.svg",
        "renamed": {
            "arrow-down-wide-narrow": "sort-descending",
            "arrow-up-narrow-wide": "sort-ascending",
            "audio-lines": "waveform",
            "blocks": "puzzle-piece",
            "box": "cube",
            "chevron-down": "caret-down",
            "chevron-right": "caret-right",
            "circle-check": "check-circle",
            "circle-x": "x-circle",
            "clipboard-paste": "clipboard-text",
            "code-xml": "code",
            "cog": "gear",
            "columns-2": "square-split-horizontal",
            "copy-plus": None,
            "corner-down-left": "arrow-elbow-down-left",
            "corner-down-right": "arrow-elbow-down-right",
            "ellipsis": "dots-three",
            "external-link": "arrow-square-out",
            "eye-off": "eye-slash",
            "file-spreadsheet": "file-xls",
            "file-terminal": "terminal-window",
            "file-type": "text-aa",
            "folder-archive": "archive",
            "folder-input": "tray-arrow-down",
            "folder-output": "tray-arrow-up",
            "icons": "squares-four",
            "key-round": "key",
            "library": "books",
            "maximize": "arrows-out",
            "minimize": "arrows-in",
            "music-2": "music-notes",
            "package-open": "box-arrow-up",
            "package-plus": "box-arrow-down",
            "panel-right-close": None,
            "pin": "push-pin",
            "refresh": "arrow-clockwise",
            "route": "path",
            "scale": "scales",
            "search": "magnifying-glass",
            "send-horizontal": "paper-plane-right",
            "settings": "gear-six",
            "settings-2": "sliders",
            "shredder": None,
            "smartphone": "device-mobile",
            "triangle-alert": "warning",
            "undo-2": "arrow-u-up-left",
            "unplug": "plugs",
            "volume-2": "speaker-high",
            "volume-x": "speaker-x",
            "wrap-text": None,
        },
    },
    {
        "id": "iconoir",
        "name": "Iconoir",
        "license": "MIT",
        "source": "https://github.com/iconoir-icons/iconoir",
        "revision": "39834e3f193bc0cca2c36bebb6a650471977433d",
        "url": "https://raw.githubusercontent.com/iconoir-icons/iconoir/{revision}/icons/regular/{icon}.svg",
        "renamed": {
            "arrow-down-wide-narrow": "sort-down",
            "arrow-up-narrow-wide": "sort-up",
            "audio-lines": None,
            "blocks": "puzzle",
            "chevron-down": "nav-arrow-down",
            "chevron-right": "nav-arrow-right",
            "circle-check": "check-circle",
            "circle-x": "xmark-circle",
            "clipboard-paste": "paste-clipboard",
            "code-xml": "code-brackets",
            "cog": "settings",
            "columns": "view-columns-3",
            "columns-2": "view-columns-2",
            "copy-plus": None,
            "corner-down-left": None,
            "corner-down-right": None,
            "disc": "compact-disc",
            "ellipsis": "more-horiz",
            "external-link": "open-new-window",
            "eye-off": "eye-closed",
            "file-archive": "archive",
            "file-code": None,
            "file-plus": "page-plus",
            "file-spreadsheet": "table",
            "file-terminal": "terminal",
            "file-text": "page",
            "file-type": "text",
            "folder-archive": None,
            "folder-input": None,
            "folder-lock": None,
            "folder-open": None,
            "folder-output": None,
            "funnel": "filter",
            "house": "home",
            "icons": "view-grid",
            "image": "media-image",
            "info": "info-circle",
            "key-round": "key",
            "keyboard": None,
            "library": "book-stack",
            "list-checks": "task-list",
            "lock-open": None,
            "minimize": "collapse",
            "monitor": "computer",
            "music-2": "music-double-note",
            "package-open": None,
            "package-plus": None,
            "panel-right-close": "sidebar-collapse",
            "pencil": "edit-pencil",
            "route": None,
            "scale": None,
            "scissors": "scissor",
            "send-horizontal": "send",
            "settings-2": None,
            "shredder": None,
            "skip-back": "skip-prev",
            "skip-forward": "skip-next",
            "sliders-horizontal": None,
            "smartphone": "smartphone-device",
            "stethoscope": None,
            "triangle-alert": "warning-triangle",
            "undo-2": "undo",
            "unplug": None,
            "video": "media-video",
            "volume-2": "sound-high",
            "volume-x": "sound-off",
        },
    },
]


def strata_icons() -> list[str]:
    names = sorted(path.stem.removeprefix("strata-") for path in ICON_DIR.glob("strata-*.svg"))
    return [name for name in names if not name.endswith("-symbolic") and name not in KEPT]


def fetch(url: str) -> bytes:
    if not url.startswith("https://"):
        raise SystemExit(f"refusing a non-HTTPS URL: {url}")
    with urllib.request.urlopen(url, timeout=30) as response:
        body = response.read(SIZE_LIMIT + 1)
    if len(body) > SIZE_LIMIT:
        raise SystemExit(f"icon larger than {SIZE_LIMIT} bytes: {url}")
    return body


def toml_string(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def pack_entry(pack: dict, icons: list[str]) -> list[str]:
    lines = [
        "[[packs]]",
        f"id = {toml_string(pack['id'])}",
        f"name = {toml_string(pack['name'])}",
        f"license = {toml_string(pack['license'])}",
        f"source = {toml_string(pack['source'])}",
        f"revision = {toml_string(pack['revision'])}",
        "",
    ]
    for name in icons:
        icon = pack["renamed"].get(name, name)
        if icon is None:
            continue
        url = pack["url"].format(revision=pack["revision"], icon=urllib.parse.quote(icon))
        body = fetch(url)
        lines += [
            f"[packs.icons.{toml_string(name)}]",
            f"url = {toml_string(url)}",
            f"size = {len(body)}",
            f"sha256 = {toml_string(hashlib.sha256(body).hexdigest())}",
            "",
        ]
        print(f"{pack['id']}: {name} <- {icon}", file=sys.stderr)
    return lines


def main() -> None:
    icons = strata_icons()
    lines = [
        "# Generated by scripts/icon_packs.py; edit the mappings there, not this file.",
        "# Interface icon packs SFE downloads on request. Each icon is pinned by URL at the",
        "# pack's revision, size and SHA-256; icons a pack does not map keep Lucide.",
        "",
    ]
    for pack in PACKS:
        lines += pack_entry(pack, icons)
    CATALOG.write_text("\n".join(lines))


if __name__ == "__main__":
    main()
