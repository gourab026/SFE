# Recover deleted files

SFE can search a drive for files you deleted, or that were lost when it was formatted. It is off by
default, and the search itself is done by [PhotoRec](https://www.cgsecurity.org/wiki/PhotoRec), a
free recovery program.

## Before you start

- **Stop using the drive.** A deleted file stays on the drive only until something new is written
  over it.
- **Check the Trash first.** Files there can be restored with their names and folders.
- **Have another drive ready.** Recovered files must be saved somewhere else.

## Turning it on

1. Install PhotoRec. It is part of the `testdisk` package:
   - Debian or Kali: `sudo apt install testdisk`
   - Fedora: `sudo dnf install testdisk`
2. Open **Settings → Files → Clean up** and turn on **Recover deleted files**.

## Searching a drive

1. Right-click the drive under **Devices** in the sidebar and choose **Recover deleted files…**.
2. Choose what to look for, whether to search only deleted files or the whole drive, and a folder on
   another drive.
3. Choose **Start search** and enter an administrator password.

A card at the bottom right shows how many files were found. Searching a large drive can take hours;
you can keep using SFE, and the card's close button stops the search and keeps what was found. So
does closing the window.

The files are saved in a new **Recovered files** folder, in parts named `files.1`, `files.2` and so
on, with up to 500 files each.

## What to expect

- **Names and folders are lost.** PhotoRec recognises files by their contents, so they get names
  such as `f0012312.jpg`.
- **Some files may be damaged or incomplete**, and some results may be pieces of other files.
- **Not every file comes back.** SSDs usually erase deleted files within minutes, so recovery works
  best on hard drives, USB sticks and memory cards.
- **A failing drive can get worse** while it is read. If what is on it matters and it makes noises or
  disconnects, ask a recovery service instead.

It is not offered for encrypted drives, phones and cameras connected as devices, network folders, or
the **This computer** and **Home drive** rows.

## How it keeps your files safe

- **The drive is only read.** PhotoRec opens it read-only.
- **It refuses to save on the same drive**, which could overwrite the files you want back.
- **It stops before filling the other drive**, with 2 GB left free there.
- **PhotoRec does not run as an administrator.** The password lets `pkexec` start `setpriv`, which
  switches back to your account, drops every privilege and keeps only the group that may read the
  drive. Recovered files are yours, in a folder only you can open.
- SFE runs these programs only from the system's own folders, never from your `PATH`.
