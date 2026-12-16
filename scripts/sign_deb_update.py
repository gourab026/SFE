#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Writes the signed manifest that lets installed copies of SFE update to a .deb.

    scripts/sign_deb_update.py --key <private key.pem> target/package/sfe_0.3.0_amd64.deb

Upload the package and both written files to the release. See docs/signed-updates.md.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from sign_update_manifest import MAX_ARCHIVE_BYTES, VERSION, sign_manifest

ROOT = Path(__file__).resolve().parent.parent
DOMAIN = b"sfe-update-manifest-v1\0"
REPOSITORY = "gourab026/SFE"
MANIFEST_NAME = "sfe-update-manifest.json"
SIGNATURES_NAME = "sfe-update-manifest.signatures.json"
PACKAGE = re.compile(r"sfe_(?P<version>[^_]+)_(?:amd64|arm64)\.deb")


def manifest_bytes(packages):
    versions = set()
    entries = []
    for path in packages:
        match = PACKAGE.fullmatch(path.name)
        if not match or not VERSION.fullmatch(match["version"]):
            raise ValueError(f"Not a release package name: {path.name}")
        contents = path.read_bytes()
        if not 0 < len(contents) <= MAX_ARCHIVE_BYTES:
            raise ValueError(f"Invalid package size: {path.name}")
        versions.add(match["version"])
        entries.append({"name": path.name, "size": len(contents), "sha256": hashlib.sha256(contents).hexdigest()})
    if len(versions) != 1 or len({entry["name"] for entry in entries}) != len(entries):
        raise ValueError("Sign different packages of one version")
    value = {"schema": 1, "repository": REPOSITORY, "tag": f"v{versions.pop()}", "packages": entries}
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--key", type=Path, required=True, help="Ed25519 private key; never commit it")
    parser.add_argument("packages", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        manifest = manifest_bytes(args.packages)
        trusted = json.loads((ROOT / "data/sfe-update-keys.json").read_text())
        signatures = sign_manifest(manifest, [args.key], trusted, DOMAIN)
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"Signing failed: {error}\n")
    for name, contents in ((MANIFEST_NAME, manifest), (SIGNATURES_NAME, signatures)):
        path = args.packages[0].parent / name
        path.write_bytes(contents)
        print(path)


if __name__ == "__main__":
    main()
