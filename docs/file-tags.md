# File tags

Open an item's properties (Alt+Enter, or **Properties** in its menu) to tag it. Type a tag in the
**Tags** field and press Enter; the cross on a tag removes it.

## Colour tags

Right-click an item, or a selection, and choose **More → Colour tag**: Red, Orange, Yellow, Green, Blue,
Purple or Grey. A colour every chosen item already has shows a check and removes it; any other
colour is added to them all. Coloured items show small dots after their name in every view, in
shades that suit light and dark themes.

A colour tag is an ordinary tag named after the colour ("Red", any letter case; "Gray" counts as
Grey), kept beside typed tags, so Dolphin lists it too. SFE reads colours only for items on screen,
in the background and through each drive's own queue, so a slow drive shows no dots instead of
freezing the window. If a drive can't store tags, a short notice says how many items were missed.

### The Tags section

Once an item has a colour, the sidebar shows a **Tags** heading with one row per colour in use.
Click **Red** to see every red item SFE knows of, from any folder, at once. The list is one SFE
keeps in `~/.local/share/sfe/colour-tags.json`: an item joins when you colour it, or when SFE
shows it with a colour set in another app. Opening a colour checks each item again; one that
lost the colour or was deleted leaves the list, while items on an unplugged or unanswering drive
stay listed for later. Each colour lists at most 5,000 items. A colour's row goes away when
nothing has it, and the section hides when no colour is in use. Colour listings can't take new
files, pastes or drops.

## Where tags are stored

SFE stores tags where KDE's Dolphin does: the `user.xdg.tags` extended attribute, a comma-separated
UTF-8 list. Tags set in either file manager show in both, and copying or moving an item keeps them.

- Only regular files and folders take tags. Links, devices and pipes are refused, and SFE never
  follows a link to tag its target.
- A tag is trimmed, can't contain a comma or a line break, and has at most 64 characters. An item
  holds at most 32 tags. Removing the last tag removes the attribute.
- Some drives can't store extended attributes, such as FAT and exFAT USB sticks and some network
  shares. There the Tags field is disabled and says so.
- Tags are local: items reached through `sftp://` or other network addresses, and items in the
  Trash, have no Tags section.

The service is `strata_fs::services::file_tags`; its tests and the Properties section's test in
`src/ui/browser/properties/tags/tests.rs` cover reading, writing, refusals and the limits.

## Notes

Under the tags, **Note** holds up to 2,000 characters about the item. It is saved when you leave the
field or close the dialog, in the `user.xdg.comment` attribute, where Dolphin keeps its comments, so
both show the same note. The rules for drives and links above apply to notes too. Some file systems
have only a few kilobytes for all attributes of a file; a note that doesn't fit is refused, and the
earlier one stays.
