# SPDX-License-Identifier: MIT

from pathlib import Path
import hashlib
import os
import stat

from strata_actions import context

ctx = context()


def regular_files():
    for path in ctx.paths:
        if not os.path.isdir(path) or os.path.islink(path):
            yield path
            continue
        for folder, _, names in os.walk(path):
            for name in names:
                yield os.path.join(folder, name)


def digest(path):
    result = hashlib.sha256()
    with open(path, "rb") as input_file:
        for block in iter(lambda: input_file.read(1024 * 1024), b""):
            result.update(block)
    return result.digest()


# Only files of the same size can be identical, so only those are read.
by_size = {}
seen = set()
for path in regular_files():
    try:
        found = os.lstat(path)
    except OSError as error:
        ctx.log(f"Skipped {path}: {error.strerror}")
        continue
    # A hard link is the same file, not a copy that takes up space.
    if stat.S_ISREG(found.st_mode) and found.st_size and (found.st_dev, found.st_ino) not in seen:
        seen.add((found.st_dev, found.st_ino))
        by_size.setdefault(found.st_size, []).append(path)

candidates = [(size, paths) for size, paths in by_size.items() if len(paths) > 1]
total = sum(len(paths) for _, paths in candidates)
done = groups = wasted = 0
for size, paths in sorted(candidates, reverse=True):
    by_digest = {}
    for path in paths:
        try:
            by_digest.setdefault(digest(path), []).append(path)
        except OSError as error:
            ctx.log(f"Skipped {path}: {error.strerror}")
        done += 1
        ctx.progress(done, total, "Comparing files")
    for same in by_digest.values():
        if len(same) > 1:
            groups += 1
            wasted += size * (len(same) - 1)
            ctx.log(f"{len(same)} identical files of {size:,} bytes:")
            for path in same:
                ctx.log(f"  {Path(path)}")
ctx.log(f"{groups} groups of identical files, {wasted:,} bytes in extra copies")
