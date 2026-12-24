#!/usr/bin/env bash
# Fails if anything of a removed package is still there:
#   scripts/fedora-removed.sh <output of rpm -ql, taken before the removal>
set -euo pipefail

fail() { echo "FAIL: $*" >&2; exit 1; }
while read -r path; do
    [ -d "$path" ] || [ ! -e "$path" ] || fail "$path was left behind"
    dir=$(dirname "$path")
    # A folder that no package owns and is now empty was only ever this package's.
    while [ "$dir" != / ]; do
        if [ -d "$dir" ] && [ -z "$(ls -A "$dir")" ] && ! rpm -qf "$dir" >/dev/null 2>&1; then
            fail "the empty folder $dir was left behind"
        fi
        dir=$(dirname "$dir")
    done
done <"${1:?usage: fedora-removed.sh <file list>}"
