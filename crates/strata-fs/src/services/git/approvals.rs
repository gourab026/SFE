// SPDX-License-Identifier: MIT

//! Remembers which repositories may run their own commands. This is kept outside the
//! repository, which could otherwise allow itself.

use std::{
    io,
    path::{Path, PathBuf},
};

use strata_core::storage;

use super::{Changer, Denied, Programs};

const FILE: &str = "git-commands-allowed";
const MOST: usize = 1000;
const MAX_FILE: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Approvals {
    file: PathBuf,
}

impl Default for Approvals {
    fn default() -> Self {
        Self::at(storage::state_directory().join(FILE))
    }
}

impl Approvals {
    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    /// Opens a repository to change it. [`Denied::Ask`] when it brings commands that
    /// are not allowed in their present form.
    pub fn open(&self, top: &Path) -> Result<Changer, Denied> {
        match Changer::open(top, None) {
            Err(Denied::Ask(programs)) if self.list().contains(&programs.fingerprint) => {
                Changer::open(top, Some(&programs.fingerprint))
            }
            other => other,
        }
    }

    /// Allows these commands, in this form and in this place.
    pub fn allow(&self, programs: &Programs) -> io::Result<()> {
        let mut list = self.list();
        list.retain(|known| *known != programs.fingerprint);
        list.push(programs.fingerprint.clone());
        let oldest = list.len().saturating_sub(MOST);
        let mut text = list[oldest..].join("\n");
        text.push('\n');
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        storage::atomic_write(&self.file, text.as_bytes())
    }

    fn list(&self) -> Vec<String> {
        // Without a readable list SFE asks again, which is always safe.
        let text = storage::read_untrusted(&self.file, MAX_FILE).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        text.lines().map(str::to_owned).collect()
    }
}
