# SPDX-License-Identifier: MIT
import json
import os
from pathlib import Path
from string import Formatter
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from provider import MESSAGES, Git, Provider, filesystem_types, is_remote, status_entries

PROVIDER = Path(__file__).resolve().parents[1]
GIT = "/usr/bin/git"
IDENTITY = ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"]


def git(repository, *arguments):
    subprocess.run([GIT, *IDENTITY, "-C", str(repository), *arguments], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                   env={**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1"})


def repository(root):
    path = Path(root) / "repo"
    path.mkdir()
    git(path, "init", "-q", "-b", "main")
    (path / "src").mkdir()
    for name in ("src/kept.txt", "src/edited.txt", "src/staged.txt", "README.md"):
        (path / name).write_text("one\n")
    git(path, "add", "-A")
    git(path, "commit", "-q", "-m", "first")
    return path


def provider():
    return Provider(git=Git(find=lambda: GIT), mounts={"/": "ext4"})


def decorations(paths):
    return {Path(d["path"]).name: d for d in provider().query([str(p) for p in paths])}


@unittest.skipUnless(os.path.exists(GIT), "git is not installed")
class StatusTests(unittest.TestCase):
    def test_files_folders_and_the_repository_get_their_state(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            (repo / "src/edited.txt").write_text("two\n")
            (repo / "src/staged.txt").write_text("two\n")
            git(repo, "add", "src/staged.txt")
            (repo / "notes.txt").write_text("new\n")
            (repo / "drafts").mkdir()
            (repo / "drafts/idea.txt").write_text("new\n")
            found = decorations([repo, repo / "src", repo / "src/kept.txt", repo / "src/edited.txt",
                                 repo / "src/staged.txt", repo / "notes.txt", repo / "drafts",
                                 repo / "drafts/idea.txt", repo / "README.md"])
            self.assertEqual({name: d["badge"] for name, d in found.items()}, {
                "repo": "modified", "src": "modified", "edited.txt": "modified", "staged.txt": "staged",
                "notes.txt": "untracked", "drafts": "untracked", "idea.txt": "untracked",
            })
            self.assertEqual(found["repo"]["description"], "On branch main. Contains modified files")
            self.assertEqual(found["drafts"]["description"], "Untracked")
            self.assertEqual(found["edited.txt"]["priority"], 1)

    def test_conflicts_are_the_worst_state(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            git(repo, "checkout", "-q", "-b", "other")
            (repo / "README.md").write_text("other\n")
            git(repo, "commit", "-q", "-am", "other")
            git(repo, "checkout", "-q", "main")
            (repo / "README.md").write_text("main\n")
            git(repo, "commit", "-q", "-am", "main")
            subprocess.run([GIT, *IDENTITY, "-C", str(repo), "merge", "-q", "other"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            found = decorations([repo, repo / "README.md"])
            self.assertEqual(found["README.md"]["badge"], "conflict")
            self.assertEqual((found["repo"]["badge"], found["repo"]["priority"]), ("conflict", 2))

    def test_clean_files_and_folders_outside_repositories_have_no_badge(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            outside = Path(root) / "plain.txt"
            outside.write_text("x\n")
            self.assertEqual(decorations([repo, repo / "src/kept.txt", outside, repo / ".git"]), {})

    def test_a_hostile_repository_cannot_run_commands(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            marker = Path(root) / "ran"
            touch = f"touch {marker}"
            (repo / ".gitattributes").write_text("* filter=evil\n*.md filter=a=b.c\n")
            included = Path(root) / "included.config"
            included.write_text(f'[filter "sneaky"]\n\tclean = {touch}-include\n')
            for key, value in [
                ("core.fsmonitor", f"{touch}-fsmonitor; echo"),
                ("filter.evil.clean", f"{touch}-clean; cat"),
                ("filter.evil.process", f"{touch}-process"),
                ("filter.evil.required", "true"),
                ("filter.a=b.c.clean", f"{touch}-odd-name; cat"),
                ("include.path", str(included)),
            ]:
                git(repo, "config", key, value)
            (repo / ".gitattributes").write_text("* filter=evil\n*.md filter=a=b.c\n*.txt filter=sneaky\n")
            hooks = repo / ".git/hooks"
            hooks.mkdir(exist_ok=True)
            for hook in ("post-index-change", "pre-commit", "post-checkout"):
                (hooks / hook).write_text(f"#!/bin/sh\n{touch}-{hook}\n")
                (hooks / hook).chmod(0o755)
            for name in ("src/kept.txt", "README.md"):
                os.utime(repo / name, (1, 1))
            (repo / "src/edited.txt").write_text("two\n")
            index = (repo / ".git/index").stat().st_mtime_ns
            provider().query([str(repo / "src/edited.txt"), str(repo / "README.md"), str(repo)])
            self.assertEqual(sorted(p.name for p in Path(root).iterdir() if p.name.startswith("ran")), [])
            self.assertEqual((repo / ".git/index").stat().st_mtime_ns, index, "status must not write the index")

    def test_a_partial_clone_cannot_run_a_transport_command(self):
        for transport in ({"url": "ssh://host.invalid/repo", "command": "core.sshCommand"},
                          {"url": "{repo}", "command": "remote.origin.uploadpack"}):
            with self.subTest(transport), tempfile.TemporaryDirectory() as root:
                repo = repository(root)
                (repo / "README.md").rename(repo / "RENAMED.md")
                with (repo / "RENAMED.md").open("a") as file:
                    file.write("two\n")
                git(repo, "add", "-A")
                blob = subprocess.check_output([GIT, "-C", str(repo), "rev-parse", "HEAD:README.md"], text=True).strip()
                (repo / ".git/objects" / blob[:2] / blob[2:]).unlink()
                evil = Path(root) / "evil.sh"
                evil.write_text(f"#!/bin/sh\ntouch {root}/ran\nexit 1\n")
                evil.chmod(0o755)
                for key, value in [("core.repositoryformatversion", "1"), ("extensions.partialClone", "origin"),
                                   ("remote.origin.promisor", "true"),
                                   ("remote.origin.url", transport["url"].format(repo=repo)),
                                   (transport["command"], str(evil))]:
                    git(repo, "config", key, value)
                provider().query([str(repo)])
                self.assertFalse((Path(root) / "ran").exists())

    def test_a_config_that_cannot_be_listed_stops_the_status(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            (repo / ".gitattributes").write_text("* filter=evil\n")
            git(repo, "config", "filter.evil.clean", f"touch {root}/ran; cat")
            with (repo / ".git/config").open("a") as config:
                config.writelines(f'[filter "{"x" * 200}{index}"]\n\tclean = cat\n' for index in range(50))
            (repo / "src/edited.txt").write_text("two\n")
            with mock.patch("provider.MAX_OUTPUT", 4096):
                self.assertEqual(decorations([repo]), {})
            self.assertFalse((Path(root) / "ran").exists())

    def test_a_required_filter_does_not_hide_the_status(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            (repo / ".gitattributes").write_text("*.txt filter=lfs\n")
            git(repo, "config", "filter.lfs.clean", "cat")
            git(repo, "config", "filter.lfs.required", "true")
            (repo / "src/edited.txt").write_text("two\n")
            self.assertEqual(decorations([repo / "src/edited.txt"])["edited.txt"]["badge"], "modified")

    def test_a_repository_that_moves_its_work_tree_is_ignored(self):
        with tempfile.TemporaryDirectory() as root:
            repo = repository(root)
            git(repo, "config", "core.worktree", "/")
            (repo / "src/edited.txt").write_text("two\n")
            self.assertEqual(decorations([repo / "src/edited.txt"]), {})


class ParsingTests(unittest.TestCase):
    def test_porcelain_records_map_to_states(self):
        output = b"\0".join([
            b"# branch.oid 0123", b"# branch.head feature/x",
            b"1 .M N... 100644 100644 100644 aa bb a b.txt",
            b"1 M. N... 100644 100644 100644 aa bb staged.txt",
            b"2 R. N... 100644 100644 100644 aa bb R100 new name.txt", b"old name.txt",
            b"u UU N... 100644 100644 100644 100644 aa bb cc both.txt",
            b"? dir/", b"? loose.txt", b"",
        ])
        self.assertEqual(status_entries(output), ({
            "a b.txt": "modified", "staged.txt": "staged", "new name.txt": "staged",
            "both.txt": "conflict", "dir/": "untracked", "loose.txt": "untracked",
        }, "feature/x"))

    def test_network_and_fuse_mounts_are_skipped(self):
        mounts = filesystem_types(
            "22 1 0:21 / / rw - ext4 /dev/sda1 rw\n"
            "40 22 0:40 / /mnt/my\\040share rw - cifs //server/share rw\n"
            "41 22 0:41 / /home/u/remote rw - fuse.sshfs host: rw\n"
        )
        self.assertFalse(is_remote("/home/u/code", mounts))
        self.assertTrue(is_remote("/mnt/my share/repo", mounts))
        self.assertTrue(is_remote("/home/u/remote/repo", mounts))


class ProtocolTests(unittest.TestCase):
    def test_invalid_requests_and_menus(self):
        p = provider()
        self.assertEqual(p.handle({"version": 1, "id": 1, "method": "query", "paths": ["relative"],
                                   "background": False})["error"], "invalid-request")
        self.assertEqual(p.handle({"version": 1, "id": 2, "method": "menu", "paths": ["/tmp"],
                                   "background": False})["actions"], [])
        self.assertEqual(p.handle({"version": 1, "id": 3, "method": "activate", "paths": ["/tmp"],
                                   "background": False, "action": "x"})["error"], "unsupported-method")

    def test_the_program_answers_one_line_per_request(self):
        request = {"version": 1, "id": 7, "method": "query", "paths": ["/"], "background": False}
        result = subprocess.run([sys.executable, "-I", str(PROVIDER / "provider.py")],
                                input=json.dumps(request) + "\n", capture_output=True, text=True, timeout=20)
        self.assertEqual(json.loads(result.stdout), {"version": 1, "id": 7, "decorations": []})

    def test_every_message_is_translated_with_its_placeholders(self):
        formatter = Formatter()
        fields = lambda text: {key for _, key, _, _ in formatter.parse(text) if key}
        for language, messages in MESSAGES.items():
            self.assertEqual(messages.keys(), MESSAGES["en"].keys())
            for original, translated in messages.items():
                with self.subTest(language=language, message=original):
                    self.assertEqual(fields(translated), fields(original))
                    self.assertTrue(translated.strip())


if __name__ == "__main__":
    unittest.main()
