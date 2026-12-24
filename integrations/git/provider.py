#!/usr/bin/python3
# SPDX-License-Identifier: MIT
"""Marks changed files and folders in Git repositories for Strata's external provider protocol.

A browsed repository can be hostile: an extracted archive brings its own .git/config.
Every git run therefore disables the config keys that make `git status` run commands
(fsmonitor, filter drivers, hooks) and never takes the index lock.
"""

import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time

SEARCH_ROOTS = (
    "/run/wrappers/bin", "/usr/bin", "/usr/sbin", "/bin", "/sbin",
    "/run/current-system/sw/bin", "/run/current-system/profile/bin",
)
TRUST_ROOTS = ("/usr/bin", "/usr/sbin", "/bin", "/sbin", "/run/wrappers/bin", "/nix/store", "/gnu/store")
MAX_FRAME = 1024 * 1024
MAX_OUTPUT = 32 * 1024 * 1024
GIT_SECONDS = 3.0
REQUEST_SECONDS = 5.0
FRESH_SECONDS = 2.0
FAILED_SECONDS = 30.0
# GIT_CONFIG_COUNT, which carries the overrides safely, arrived in Git 2.31.
MINIMUM_GIT = (2, 31)
NETWORK_FILESYSTEMS = {
    "nfs", "nfs4", "cifs", "smb3", "smbfs", "9p", "afs", "ceph", "davfs", "glusterfs", "lustre",
    "ncpfs", "virtiofs",
}
# Worst first: a folder shows the worst state inside it.
STATES = ("conflict", "modified", "staged", "untracked")
PRIORITY = {"conflict": 2, "modified": 1, "staged": 0, "untracked": 0}
FILE_TEXT = {
    "conflict": "Conflicted", "modified": "Modified", "staged": "Staged", "untracked": "Untracked",
}
FOLDER_TEXT = {
    "conflict": "Contains conflicted files", "modified": "Contains modified files",
    "staged": "Contains staged files", "untracked": "Contains untracked files",
}

MESSAGES = json.loads(Path(__file__).with_name("messages.json").read_text(encoding="utf-8"))


def tr(message, **values):
    # Providers inherit the system locale, independently of Strata's preference.
    language = next((os.environ[k] for k in ("LC_ALL", "LC_MESSAGES", "LANG") if os.environ.get(k)), "en")
    language = language.split(".")[0].split("@")[0].replace("_", "-")
    language = {"pt": "pt-BR", "zh": "zh-CN", "zh-HK": "zh-TW", "zh-MO": "zh-TW"}.get(language, language)
    messages = MESSAGES.get(language, MESSAGES.get(language.split("-")[0], MESSAGES["en"]))
    return messages.get(message, message).format(**values)


def owned_up_to(path, top, trusted_owner):
    path = Path(path)
    if not path.is_relative_to(top):
        return False
    for directory in (path, *path.parents):
        if not directory.is_relative_to(top):
            break
        try:
            s = os.stat(directory)
        except OSError:
            return False
        if not trusted_owner(s) or s.st_mode & 0o022:
            return False
    return True


def resolve(name="git", search_roots=SEARCH_ROOTS, trust_roots=TRUST_ROOTS, top="/",
            trusted_owner=lambda s: s.st_uid == 0):
    """Finds git the way Strata checks the requirement: in a trusted system directory."""
    trusted = [os.path.realpath(root) for root in trust_roots]
    candidates = [os.path.join(d, name) for d in search_roots if os.path.isfile(os.path.join(d, name))]
    for candidate in candidates:
        if any(Path(os.path.realpath(candidate)).is_relative_to(root) for root in trusted):
            return candidate
    for candidate in candidates:
        target = os.path.realpath(candidate)
        if owned_up_to(target, top, trusted_owner):
            return target
    return None


def unescape_mount(field):
    return re.sub(r"\\([0-7]{3})", lambda m: chr(int(m.group(1), 8)), field)


def filesystem_types(mountinfo):
    """Mount point to filesystem type, from /proc/self/mountinfo text."""
    mounts = {}
    for line in mountinfo.splitlines():
        fields, _, rest = line.partition(" - ")
        fields, rest = fields.split(" "), rest.split(" ")
        if len(fields) >= 5 and rest and rest[0]:
            mounts[unescape_mount(fields[4])] = rest[0]
    return mounts


def is_remote(path, mounts):
    best = max((point for point in mounts if Path(path).is_relative_to(point)), key=len, default=None)
    kind = mounts.get(best, "")
    return kind in NETWORK_FILESYSTEMS or kind.startswith("fuse.")


def repository_top(directory):
    """The nearest folder at or above `directory` holding `.git`, found lexically."""
    path = Path(directory)
    if ".git" in path.parts:
        return None
    for candidate in (path, *path.parents):
        if os.path.lexists(candidate / ".git"):
            return str(candidate)
    return None


def config_overrides(entries):
    """GIT_CONFIG_* variables that win over every config file, including the repository's."""
    environment = {"GIT_CONFIG_COUNT": str(len(entries))}
    for index, (key, value) in enumerate(entries):
        environment[f"GIT_CONFIG_KEY_{index}"] = key
        environment[f"GIT_CONFIG_VALUE_{index}"] = value
    return environment


BASE_OVERRIDES = [("core.fsmonitor", "false"), ("core.hooksPath", "/dev/null"), ("submodule.recurse", "false")]


def git_environment(overrides):
    environment = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    environment.update(
        GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0", GIT_PAGER="cat", GIT_ASKPASS="/bin/false",
        # A partial clone fetches missing objects through commands its config names.
        GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="", LC_ALL="C", **config_overrides(overrides),
    )
    return environment


def run_git(git, top, arguments, overrides, timeout, accepted=(0,)):
    """stdout of a hardened git run in `top`, or None on any failure."""
    if timeout <= 0:
        return None
    try:
        child = subprocess.Popen(
            [git, "--no-optional-locks", "-C", top, *arguments],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env=git_environment(overrides), cwd="/", start_new_session=True,
        )
    except OSError:
        return None
    try:
        output, _ = child.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        child.communicate()
        return None
    if child.returncode not in accepted or len(output) > MAX_OUTPUT:
        return None
    return output


def unsafe_config(listing):
    """Overrides that blank every filter command; None when the repository moves its work tree."""
    overrides = []
    for key in listing.split(b"\0"):
        key = key.decode("utf-8", "surrogateescape")
        if key.lower() == "core.worktree":
            return None
        if key.lower().startswith("filter."):
            setting = key.lower().rsplit(".", 1)[-1]
            if setting in ("clean", "smudge", "process"):
                overrides.append((key, ""))
            elif setting == "required":
                overrides.append((key, "false"))
    return overrides


def status_entries(output):
    """Paths relative to the work tree mapped to a state, and the current branch."""
    entries, branch = {}, None
    records = iter(output.split(b"\0"))
    for record in records:
        text = record.decode("utf-8", "surrogateescape")
        kind, _, rest = text.partition(" ")
        if kind == "#" and rest.startswith("branch.head "):
            branch = rest[len("branch.head "):]
        elif kind == "?":
            entries[rest] = "untracked"
        elif kind == "u":
            entries[rest.split(" ", 9)[-1]] = "conflict"
        elif kind in ("1", "2"):
            fields = rest.split(" ", 8 if kind == "2" else 7)
            entries[fields[-1]] = "staged" if fields[0][1] == "." else "modified"
            if kind == "2":
                next(records, None)
    return entries, branch


class Snapshot:
    """One repository's status: states by path, with folders holding their worst state."""

    def __init__(self, entries, branch):
        self.branch = branch
        self.files = {}
        self.folders = {}
        self.untracked_folders = []
        for path, state in entries.items():
            if path.endswith("/"):
                path = path.rstrip("/")
                self.untracked_folders.append(path)
            self.files[path] = state
            parts = path.split("/")
            for depth in range(len(parts)):
                folder = "/".join(parts[:depth])
                self.folders[folder] = worse(self.folders.get(folder), state)

    def state(self, relative, is_folder):
        if relative in self.files:
            return self.files[relative], relative in self.untracked_folders or not is_folder
        if any(relative.startswith(folder + "/") for folder in self.untracked_folders):
            return "untracked", True
        if is_folder and relative in self.folders:
            return self.folders[relative], False
        return None, False


def worse(current, state):
    if current is None:
        return state
    return min(current, state, key=STATES.index)


class Git:
    """Hardened git runs with a short-lived status cache per repository."""

    def __init__(self, find=resolve, clock=time.monotonic):
        self.find = find
        self.clock = clock
        self.executable = None
        self.checked = False
        self.cache = {}

    def program(self):
        if not self.checked:
            self.checked = True
            git = self.find()
            version = run_git(git, "/", ["version"], BASE_OVERRIDES, GIT_SECONDS) if git else None
            match = re.search(rb"(\d+)\.(\d+)", version or b"")
            if match and tuple(map(int, match.groups())) >= MINIMUM_GIT:
                self.executable = git
        return self.executable

    def snapshot(self, top, deadline):
        now = self.clock()
        cached = self.cache.get(top)
        if cached and now < cached[0]:
            return cached[1]
        if now >= deadline:
            return cached[1] if cached else None
        snapshot = self.read(top, deadline)
        lifetime = FRESH_SECONDS if snapshot is not None else FAILED_SECONDS
        self.cache[top] = (now + lifetime, snapshot)
        if len(self.cache) > 64:
            self.cache = {key: value for key, value in self.cache.items() if value[0] > now}
        return snapshot

    def read(self, top, deadline):
        git = self.program()
        if git is None:
            return None
        listing = run_git(git, top, ["config", "--includes", "-z", "--name-only", "--get-regexp",
                                      r"^(filter\..*|core\.worktree)$"], BASE_OVERRIDES,
                          min(GIT_SECONDS, deadline - self.clock()),
                          accepted=(0, 1))  # 1 when nothing matches.
        if listing is None:
            return None
        overrides = unsafe_config(listing)
        if overrides is None:
            return None
        output = run_git(git, top, ["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=normal",
                                    "--ignore-submodules=all"], BASE_OVERRIDES + overrides,
                         min(GIT_SECONDS, deadline - self.clock()))
        if output is None:
            return None
        return Snapshot(*status_entries(output))


class Provider:
    def __init__(self, git=None, mounts=None, clock=time.monotonic):
        self.git = git if git is not None else Git(clock=clock)
        self.mounts = mounts
        self.clock = clock

    def mount_table(self):
        if self.mounts is not None:
            return self.mounts
        try:
            return filesystem_types(Path("/proc/self/mountinfo").read_text(encoding="utf-8", errors="replace"))
        except OSError:
            return {}

    def decoration(self, path, mounts, deadline):
        is_folder = os.path.isdir(path) and not os.path.islink(path)
        top = repository_top(path if is_folder else os.path.dirname(path))
        if top is None or is_remote(top, mounts):
            return None
        snapshot = self.git.snapshot(top, deadline)
        if snapshot is None:
            return None
        relative = os.path.relpath(path, top) if path != top else ""
        state, exact = snapshot.state("" if relative == "." else relative, is_folder)
        if state is None:
            return None
        text = tr(FILE_TEXT[state] if exact else FOLDER_TEXT[state])
        if relative in ("", ".") and snapshot.branch and snapshot.branch != "(detached)":
            text = tr("On branch {branch}. {status}", branch=snapshot.branch, status=text)
        return {"path": path, "badge": state, "priority": PRIORITY[state], "description": text}

    def query(self, paths):
        deadline = self.clock() + REQUEST_SECONDS
        mounts = self.mount_table()
        decorations = []
        for path in paths:
            decoration = self.decoration(path, mounts, deadline)
            if decoration is not None:
                decorations.append(decoration)
        return decorations

    def handle(self, request):
        reply = {"version": 1, "id": request.get("id", 0)}
        paths = request.get("paths")
        try:
            valid_paths = (isinstance(paths, list) and 1 <= len(paths) <= 200
                and all(isinstance(p, str) and p.startswith("/") and "\0" not in p
                        and len(p.encode("utf-8")) <= 16384 for p in paths))
        except UnicodeError:
            valid_paths = False
        if (request.get("version") != 1 or not valid_paths
                or type(request.get("id")) is not int or request["id"] < 0
                or type(request.get("background")) is not bool):
            return {**reply, "error": "invalid-request", "message": tr("Invalid provider request.")}
        method = request.get("method")
        if method == "query":
            return {**reply, "decorations": self.query(paths)}
        if method == "menu":
            return {**reply, "actions": []}
        return {**reply, "error": "unsupported-method", "message": tr("Unsupported provider method.")}


def main(provider=None):
    provider = provider if provider is not None else Provider()
    stdin = sys.stdin.buffer
    try:
        while True:
            frame = stdin.readline(MAX_FRAME + 1)
            if not frame.endswith(b"\n"):
                return
            try:
                request = json.loads(frame)
                if not isinstance(request, dict):
                    raise ValueError("Expected an object")
            except (ValueError, UnicodeError):
                return
            print(json.dumps(provider.handle(request), ensure_ascii=True), flush=True)
    except (BrokenPipeError, KeyboardInterrupt):
        pass


if __name__ == "__main__":
    main()
