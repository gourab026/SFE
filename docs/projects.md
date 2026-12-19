# Projects

A project keeps what belongs to one piece of work together: folders, files, apps
and links, with notes, saved tabs and actions. Everything is kept by reference.
Adding something never moves it, and deleting a project never deletes a file.

## Making one

- **Overview → New project…** starts empty, from the open tabs, or by copying a
  template folder under the project's name.
- **Overview → Save tabs as project…**, or the same entry in a folder's
  right-click menu, starts from the open tabs.
- Right-click files or folders → **Add to project**, or drop them on a project
  in the sidebar.

Projects are listed in the sidebar and on the Overview. Ctrl+K finds them by
name.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+Shift+P | Go to a project: pick one by name and show its page |
| Ctrl+Alt+P | New project |
| Ctrl+Alt+A | Add the selected files or folders to a project |
| Ctrl+Alt+S | Save the open tabs as a project |
| Ctrl+Alt+O | Open the project shown, or the one holding the folder shown; otherwise pick one |

They work in both keymaps, are listed under **Projects** in F1, and can be changed
in Settings → Keyboard.

## Opening one

Clicking a project shows its page. **Open project** opens a window of its own
with:

1. its saved tabs and split view, otherwise its folders as tabs, otherwise its page;
2. every app, link and file ticked **Opens with the project**;
3. a terminal in the first folder, if ticked;
4. every action ticked **Runs when the project opens**.

If the project's window is already open, it comes to the front and nothing is
started twice. A project window does not replace the tabs SFE restores at the
next start. Window positions are not restored.

## The page

- **Missing items** are marked. **Locate…** points the project at the new place,
  including saved tabs and rules below it.
- **Git status** comes from the Git integration, so it shows only when that is
  turned on in Settings → Integrations.
- **Notes** save themselves shortly after typing stops.
- **Recent files** looks through the project's folders on this computer, not on
  network shares.
- **Search in project…** searches only the project's folders.

## Automations

**Actions** are ordinary [custom actions](custom-actions.md). One that belongs to
a project is offered only inside that project's folders. **New command…** makes
one from a single Bash command; it runs in the project's first folder.

**Folder rules** look for files in one folder, such as new PDFs in Downloads, and
offer to move them to another. SFE checks when the page is shown and never moves
anything by itself: **Review…** lists the files, and the ones left ticked are
moved as a normal file operation that Undo reverts.

## Storage

Projects are saved in `$XDG_DATA_HOME/sfe/projects.json`. A file that is damaged
or was written by a newer version is left untouched, and saving reports an error.
Addresses that contain a user name and password are refused.
