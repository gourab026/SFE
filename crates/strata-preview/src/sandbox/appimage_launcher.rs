// SPDX-License-Identifier: MIT

//! The desktop entry an AppImage brings along, read in the sandbox and passed on as text.

use serde::{Deserialize, Serialize};

pub const MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct AppImageLauncher {
    pub file_name: String,
    pub contents: String,
}

impl AppImageLauncher {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err("The launcher exceeds the size limit".into());
        }
        serde_json::from_slice(bytes).map_err(|error| error.to_string())
    }
}
