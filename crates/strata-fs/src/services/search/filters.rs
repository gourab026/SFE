// SPDX-License-Identifier: MIT

//! What a search may be limited to besides its text: type, date and size.

use std::{
    collections::HashMap,
    fs::Metadata,
    path::Path,
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const DOCUMENTS: &[&str] = &[
    "doc", "docx", "odt", "rtf", "txt", "md", "tex", "epub", "pages", "djvu", "ps",
];
const PDF: &[&str] = &["pdf"];
const SPREADSHEETS: &[&str] = &["xls", "xlsx", "xlsm", "ods", "csv", "tsv", "numbers"];
const PRESENTATIONS: &[&str] = &["ppt", "pptx", "pps", "ppsx", "odp", "key"];
const IMAGES: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "avif", "heic", "heif", "bmp", "tif", "tiff", "svg",
    "ico", "jxl", "psd", "xcf", "raw", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2",
];
const VIDEOS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg", "wmv", "flv", "3gp", "ogv", "mts",
    "m2ts",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "aiff", "mid", "midi",
];
const ARCHIVES: &[&str] = &[
    "zip", "tar", "gz", "tgz", "xz", "txz", "bz2", "tbz2", "zst", "7z", "rar", "lz4", "cab",
];
const CODE: &[&str] = &[
    "rs", "py", "js", "mjs", "ts", "tsx", "jsx", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt",
    "go", "rb", "php", "swift", "sh", "bash", "zsh", "lua", "pl", "sql", "html", "css", "scss",
    "json", "toml", "yaml", "yml", "xml", "vue", "svelte", "dart", "zig",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KindFilter {
    Folders,
    Images,
    Videos,
    Audio,
    Documents,
    Pdf,
    Spreadsheets,
    Presentations,
    Archives,
    Code,
}

impl KindFilter {
    pub const ALL: [Self; 10] = [
        Self::Folders,
        Self::Images,
        Self::Videos,
        Self::Audio,
        Self::Documents,
        Self::Pdf,
        Self::Spreadsheets,
        Self::Presentations,
        Self::Archives,
        Self::Code,
    ];

    /// Documents cover the kinds of office file that also have a filter of their own.
    const fn extensions(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Folders => &[],
            Self::Images => &[IMAGES],
            Self::Videos => &[VIDEOS],
            Self::Audio => &[AUDIO],
            Self::Documents => &[DOCUMENTS, PDF, SPREADSHEETS, PRESENTATIONS],
            Self::Pdf => &[PDF],
            Self::Spreadsheets => &[SPREADSHEETS],
            Self::Presentations => &[PRESENTATIONS],
            Self::Archives => &[ARCHIVES],
            Self::Code => &[CODE],
        }
    }

    /// The kind of the file called `name`; every office file is a document.
    pub fn of_file(name: &str) -> Option<Self> {
        static KINDS: LazyLock<HashMap<&'static str, KindFilter>> = LazyLock::new(|| {
            [
                KindFilter::Images,
                KindFilter::Videos,
                KindFilter::Audio,
                KindFilter::Documents,
                KindFilter::Archives,
                KindFilter::Code,
            ]
            .into_iter()
            .flat_map(|kind| {
                let extensions = kind.extensions().iter().flat_map(|group| group.iter());
                extensions.map(move |extension| (*extension, kind))
            })
            .collect()
        });
        let (stem, extension) = name.rsplit_once('.')?;
        if stem.is_empty() {
            return None;
        }
        KINDS.get(extension.to_ascii_lowercase().as_str()).copied()
    }

    fn admits(self, name: &str, is_directory: bool) -> bool {
        if is_directory || self == Self::Folders {
            return is_directory && self == Self::Folders;
        }
        let Some((stem, extension)) = name.rsplit_once('.') else {
            return false;
        };
        !stem.is_empty()
            && self
                .extensions()
                .iter()
                .flat_map(|group| group.iter())
                .any(|known| known.eq_ignore_ascii_case(extension))
    }
}

/// When a file last changed, counted from the moment of the search.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateFilter {
    Today,
    Yesterday,
    Days(u32),
    ThisYear,
    LastYear,
}

impl DateFilter {
    /// The Unix seconds it covers, from the first up to but without the second.
    fn seconds(self, now: &glib::DateTime) -> Option<(i64, i64)> {
        let day = |year, month, day| {
            glib::DateTime::from_local(year, month, day, 0, 0, 0.0)
                .ok()
                .map(|date| date.to_unix())
        };
        let midnight = day(now.year(), now.month(), now.day_of_month())?;
        Some(match self {
            Self::Today => (midnight, i64::MAX),
            Self::Yesterday => {
                let before = now.add_days(-1).ok()?;
                (
                    day(before.year(), before.month(), before.day_of_month())?,
                    midnight,
                )
            }
            Self::Days(days) => (now.to_unix() - i64::from(days) * 86_400, i64::MAX),
            Self::ThisYear => (day(now.year(), 1, 1)?, i64::MAX),
            Self::LastYear => (day(now.year() - 1, 1, 1)?, day(now.year(), 1, 1)?),
        })
    }
}

/// Bytes a file has at least and at most.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct SizeFilter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u64>,
}

impl SizeFilter {
    pub const fn over(bytes: u64) -> Self {
        Self {
            min: Some(bytes),
            max: None,
        }
    }

    pub const fn under(bytes: u64) -> Self {
        Self {
            min: None,
            max: Some(bytes),
        }
    }

    fn admits(self, bytes: u64) -> bool {
        self.min.is_none_or(|min| bytes >= min) && self.max.is_none_or(|max| bytes <= max)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct SearchFilters {
    /// Any of these; empty means every type.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<KindFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<DateFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<SizeFilter>,
}

impl SearchFilters {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// These filters, with `other` deciding wherever it says something.
    pub fn overridden_by(&self, other: &Self) -> Self {
        Self {
            kinds: if other.kinds.is_empty() {
                self.kinds.clone()
            } else {
                other.kinds.clone()
            },
            changed: other.changed.or(self.changed),
            size: other.size.or(self.size),
        }
    }

    pub(super) fn resolve(&self) -> ActiveFilters<'_> {
        self.resolve_at(glib::DateTime::now_local().ok().as_ref())
    }

    pub(super) fn resolve_at(&self, now: Option<&glib::DateTime>) -> ActiveFilters<'_> {
        ActiveFilters {
            kinds: &self.kinds,
            changed: self
                .changed
                .and_then(|changed| now.and_then(|now| changed.seconds(now))),
            size: self.size,
        }
    }
}

/// Filters with their dates fixed for one pass over the index.
#[derive(Clone, Copy)]
pub(super) struct ActiveFilters<'a> {
    kinds: &'a [KindFilter],
    changed: Option<(i64, i64)>,
    size: Option<SizeFilter>,
}

impl ActiveFilters<'_> {
    pub(super) fn admits_name(&self, name: &str, is_directory: bool) -> bool {
        (self.kinds.is_empty()
            || self
                .kinds
                .iter()
                .any(|kind| kind.admits(name, is_directory)))
            && !(is_directory && self.size.is_some())
    }

    pub(super) const fn needs_metadata(&self) -> bool {
        self.changed.is_some() || self.size.is_some()
    }

    pub(super) fn admits_metadata(&self, metadata: &Metadata) -> bool {
        let modified = modified_seconds(metadata);
        self.changed
            .is_none_or(|(from, to)| modified >= from && modified < to)
            && self
                .size
                .is_none_or(|size| metadata.is_file() && size.admits(metadata.len()))
    }

    /// Whether a file found outside the name search passes; reads its metadata if needed.
    pub(super) fn admits_file(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.admits_name(&name, false)
            && (!self.needs_metadata()
                || path
                    .metadata()
                    .is_ok_and(|metadata| self.admits_metadata(&metadata)))
    }
}

pub(super) fn modified_seconds(metadata: &Metadata) -> i64 {
    metadata.modified().map_or(0, unix_seconds)
}

fn unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

#[cfg(test)]
mod tests;
