# Security scans

SFE can have the pushed code of a project checked for security problems by
[Sentrint](https://sentrint.com), an online service, and show what it found: leaked
passwords and keys, unsafe code, and packages with known flaws.

## Turning it on

It is off by default. Turn it on under **Settings → Integrations → Security scans**,
then connect an account with **Connect…**:

1. **Create a key** opens Sentrint's website, where you make a key that may start
   scans and read their results.
2. Paste the key and choose **Connect**. SFE tries it once and keeps it only if the
   service accepts it.

While scans are off, SFE contacts neither the service nor the keyring for them, and
nothing of them is shown outside Settings.

## Scanning a project

A [project](projects.md) with a folder in a repository on GitHub has a **Security scan**
section on its page. **Scan…** asks for the folder, the branch and the commit, and says
how many scans are left. The commits offered are those Git knows to be on GitHub; SFE
does not fetch, and changes that were not pushed are not scanned.

- The service scans the whole repository, not only the project's folder.
- A commit that was scanned before offers its results. **Scan again** uses up another
  scan.
- A scan goes on when you leave the page or quit SFE. SFE asks about it while a window
  is open: every 5 seconds at first, and then less and less often, down to every 30.
- **Stop waiting** makes SFE forget the scan. The service has no way to cancel one, so
  it still counts. Scanning the same commit later finds its result.
- A private repository first needs access on GitHub, which you give in the Sentrint
  account.

The bottom bar shows the scan of the project you are in, left of the item count: its
progress, the number of problems, or that it needs attention. A scan that is under way
is shown everywhere. The [Overview](overview.md) names the critical or high problems of each
project's last scan.

## The results

**Show problems** lists them from the worst to the least, with search and three filters.
The same problem in several places is one row, and a page has eight rows. Selecting one shows
what is wrong, the installed and the fixed version of a package, how to fix it, if the account's
plan includes that, and where it is. **Copy fix** copies only the steps that fix it, without the
explanation above them. Clicking a place selects the file in its
folder; it is never opened. A path that leads out of the repository, by its name or
through a link, is refused.

**Over time** compares up to seven earlier scans of commits of the same branch. SFE reads
at most 1,000 problems of a scan; the rest is on the website.

## What is stored, and where

- **The key** is only in the system keyring (Secret Service), such as GNOME Keyring or
  KWallet. SFE has no other place for it: without a keyring no account can be connected.
  Only a click lets the keyring ask for its password.
- **`~/.local/share/sfe/security-scans.json`** holds, for each project, the last
  scan and one that is under way: the repository, branch, commit, folder, number of
  problems and the service's identifiers. The problems themselves are read from the
  service when you open them, and never written to the disk.
- **Disconnect** deletes the key and this list. Turning scans off keeps both.

SFE sends the key to `https://sentrint.com/api/v1` only, and follows no redirect. With a
scan it sends the repository's address on GitHub, without any user name or token that
Git's remote contains, the branch and the commit. It never sends file contents: the
service reads the repository from GitHub.
