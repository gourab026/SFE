# File tags

Open an item's properties (Alt+Enter, or **Properties** in its menu) to tag it. Type a tag in the
**Tags** field and press Enter; the cross on a tag removes it.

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
