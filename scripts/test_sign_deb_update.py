# SPDX-License-Identifier: MIT

import base64
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import sign_deb_update as signing

ROOT = Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "tests/fixtures/signed-update"


def test_key(directory, seed=7):
    path = directory / f"test-key-{seed}.pem"
    der = bytes.fromhex("302e020100300506032b657004220420") + bytes([seed]) * 32
    path.write_bytes(b"-----BEGIN PRIVATE KEY-----\n" + base64.b64encode(der) + b"\n-----END PRIVATE KEY-----\n")
    path.chmod(0o600)
    public = signing.openssl("pkey", "-in", path, "-pubout", "-outform", "DER")[12:]
    return path, public.hex()


class SignedUpdateTests(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.directory = Path(self.scratch.name)
        self.packages = [self.package(f"sfe_0.4.0_{architecture}.deb") for architecture in ("amd64", "arm64")]
        self.key, self.public = test_key(self.directory)

    def package(self, name, contents=b"package contents"):
        path = self.directory / name
        path.write_bytes(contents)
        return path

    def test_openssl_signature_matches_rust_interoperability_fixture(self):
        manifest = signing.manifest_bytes(self.packages)
        signatures = signing.sign_manifest(manifest, [self.key], [self.public])
        self.assertEqual(manifest, (FIXTURES / signing.MANIFEST_NAME).read_bytes())
        self.assertEqual(signatures, (FIXTURES / signing.SIGNATURES_NAME).read_bytes())
        self.assertEqual(self.public, (FIXTURES / "public-key.hex").read_text().strip())
        self.assertNotIn(self.public, json.loads((ROOT / "data/sfe-update-keys.json").read_text()))

    def test_manifest_binds_every_package_and_its_exact_bytes(self):
        manifest = json.loads(signing.manifest_bytes(self.packages))
        self.assertEqual((manifest["repository"], manifest["tag"]), ("gourab026/SFE", "v0.4.0"))
        checksum = hashlib.sha256(b"package contents").hexdigest()
        self.assertEqual(
            manifest["packages"],
            [{"name": path.name, "size": 16, "sha256": checksum} for path in self.packages],
        )

    def test_unexpected_packages_fail(self):
        for packages in [
            [self.package("other_0.4.0_amd64.deb")],
            [self.package("sfe_01.2.3_amd64.deb")],
            [self.package("sfe_1.2.3-rc.0_amd64.deb")],
            [self.package("sfe_1.2.3_amd64.deb", b"")],
            [self.packages[0], self.package("sfe_0.5.0_amd64.deb")],
            [self.packages[0], self.packages[0]],
        ]:
            with self.subTest(packages=packages), self.assertRaises(ValueError):
                signing.manifest_bytes(packages)
        with patch.object(signing, "MAX_ARCHIVE_BYTES", 1), self.assertRaises(ValueError):
            signing.manifest_bytes(self.packages)

    def test_dual_signing_requires_distinct_trusted_keys(self):
        manifest = signing.manifest_bytes(self.packages)
        other_key, other_public = test_key(self.directory, 8)
        signatures = json.loads(signing.sign_manifest(manifest, [self.key, other_key], [self.public, other_public]))
        self.assertEqual(len(signatures["signatures"]), 2)
        for keys, trusted in [([self.key], []), ([self.key], [other_public]), ([self.key, self.key], [self.public])]:
            with self.assertRaises(ValueError):
                signing.sign_manifest(manifest, keys, trusted)

    def test_an_untrusted_key_writes_nothing(self):
        command = ["python3", str(ROOT / "scripts/sign_deb_update.py"), "--key", str(self.key), str(self.packages[0])]
        result = subprocess.run(command, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.directory / signing.MANIFEST_NAME).exists())


if __name__ == "__main__":
    unittest.main()
