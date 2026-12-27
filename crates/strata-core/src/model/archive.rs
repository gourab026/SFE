// SPDX-License-Identifier: MIT

use super::FileEntry;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Tar,
    Rar,
    Iso,
    Cab,
    /// The container of Debian packages.
    Ar,
    // One compressed file, not an archive of several.
    Gz,
    Xz,
    Bz2,
    Zst,
}

/// What opening a file does, by its name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Opening {
    Extracts,
    /// Another program opens these; extracting is a menu choice.
    AnotherProgram,
}

use ArchiveFormat as F;
use Opening::{AnotherProgram, Extracts};

/// Every recognised file name ending, longer ones before those they end with.
const SUFFIXES: [(&str, ArchiveFormat, Opening); 24] = [
    (".tar.gz", F::TarGz, Extracts),
    (".tgz", F::TarGz, Extracts),
    (".tar.xz", F::TarXz, Extracts),
    (".txz", F::TarXz, Extracts),
    (".tar.bz2", F::TarBz2, Extracts),
    (".tbz2", F::TarBz2, Extracts),
    (".tbz", F::TarBz2, Extracts),
    (".tar.zst", F::TarZst, Extracts),
    (".tzst", F::TarZst, Extracts),
    (".tar", F::Tar, Extracts),
    (".zip", F::Zip, Extracts),
    (".skill", F::Zip, Extracts),
    (".jar", F::Zip, AnotherProgram),
    (".cbz", F::Zip, AnotherProgram),
    (".7z", F::SevenZ, Extracts),
    (".rar", F::Rar, Extracts),
    (".cbr", F::Rar, AnotherProgram),
    (".iso", F::Iso, AnotherProgram),
    (".cab", F::Cab, AnotherProgram),
    (".deb", F::Ar, AnotherProgram),
    (".gz", F::Gz, Extracts),
    (".xz", F::Xz, Extracts),
    (".bz2", F::Bz2, Extracts),
    (".zst", F::Zst, Extracts),
];

fn suffix(name: &str) -> Option<&'static (&'static str, ArchiveFormat, Opening)> {
    let lower = name.to_ascii_lowercase();
    SUFFIXES.iter().find(|(suffix, ..)| lower.ends_with(suffix))
}

impl ArchiveFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZ => "7z",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
            Self::TarZst => "tar.zst",
            Self::Tar => "tar",
            Self::Rar => "rar",
            Self::Iso => "iso",
            Self::Cab => "cab",
            Self::Ar => "deb",
            Self::Gz => "gz",
            Self::Xz => "xz",
            Self::Bz2 => "bz2",
            Self::Zst => "zst",
        }
    }

    /// Encrypted RAR archives are refused with a message, not a password prompt.
    pub fn supports_password(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }

    pub fn is_single_file(self) -> bool {
        matches!(self, Self::Gz | Self::Xz | Self::Bz2 | Self::Zst)
    }

    pub fn from_extension(name: &str) -> Option<Self> {
        suffix(name).map(|(_, format, _)| *format)
    }

    /// The name without its archive ending, if it has one.
    pub fn stem(name: &str) -> Option<&str> {
        suffix(name).map(|(suffix, ..)| &name[..name.len() - suffix.len()])
    }

    /// The format of a file that can be extracted.
    pub fn for_entry(entry: &FileEntry) -> Option<Self> {
        if !entry.is_file() || entry.location.native_path().is_none() {
            return None;
        }
        Self::from_extension(&entry.display_name)
    }

    /// Whether opening `entry` extracts it, rather than starting another program.
    pub fn extracts_on_open(entry: &FileEntry) -> bool {
        Self::for_entry(entry).is_some()
            && suffix(&entry.display_name).is_some_and(|(.., opening)| *opening == Extracts)
    }
}
