// SPDX-License-Identifier: MIT

use std::{fs::File, io::Read, path::Path};

use ring::{digest, signature};
use serde::Deserialize;

use super::{InstallCancel, InstallStop, MAX_UPDATE_ARCHIVE_BYTES};

pub(super) const MAX_MANIFEST_BYTES: u64 = 32 * 1024;
pub(super) const MAX_SIGNATURES_BYTES: u64 = 8 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Signatures {
    schema: u32,
    signatures: Vec<Signature>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    key_id: String,
    signature: String,
}

/// One signed file, as SFE's package manifest lists it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SignedFile {
    pub(super) name: String,
    size: u64,
    sha256: String,
}

pub(super) struct VerifiedRelease(SignedFile);

impl VerifiedRelease {
    pub(super) fn of_file(file: SignedFile) -> Result<Self, String> {
        if file.size == 0 || file.size > MAX_UPDATE_ARCHIVE_BYTES || !lower_hex(&file.sha256, 64) {
            return Err(crate::i18n::tr(
                "The signed manifest contains invalid or duplicate artifacts",
            ));
        }
        Ok(Self(file))
    }

    pub(super) fn archive_size(&self) -> u64 {
        self.0.size
    }

    pub(super) fn verify_archive(
        &self,
        path: &Path,
        cancel: &InstallCancel,
    ) -> Result<(), InstallStop> {
        let mut file =
            File::open(path).map_err(|error| crate::services::io_error_message(&error))?;
        let mut context = digest::Context::new(&digest::SHA256);
        let mut size = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            cancel.check()?;
            let count = file
                .read(&mut buffer)
                .map_err(|error| crate::services::io_error_message(&error))?;
            if count == 0 {
                break;
            }
            size = size.saturating_add(count as u64);
            if size > self.0.size {
                return Err(crate::i18n::tr("The update exceeds its signed size").into());
            }
            context.update(&buffer[..count]);
        }
        if size != self.0.size || hex::encode(context.finish()) != self.0.sha256 {
            return Err(
                crate::i18n::tr("The update does not match its signed size and checksum").into(),
            );
        }
        Ok(())
    }
}

/// Whether one of `keys` signed exactly `bytes` under `domain`.
pub(super) fn verify_signatures(
    domain: &[u8],
    bytes: &[u8],
    signatures: &[u8],
    keys: &[impl AsRef<str>],
) -> Result<(), String> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES || signatures.len() as u64 > MAX_SIGNATURES_BYTES {
        return Err(crate::i18n::tr("The signed update metadata is too large"));
    }
    let signatures: Signatures = serde_json::from_slice(signatures).map_err(|error| {
        rust_i18n::t!("Invalid update signatures: %{error}", error = error).into_owned()
    })?;
    if signatures.schema != 1 || signatures.signatures.is_empty() || signatures.signatures.len() > 8
    {
        return Err(crate::i18n::tr("Unsupported update signature format"));
    }
    let message = [domain, bytes].concat();
    let verified = keys.iter().any(|key| {
        let Ok(public_key) = hex::decode(key.as_ref().trim()) else {
            return false;
        };
        if public_key.len() != 32 {
            return false;
        }
        let key_id = hex::encode(digest::digest(&digest::SHA256, &public_key));
        signatures.signatures.iter().any(|entry| {
            if entry.key_id != key_id {
                return false;
            }
            let Ok(signature) = hex::decode(&entry.signature) else {
                return false;
            };
            signature::UnparsedPublicKey::new(&signature::ED25519, &public_key)
                .verify(&message, &signature)
                .is_ok()
        })
    });
    if !verified {
        return Err(crate::i18n::tr(
            "No trusted release key signed this update manifest",
        ));
    }
    Ok(())
}

fn lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests;
