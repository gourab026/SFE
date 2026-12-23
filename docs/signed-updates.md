# Signed in-app updates

SFE ships one self-updating build, its `.deb` (`STRATA_UPDATER=deb`). It checks
signatures in process, so users need neither a GitHub account nor a signing tool.
Every other package is updated by its package manager and never checks for a release.

## Trust and format

`data/sfe-update-keys.json` is the trust store compiled into SFE. It contains raw
32-byte Ed25519 public keys encoded as lowercase hexadecimal. Private keys must
never enter the repository or a release artifact. A key ID is the lowercase
SHA-256 of the raw public key, not of its textual encoding.

A release carries `sfe_<version>_<arch>.deb` and two files written by
`scripts/sign_deb_update.py`:

- `sfe-update-manifest.json`
- `sfe-update-manifest.signatures.json`

The manifest is UTF-8 JSON with exactly these fields:

```json
{
  "schema": 1,
  "repository": "gourab026/SFE",
  "tag": "v0.4.0",
  "packages": [
    {
      "name": "sfe_0.4.0_amd64.deb",
      "size": 123456,
      "sha256": "<64 lowercase hexadecimal characters>"
    }
  ]
}
```

The signature envelope has `schema: 1` and a `signatures` array. Each entry has
only `key_id` (64 lowercase hex characters) and `signature` (128 hex characters).
The Ed25519 message is the bytes `sfe-update-manifest-v1`, one NUL byte, then
the **exact published manifest bytes**, including its trailing newline. Readers
must not reserialize the JSON before checking the signature. At least one
signature from an embedded key must verify. Unknown keys do not confer trust;
multiple signatures allow old and new clients to coexist during rotation.

## Installing

SFE bounds the manifest and signatures to 32 KiB and 8 KiB, authenticates them
before requesting the package, and caps the package at its signed size (at most
128 MiB). It downloads and checks the package as the user, then runs
`pkexec /usr/bin/sfe --install-update <tag> <directory>`. That process trusts
nothing in the directory. As root it copies the three files to a private directory,
refusing links and special files, checks the signature, size and hash of the copy
again, refuses a version that is not newer than the installed one, and only then
runs `apt-get --no-remove install` on the copy. `app.sfe.Sfe.policy` gives the
password prompt its text; it always asks for an administrator. Only
`/usr/bin/sfe` owned by the `sfe` package may start this.

Malformed, unsigned, oversized, or mismatched updates are refused without changing
the installed package. There is no checksum-only fallback.

## Release signing

Generate a new key on a trusted maintainer machine with a restrictive umask:

```bash
umask 077
openssl genpkey -algorithm ED25519 -out release-key.pem
openssl pkey -in release-key.pem -pubout -outform DER -out release-key-public.der
```

An Ed25519 SubjectPublicKeyInfo DER value is 44 bytes: the prefix
`302a300506032b6570032100`, followed by the 32-byte raw public key. Validate that
prefix and length before adding the raw public key's hex encoding to
`data/sfe-update-keys.json`.

Sign the built packages, then upload them with both written files:

```bash
scripts/sign_deb_update.py --key release-key.pem target/package/sfe_0.4.0_amd64.deb
```

Keep the private key outside the repository with an encrypted offline backup.
Without it, installed copies cannot be updated from Settings, and a new key reaches
them only through a package installed by hand. OpenSSL is **maintainer tooling**,
not a runtime dependency. Never use the test key from
`scripts/test_sign_deb_update.py` for a real release.

## Rotation and compromise

For a planned rotation:

1. Add the new public key alongside the old key in `data/sfe-update-keys.json`
   through a reviewed PR.
2. Publish a bridge release whose package trusts both keys, signed with the old key.
3. Sign later releases with the new key. Copies older than the bridge release only
   trust the old key and must be updated by hand.
4. Once that tradeoff is accepted, remove the old public key from later packages.

If a key is compromised, disable signing and publishing, revoke/remove the
secret, and distribute a trusted replacement through an independently verified
installation channel. An attacker holding an embedded trusted key can sign a
malicious update; an online revocation claim cannot repair that trust bootstrap.
Do not describe ordinary overlapping-key rotation as sufficient compromise
recovery for old clients.

## Limitations

This protocol authenticates release contents and identity, not the initial
installation or the freshness of GitHub's release feed. It does not prevent a
server from withholding an update. There is no clock-dependent manifest expiry.

## Verification

`python3 scripts/test_sign_deb_update.py` tests the signing script
with a deterministic test key. Rust tests check the same committed OpenSSL-signed
files in `tests/fixtures/signed-update/`, and that the test key is not trusted.

`scripts/test-headless.py` does not pass `STRATA_UPDATER` on. Test this configuration with:

```bash
./scripts/test-headless.py --config 'env.STRATA_UPDATER="deb"' -- update_check update_install
```
