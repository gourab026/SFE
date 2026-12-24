// SPDX-License-Identifier: MIT

//! Which drawing and which of the seven file kinds an icon of a file view has in the
//! pixel themes.

use super::super::{CATPPUCCIN_ICON_PREFIX, icons};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Folder,
    Document,
    Picture,
    Video,
    Audio,
    Archive,
    Code,
}

impl Kind {
    pub(crate) const ALL: [Self; 7] = [
        Self::Folder,
        Self::Document,
        Self::Picture,
        Self::Video,
        Self::Audio,
        Self::Archive,
        Self::Code,
    ];
}

const DATABASE: &str = "strata-database";
/// Curly braces in the pixel set, for data and configuration files.
const BRACES: &str = icons::FILE_CODE;

/// `None` for a name that is not a file type, such as a symbol the user chose.
pub(crate) fn drawing(icon: &str) -> Option<(&'static str, Kind)> {
    if let Some(language) = icon.strip_prefix(CATPPUCCIN_ICON_PREFIX) {
        return Some(language_drawing(language));
    }
    Some(match icon {
        icons::FOLDER => (icons::FOLDER, Kind::Folder),
        icons::FOLDER_LOCK => (icons::FOLDER_LOCK, Kind::Folder),
        icons::DOCUMENTS => (icons::DOCUMENTS, Kind::Document),
        icons::FILE_SPREADSHEET => (icons::FILE_SPREADSHEET, Kind::Document),
        icons::PRESENTATION => (icons::PRESENTATION, Kind::Document),
        icons::FILE_TYPE => (icons::FILE_TYPE, Kind::Document),
        icons::KEY_ROUND => (icons::KEY_ROUND, Kind::Document),
        icons::PICTURES => (icons::PICTURES, Kind::Picture),
        icons::VIDEOS => (icons::VIDEOS, Kind::Video),
        icons::FILE_AUDIO => (icons::FILE_AUDIO, Kind::Audio),
        icons::MUSIC => (icons::MUSIC, Kind::Audio),
        icons::FILE_ARCHIVE => (icons::FILE_ARCHIVE, Kind::Archive),
        icons::BOX => (icons::BOX, Kind::Archive),
        icons::DISC => (icons::DISC, Kind::Archive),
        icons::FILE_CODE | icons::CODE_XML => (icons::CODE_XML, Kind::Code),
        icons::COG => (BRACES, Kind::Code),
        icons::FILE_TERMINAL | icons::TERMINAL => (icons::TERMINAL, Kind::Code),
        _ => return None,
    })
}

fn language_drawing(language: &str) -> (&'static str, Kind) {
    match language {
        "asciidoc" | "changelog" | "code-of-conduct" | "contributing" | "humans" | "latex"
        | "license" | "markdown" | "markdown-mdx" | "readme" | "typst" => {
            (icons::DOCUMENTS, Kind::Document)
        }
        "java-jar" => (icons::BOX, Kind::Archive),
        "bash" | "batch" | "powershell" => (icons::TERMINAL, Kind::Code),
        "database" | "prisma" => (DATABASE, Kind::Code),
        "config" | "editorconfig" | "env" | "envrc" | "json" | "json-schema" | "package-json"
        | "properties" | "toml" | "xml" | "yaml" => (BRACES, Kind::Code),
        _ if ["-config", "-lock", "_lock", "-ignore"]
            .iter()
            .any(|suffix| language.ends_with(suffix)) =>
        {
            (BRACES, Kind::Code)
        }
        _ => (icons::CODE_XML, Kind::Code),
    }
}
