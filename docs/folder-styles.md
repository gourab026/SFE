# Folder styles

Right-click a folder, or a selection, and choose **More → Customize…**. Every change shows at once, on all
the chosen items, and **Undo** takes back the last change to them. **Clear** removes the style.

| Tab | What it changes |
| --- | --- |
| **Color** | Main color, an optional second color to blend into (downward, sideways, diagonal or from the center), finish (matte, satin, glass, metal) and texture (stripes, dots, grid, checks, waves, wood). With several folders chosen, **A different color for each** spreads a rainbow, similar colors or light to dark over them. |
| **Symbol** | One of about 100 icons you can search, up to three letters, or your own picture. A symbol can be resized, moved, turned and given its own color. **Use Cover Inside** takes a picture named `cover`, `folder`, `poster`, `front`, `album` or `artwork` from each folder. A picture can sit on the folder or replace it. |
| **Shape** | Sixteen shapes, such as a binder, book, safe or record, and whether the folders inside use the style too. |
| **Styles** | Ready-made styles, styles you saved, and rules by folder name. |

Files can have a color and an icon or picture; the other options are for folders. Emoji are not offered; a folder that was given one earlier shows without a symbol.

## Which style a folder gets

1. Its own style.
2. A rule under **By folder name** that matches. `Invoices` matches that name in any letter case;
   `*-backup` matches any text before `-backup`. An exact name wins over a pattern.
3. The nearest folder above it that shares its style with the folders inside.

## Where styles are kept

Styles are in SFE's own `settings.toml`; nothing is written into your folders, and other file
managers do not see them. Moving, renaming, trashing and putting back a folder in SFE carries its
style along; see [Saved preferences](preferences.md#consumers-and-intentional-scopes).

SFE keeps a small PNG copy of each picture in `~/.local/share/sfe/folder-pictures/`, so the original
can move or be deleted. The copy is made by the same [sandboxed decoders](preview-sandbox.md) as
thumbnails. Copies nothing uses are removed the next time you choose a picture, once they are a day
old.

Undo lasts until SFE closes.

## Cost

A folder without a style is drawn as before. Styled folders are drawn once per style and size and
then reused from the icon cache shared with the other icons.
