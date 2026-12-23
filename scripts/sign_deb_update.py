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
import tempfile

ROOT = Path(__file__).resolve().parent.parent
DOMAIN = b"sfe-update-manifest-v1\0"
REPOSITORY = "gourab026/SFE"
MANIFEST_NAME = "sfe-update-manifest.json"
SIGNATURES_NAME = "sfe-update-manifest.signatures.json"
MAX_ARCHIVE_BYTES = 128 * 1024 * 1024
PUBLIC_KEY_PREFIX = bytes.fromhex("302a300506032b6570032100")
NUMBER = r"(?:0|[1-9][0-9]*)"
VERSION = re.compile(rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-(?:(?:alpha|beta|rc)\.[1-9][0-9]*|nightly\.[0-9]{{8}}(?:\.[1-9][0-9]*)?))?")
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


def openssl(*arguments):
    result = subprocess.run(["openssl", *map(str, arguments)], capture_output=True, timeout=30)
    if result.returncode:
        raise ValueError("OpenSSL could not process the Ed25519 release key/signature")
    return result.stdout


def sign_manifest(manifest, private_keys, trusted_keys):
    if not 1 <= len(private_keys) <= 2:
        raise ValueError("Supply one signing key, or two during rotation")
    if not trusted_keys or any(not re.fullmatch(r"[0-9a-f]{64}", key) for key in trusted_keys):
        raise ValueError("Invalid trusted public keys")
    signatures = []
    with tempfile.TemporaryDirectory(prefix="strata-sign-") as staging:
        staging = Path(staging)
        message = staging / "message"
        message.write_bytes(DOMAIN + manifest)
        for private_key in private_keys:
            public = openssl("pkey", "-in", private_key, "-pubout", "-outform", "DER")
            if len(public) != 44 or not public.startswith(PUBLIC_KEY_PREFIX):
                raise ValueError("Release signing requires an Ed25519 key")
            raw_public = public[len(PUBLIC_KEY_PREFIX):]
            if raw_public.hex() not in trusted_keys:
                raise ValueError("The signing key is not trusted by this checkout's updater")
            key_id = hashlib.sha256(raw_public).hexdigest()
            if any(entry["key_id"] == key_id for entry in signatures):
                raise ValueError("Duplicate release signing key")
            signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", private_key, "-in", message)
            if len(signature) != 64:
                raise ValueError("Invalid Ed25519 signature length")
            public_path = staging / "public.der"
            signature_path = staging / "signature"
            public_path.write_bytes(public)
            signature_path.write_bytes(signature)
            openssl("pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER", "-inkey", public_path, "-sigfile", signature_path, "-in", message)
            signatures.append({"key_id": key_id, "signature": signature.hex()})
    return (json.dumps({"schema": 1, "signatures": signatures}, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--key", type=Path, required=True, help="Ed25519 private key; never commit it")
    parser.add_argument("packages", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        manifest = manifest_bytes(args.packages)
        trusted = json.loads((ROOT / "data/sfe-update-keys.json").read_text())
        signatures = sign_manifest(manifest, [args.key], trusted)
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"Signing failed: {error}\n")
    for name, contents in ((MANIFEST_NAME, manifest), (SIGNATURES_NAME, signatures)):
        path = args.packages[0].parent / name
        path.write_bytes(contents)
        print(path)


if __name__ == "__main__":
    main()
