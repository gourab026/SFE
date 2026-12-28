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

Projects are listed on the Overview and in the sidebar, which starts with **All projects** and
shows the eight newest below it. Ctrl+K finds them by name. No list on these pages is longer than
eight rows; the arrows below it turn to the next ones.

**All projects** also shows, below a project's name, how many changes are not committed and how many
commits are not pushed. This is read on this computer; no server is asked.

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

## All projects

**All projects** in the sidebar, or **Show all** on the Overview, lists every project with its
stage, how much was done on each of the last 30 days, the next task, the last change and the
size. Above the list are up to four things worth a look, and the projects with the most files
changed in seven days. SFE looks into the projects one after another while the page is shown,
and measures one again after five minutes at the earliest.

## The page

A project's page has three tabs, and a **Git** tab when one of its folders is in a repository.

### Home

- **Stages** are the steps the project goes through, such as Idea, Build and Test. **Set
  stages…** names two to seven of them and gives each a color of its own if you like. Click a
  stage to move the project to it.
- **You left off** has the files changed last, the newest picture among them, the next task and
  **Open project**. There is no picture while thumbnails are turned off.
- **Worth a look** names at most three things: problems a security scan found, missing items,
  files waiting for a folder rule, and work in Git that was left uncommitted or unpushed for two
  days or more, which **Show** opens on the Git page. The rules are fixed and run on this computer, without AI. Dismissed advice
  comes back for a new scan, other items or files, or the next commit.
- **Numbers**: files changed this week and today, tasks done, the Git branch, and the size. One
  without anything to count is not shown.
- **Activity** is a calendar of the last five weeks, darker or brighter the more files and
  commits a day had. Point at a day to read it, and click it or press Enter to list its commits
  and files beside the calendar. A file is listed on the day it was last changed, and at most
  the 40 newest of a day are. Days before SFE first measured the project count only the files
  that have not changed since.
- **Checklist**, **Notes** and **Snippets**. Notes save themselves shortly after typing stops.

### Files

- **In this project** lists everything added. **Missing items** are marked. **Locate…** points
  the project at the new place, including saved tabs and rules below it.
- **What fills it** counts the project's files and folders, hidden ones included, and
  shows how much of it each of the largest file types takes on disk. Git history and folders that
  tools fill, such as `node_modules` and `target`, stand in a line of their own. A
  file reached twice counts once; links, other drives and network folders are left
  out. **At least** means that something could not be read, or that measuring took
  longer than 15 seconds. It is measured again when the project's folders change,
  or when the page is shown after five minutes.
- **Git repositories** the project's folders are in are listed there with their
  branch, changes, commits to push or pull as of the last fetch, and latest commits. SFE asks the
  system's `git` (2.31 or newer), never contacts a server, and turns off every
  command the repository's own settings name. The Git integration is not needed;
  it adds badges to files and folders.
- **Security scan** has the pushed code of a repository on GitHub checked by an online
  service. It is shown only when it is turned on in Settings; see
  [Security scans](security-scans.md).
- **Recent files** are the five files changed last, with date and time, in the project's
  folders on this computer, not on network shares.

**Search in project…** at the top searches only the project's folders, and **Add** adds folders,
files, apps and links. **More** has **Edit…**, **Set stages…** and **Delete…**.

### Git

Commits, pushes and pulls in the project's repositories. It uses the system's `git`, 2.31 or
newer, and shows the repository as it is at that moment, whatever a terminal did before.
Nothing is changed or sent without a click. Turn the tab off with **Settings → Files → Git in
projects**.

- **Changes** lists what is not committed. Tick files, blocks or single lines for the next
  commit, then write a summary. **Amend last commit** and **Undo** are offered only while no
  server has that commit. A tick is Git's own staging area, so `git status` shows the same.
- **Discard** moves the edited file to the Trash before the old version takes its place.
- **History** lists the commits with their branches, eight at a time. A commit shows its files
  and lines. **Restore this version…** brings one file back, also with the present one in the
  Trash. **Revert commit** adds a commit that undoes an older one. **File history** lists only
  the commits that changed a file; **More → History…** in the menu of a file in the project
  opens the same list.
- **The branch button** lists the branches here and on the server, to switch, create, rename or
  delete them. SFE asks first when commits would be on no other branch and no server. Files
  with changes that a switch would overwrite stop it.
- **Fetch**, **Pull** and **Push** are the only actions that contact a server, unless you turn
  on **Fetch when the project opens** under **Automations**. SFE never asks for
  a password; it uses the sign-in Git already has. Pull only moves forward: when both sides have
  new commits it says so and offers to merge. SFE never pushes with force.
- **A repository that brings its own commands or settings**, such as hooks, filters or a proxy,
  cannot use them until they are allowed. The question lists them, those of its submodules
  included, and comes again when one changes.

## Automations

The **Automations** tab also has **When it opens**, for the saved tabs and the terminal.

**Git** appears there as soon as the project has a repository. It reminds, asks and suggests; it
never commits, pushes, deletes or changes a file by itself.

- On from the start: reminders on **Home** about uncommitted work and commits not pushed, after
  two days; a question before a commit that holds passwords, keys or files over 50 MB; and
  suggesting build output such as `node_modules` for `.gitignore`.
- Off from the start: suggesting merged branches to delete, and **Fetch when the project opens**,
  the only one that contacts a server.

The search for keys knows common file names, private keys and the keys of well-known services.
It cannot find every secret.

**Actions** are ordinary [custom actions](custom-actions.md). One that belongs to
a project is offered only inside that project's folders. **New command…** makes
one from a single Bash command; it runs in the project's first folder.

**Folder rules** look for files in one folder, such as new PDFs in Downloads, and
offer to move them to another. SFE never moves anything by itself: **Review…**
lists the files, and the ones left ticked are moved as a normal file operation
that Undo reverts.

While SFE runs it watches the rules' folders, a few seconds behind, whether or
not the project is open. The sidebar shows how many files wait beside the
project's name, and when no SFE window is in use a desktop notification says so;
clicking it opens the project's page. Network folders are checked only when the
page is shown. **Settings → Files → Watch folder rules** turns this off.

SFE also suggests rules. After you move the same type of file from one folder to
another three times, it offers to make that a rule, once; the suggestion stays on
the page of the project that holds the destination until you add or dismiss it.
**Move to** shows the folders such files often go to as **Often used**. For this
SFE keeps file types, folders and counts, never file names, in
`~/.config/sfe/habits.toml`. Rule moves and Undo do not count. Turning off
**Settings → Files → Suggest from past moves** erases the file.

## Storage

Projects are saved in `$XDG_DATA_HOME/sfe/projects.json`. A file that is damaged
or was written by a newer version is left untouched, and saving reports an error.
Addresses that contain a user name and password are refused.

`~/.local/state/sfe/project-activity.json` holds how many files changed in each project on each of
the last 35 days, and its size. It has no file names and stays on this computer. Deleting it only
clears the history; deleting a project removes its part.
