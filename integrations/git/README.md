# Git status provider

An optional [external file provider](../../docs/file-providers.md) that marks files
and folders in Git repositories:

| Badge | Meaning |
| --- | --- |
| Red | Conflicted: an unfinished merge left both sides in the file |
| Amber | Modified, deleted or renamed and not yet staged |
| Green | Staged: every change is in the index |
| Blue | Untracked: new and not yet added |

A folder shows the worst state of anything inside it, and a repository folder's
accessible description also names its branch. The badges are drawn by Strata on
every view mode's icons; like all provider artwork they keep their own colours
rather than following the theme, so they are chosen to read on light and dark
backgrounds. Ignored files and submodule contents are not marked.

## Install or remove

Install it from **Settings → Integrations → Version control**. It needs `git` 2.31
or later in a system directory and a system Python 3.9 or later; it uses only the
standard library. Nothing is installed or started until you choose **Install**.

## What it runs, and what it refuses

The provider runs `git status --porcelain=v2` in the repository, at most once every
two seconds per repository, with a three-second limit, and caches failures for
thirty seconds. Folders on network filesystems (NFS, SMB, 9p and others) and on
FUSE mounts are skipped.

A browsed repository may come from an archive or a download, and its `.git/config`
can name commands that `git status` would otherwise run. Every git run therefore,
through `GIT_CONFIG_COUNT` overrides that win over every config file:

- turns off `core.fsmonitor` and points `core.hooksPath` at `/dev/null`;
- blanks the `clean`, `smudge` and `process` command of every filter driver defined
  in any config, includes and worktree config included, so content is compared
  unfiltered (Git LFS files may show as modified until Git refreshes them itself),
  and gives no badges when those drivers cannot be listed;
- allows no transport and no lazy fetch, so a partial clone cannot run its
  `core.sshCommand` or `uploadpack` to fetch a missing object;
- sets `GIT_OPTIONAL_LOCKS=0` and `--no-optional-locks`, so browsing never writes
  the index or takes its lock;
- clears inherited `GIT_*` variables, disables prompts, and ignores submodules.

A repository whose config sets `core.worktree` gets no badges, because its paths would
not match the folder being browsed. Git's own `safe.directory` check still applies:
repositories owned by another user are skipped.

## Tests

```bash
cd integrations/git && python3 -m unittest discover -s tests
```

The tests build real repositories, including one whose config, includes, attributes
and hooks try to run commands through every route above, and check that none ran and
the index was not written.
